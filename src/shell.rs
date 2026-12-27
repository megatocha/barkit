//! Small questions to Windows: where the taskbar is, what time it is, whether a game has taken the screen.

use std::time::{SystemTime, UNIX_EPOCH};
use windows::System::UserProfile::GlobalizationPreferences;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, HSTRING, PCWSTR, Result, w};

/// Since version 26H2 the taskbar can stand at any edge of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taskbar {
    pub window: HWND,
    /// The window of the clock area. Taskbars on other monitors have none, there it is the taskbar itself.
    pub tray: HWND,
    pub rect: RECT,
    pub monitor: RECT,
    /// Which monitor it stands on.
    pub screen: HMONITOR,
    pub edge: Edge,
    /// Where the clock area starts along the taskbar, counted from its beginning. On other monitors nobody but
    /// UI Automation knows it, see `neighbors::Answer::clock`; until it answers, this is the end of the taskbar.
    pub tray_at: i32,
    pub scale: f32,
}

impl Taskbar {
    /// The main taskbar, the one with the notification area.
    pub fn find() -> Option<Self> {
        let window = unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok()? };
        let tray = unsafe { FindWindowExW(Some(window), None, w!("TrayNotifyWnd"), None).ok()? };
        Self::read(window, Some(tray))
    }

    /// The taskbars of all monitors, the main one first.
    pub fn all() -> Vec<Self> {
        let mut all: Vec<_> = Self::find().into_iter().collect();
        let mut last = None;
        while let Ok(window) = unsafe { FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) } {
            all.extend(Self::read(window, None));
            last = Some(window);
        }
        all
    }

    fn read(window: HWND, tray: Option<HWND>) -> Option<Self> {
        unsafe {
            let (mut rect, mut tray_rect) = (RECT::default(), RECT::default());
            GetWindowRect(window, &mut rect).ok()?;
            let screen = MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(screen, &mut info);
            let monitor = info.rcMonitor;
            let edge = edge(rect, monitor);
            let vertical = matches!(edge, Edge::Left | Edge::Right);
            let tray_at = match tray {
                Some(tray) => {
                    GetWindowRect(tray, &mut tray_rect).ok()?;
                    if vertical { tray_rect.top - rect.top } else { tray_rect.left - rect.left }
                }
                None if vertical => rect.bottom - rect.top,
                None => rect.right - rect.left,
            };
            let scale = GetDpiForWindow(window).max(96) as f32 / 96.0;
            Some(Self { window, tray: tray.unwrap_or(window), rect, monitor, screen, edge, tray_at, scale })
        }
    }

    /// Where the taskbar begins on the screen, along itself.
    pub fn origin(&self) -> i32 {
        if self.vertical() { self.rect.top } else { self.rect.left }
    }

    pub fn vertical(&self) -> bool {
        matches!(self.edge, Edge::Left | Edge::Right)
    }

    /// Thickness and length of the taskbar in pixels.
    pub fn thickness(&self) -> i32 {
        let (w, h) = (self.rect.right - self.rect.left, self.rect.bottom - self.rect.top);
        if self.vertical() { w } else { h }
    }

    /// Where a flyout of size `w` by `h` should stand if it belongs to the point `center` on the taskbar.
    /// `hidden` from 0 to 1: how much of the window is still behind the taskbar.
    pub fn place(&self, (w, h): (i32, i32), center: i32, margin: i32, hidden: f32) -> (i32, i32) {
        let (r, m) = (self.rect, self.monitor);
        let along = |start: i32, size: i32, from: i32, to: i32| {
            (start + center - size / 2).min(to - size - margin).max(from + margin)
        };
        let slide = |size: i32| (hidden * (size + margin) as f32) as i32;
        match self.edge {
            Edge::Bottom => (along(r.left, w, m.left, m.right), r.top - margin - h + slide(h)),
            Edge::Top => (along(r.left, w, m.left, m.right), r.bottom + margin - slide(h)),
            Edge::Left => (r.right + margin - slide(w), along(r.top, h, m.top, m.bottom)),
            Edge::Right => (r.left - margin - w + slide(w), along(r.top, h, m.top, m.bottom)),
        }
    }
}

fn edge(bar: RECT, monitor: RECT) -> Edge {
    let vertical = bar.bottom - bar.top > bar.right - bar.left;
    if vertical {
        if bar.left + bar.right < monitor.left + monitor.right { Edge::Left } else { Edge::Right }
    } else if bar.top + bar.bottom < monitor.top + monitor.bottom {
        Edge::Top
    } else {
        Edge::Bottom
    }
}

/// Seconds since 1970.
pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Minutes since midnight in local time, with a fraction.
pub fn clock() -> f32 {
    let time = unsafe { GetLocalTime() };
    time.wHour as f32 * 60.0 + time.wMinute as f32 + time.wSecond as f32 / 60.0
}

pub fn time_of_day(minutes: u32) -> String {
    let time = SYSTEMTIME { wHour: (minutes / 60 % 24) as u16, wMinute: (minutes % 60) as u16, ..Default::default() };
    let mut text = [0u16; 32];
    let length = unsafe { GetTimeFormatEx(None, TIME_NOSECONDS, Some(&time), None, Some(&mut text)) };
    match length {
        0 => format!("{:02}:{:02}", time.wHour, time.wMinute),
        n => String::from_utf16_lossy(&text[..n as usize - 1]),
    }
}

/// Preferred languages from the Windows settings, the best one first.
pub fn languages() -> Vec<String> {
    let tags = GlobalizationPreferences::Languages();
    tags.map(|tags| tags.into_iter().map(|tag| tag.to_string_lossy()).collect()).unwrap_or_default()
}

pub fn fullscreen_app() -> bool {
    let state = unsafe { SHQueryUserNotificationState() };
    matches!(state, Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE))
}

pub fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&raw mut on as _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}

// ---------------------------------------------------------------- system

pub fn registry_text(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    let read =
        unsafe { RegGetValueW(root, key, value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) };
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    (read == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..len]))
}

pub fn registry_number(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let (mut data, mut size) = (0u32, 4u32);
    let read =
        unsafe { RegGetValueW(root, key, value, RRF_RT_REG_DWORD, None, Some(&raw mut data as _), Some(&mut size)) };
    (read == ERROR_SUCCESS).then_some(data)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Windows {
    /// 0 if it could not be found out.
    pub build: u32,
    pub revision: u32,
    pub release: String,
}

impl Windows {
    pub fn current() -> Self {
        let key = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let text = |value| registry_text(HKEY_LOCAL_MACHINE, key, value);
        Self {
            build: text(w!("CurrentBuildNumber")).and_then(|b| b.parse().ok()).unwrap_or(0),
            revision: registry_number(HKEY_LOCAL_MACHINE, key, w!("UBR")).unwrap_or(0),
            release: text(w!("DisplayVersion")).unwrap_or_default(),
        }
    }

    /// The taskbar, the fonts and the icons that the program relies on appeared in the first Windows 11.
    pub fn suits(&self) -> bool {
        self.build == 0 || self.build >= 22_000
    }
}

impl std::fmt::Display for Windows {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}, build {}.{}", self.release, self.build, self.revision)
    }
}

/// Puts a text on the clipboard.
pub fn copy(window: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        // There is one clipboard for everybody, and another program could have taken it for a moment.
        let opened = (0..5).any(|attempt| {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            OpenClipboard(Some(window)).is_ok()
        });
        if !opened {
            return false;
        }
        let put = || -> Result<()> {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let to = GlobalLock(memory) as *mut u16;
            if to.is_null() {
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
            let _ = GlobalUnlock(memory);
            // After a success the system owns the memory.
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0)))?;
            Ok(())
        };
        let done = put().is_ok();
        let _ = CloseClipboard();
        done
    }
}

/// Opens a link or a page of the Windows settings.
pub fn open(target: PCWSTR) {
    unsafe { ShellExecuteW(None, w!("open"), target, None, None, SW_SHOWNORMAL) };
}

/// A plain window with a text: for the cases when our own can't be shown.
pub fn say(title: &str, text: &str) {
    let flags = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), flags) };
}

/// Drawing the window leaves almost half a megabyte in the caches of the heap, and Windows doesn't take it back itself.
pub fn give_memory_back() {
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION: the version and no flags.
    let optimize = [1u32, 0];
    let size = size_of_val(&optimize);
    let _ = unsafe { HeapSetInformation(None, HeapOptimizeResources, Some(optimize.as_ptr() as _), size) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_windows_11_suits() {
        let build = |build| Windows { build, ..Default::default() }.suits();
        assert_eq!([19_045, 20_348, 22_000, 26_100, 0].map(build), [false, false, true, true, true]);
        assert!(Windows::current().build > 10_000, "{:?}", Windows::current());
    }

    /// In a separate window station, to leave the real clipboard alone.
    ///   cargo test --lib -- --ignored clipboard
    #[test]
    #[ignore = "moves the whole process to another window station"]
    fn clipboard_gets_the_text() {
        use ::windows::Win32::System::StationsAndDesktops::*;
        unsafe {
            let station = CreateWindowStationW(None, 0, 0x37F, None).unwrap();
            SetProcessWindowStation(station).unwrap();
            assert!(copy(HWND::default(), "Заряд: 78%\r\n"));
            OpenClipboard(None).unwrap();
            let data = GetClipboardData(CF_UNICODETEXT.0 as u32).unwrap();
            let text = PCWSTR(GlobalLock(HGLOBAL(data.0)) as _).to_string().unwrap();
            assert_eq!(text, "Заряд: 78%\r\n");
            let _ = GlobalUnlock(HGLOBAL(data.0));
            CloseClipboard().unwrap();
        }
    }

    fn bar(left: i32, top: i32, right: i32, bottom: i32) -> Taskbar {
        let rect = RECT { left, top, right, bottom };
        let monitor = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        Taskbar {
            window: HWND::default(),
            tray: HWND::default(),
            rect,
            monitor,
            screen: HMONITOR::default(),
            edge: edge(rect, monitor),
            tray_at: 0,
            scale: 1.0,
        }
    }

    /// The window is fully on the screen, next to the taskbar and not over it, and when hidden it lies behind it.
    #[test]
    fn popup_fits_on_every_edge() {
        let size = (340, 296);
        for (bar, edge, center) in [
            (bar(0, 1032, 1920, 1080), Edge::Bottom, 1530),
            (bar(0, 0, 1920, 48), Edge::Top, 1900),
            (bar(0, 0, 64, 1080), Edge::Left, 900),
            (bar(1856, 0, 1920, 1080), Edge::Right, 1060),
        ] {
            assert_eq!(bar.edge, edge);
            let (x, y) = bar.place(size, center, 12, 0.0);
            assert!(x >= 12 && y >= 12 && x + 340 <= 1908 && y + 296 <= 1068, "{edge:?}: {x},{y}");
            let r = bar.rect;
            let apart = x + 340 <= r.left || x >= r.right || y + 296 <= r.top || y >= r.bottom;
            assert!(apart, "{edge:?} covers the taskbar: {x},{y}");
            let (hx, hy) = bar.place(size, center, 12, 1.0);
            let moved = (hx - x).abs() + (hy - y).abs();
            assert!(moved == 352 || moved == 308, "{edge:?}: shift {moved}");
        }
    }
}
