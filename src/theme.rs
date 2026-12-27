//! Colors. The values come from the WinUI palette, so that the widget doesn't differ from its neighbors.

use crate::gfx::Color;
use crate::shell;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub hover: Color,
    pub pressed: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// The sheet of the window over the blurred background and the bar at the bottom, like in Windows 11 panels.
    pub sheet: Color,
    pub footer: Color,
    pub good: Color,
    pub good_fill: Color,
    pub caution: Color,
    /// Amber for fills: the dark one, used for text on light, looks brown as a patch.
    pub caution_fill: Color,
    pub critical: Color,
}

impl Theme {
    /// The theme of the taskbar: it may differ from the theme of apps.
    pub fn current() -> Self {
        let light =
            read_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("SystemUsesLightTheme"));
        match contrast_theme() {
            Some(theme) => theme,
            None => Self::new(light == Some(0) || light.is_none(), accent_palette()),
        }
    }

    pub fn contrast(back: Color, text: Color, strong: Color, on_strong: Color, link: Color) -> Self {
        Self {
            dark: back.0 + back.1 + back.2 < 1.5,
            text,
            muted: text,
            faint: text.fade(0.35),
            hover: strong.fade(0.45),
            pressed: strong.fade(0.7),
            line: text,
            accent: strong,
            on_accent: on_strong,
            sheet: back,
            footer: back,
            good: text,
            good_fill: strong,
            caution: text,
            caution_fill: strong,
            critical: link,
        }
    }

    /// Whether transparency effects are turned on in Windows.
    pub fn transparency() -> bool {
        let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        read_dword(path, w!("EnableTransparency")) != Some(0)
    }

    /// When Windows can't or won't blur the background, the sheet has to be opaque.
    pub fn solid(self) -> Self {
        let sheet =
            if self.sheet.3 == 1.0 { self.sheet } else { Color::hex(if self.dark { 0x2C2C2C } else { 0xF6F6F6 }, 1.0) };
        Self { sheet, ..self }
    }

    /// A list over the page. In the dark a shadow is not seen, so the list has to be lighter than the page.
    /// High contrast has only its own colors, and there an opaque line is enough.
    pub fn popup(self) -> Color {
        if self.dark && self.line.3 < 1.0 { Color::hex(0x373737, 1.0) } else { self.solid().sheet }
    }

    pub fn new(dark: bool, accent: Option<[u8; 32]>) -> Self {
        // The Windows palette has eight shades, from light to dark, 4 bytes each.
        let shade = |i: usize, fallback: u32| {
            accent.map_or(Color::hex(fallback, 1.0), |p| {
                Color::hex((p[i * 4] as u32) << 16 | (p[i * 4 + 1] as u32) << 8 | p[i * 4 + 2] as u32, 1.0)
            })
        };
        if dark {
            Self {
                dark,
                text: Color::hex(0xFFFFFF, 1.0),
                muted: Color::hex(0xFFFFFF, 0.77),
                faint: Color::hex(0xFFFFFF, 0.22),
                hover: Color::hex(0xFFFFFF, 0.08),
                pressed: Color::hex(0xFFFFFF, 0.05),
                line: Color::hex(0xFFFFFF, 0.09),
                accent: shade(1, 0x60CDFF),
                on_accent: Color::hex(0x000000, 1.0),
                sheet: Color::hex(0x2B2B2B, 0.55),
                footer: Color::hex(0x000000, 0.16),
                good: Color::hex(0x6CCB5F, 1.0),
                good_fill: Color::hex(0x6CCB5F, 1.0),
                caution: Color::hex(0xFCE100, 1.0),
                caution_fill: Color::hex(0xFCE100, 1.0),
                critical: Color::hex(0xFF7A85, 1.0),
            }
        } else {
            Self {
                dark,
                text: Color::hex(0x000000, 0.89),
                muted: Color::hex(0x000000, 0.62),
                faint: Color::hex(0x000000, 0.20),
                hover: Color::hex(0xFFFFFF, 0.60),
                pressed: Color::hex(0xFFFFFF, 0.35),
                line: Color::hex(0x000000, 0.08),
                accent: shade(4, 0x005FB8),
                on_accent: Color::hex(0xFFFFFF, 1.0),
                sheet: Color::hex(0xFFFFFF, 0.72),
                footer: Color::hex(0x000000, 0.035),
                good: Color::hex(0x0F7B0F, 1.0),
                good_fill: Color::hex(0x2F9E50, 1.0),
                caution: Color::hex(0x9D5D00, 1.0),
                caution_fill: Color::hex(0xE88C00, 1.0),
                critical: Color::hex(0xC42B1C, 1.0),
            }
        }
    }
}

/// A contrast theme: a person has chosen these colors, no others may be added.
fn contrast_theme() -> Option<Theme> {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cbSize,
            Some(&raw mut info as _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if read.is_err() || !info.dwFlags.contains(HCF_HIGHCONTRASTON) {
        return None;
    }
    let system = |index| {
        let bgr = unsafe { GetSysColor(index) };
        Color::hex((bgr & 0xFF) << 16 | bgr & 0xFF00 | bgr >> 16 & 0xFF, 1.0)
    };
    Some(Theme::contrast(
        system(COLOR_WINDOW),
        system(COLOR_WINDOWTEXT),
        system(COLOR_HIGHLIGHT),
        system(COLOR_HIGHLIGHTTEXT),
        system(COLOR_HOTLIGHT),
    ))
}

fn read_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    shell::registry_number(HKEY_CURRENT_USER, key, value)
}

fn accent_palette() -> Option<[u8; 32]> {
    let (mut data, mut size) = ([0u8; 32], 32u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"),
            w!("AccentPalette"),
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr() as _),
            Some(&mut size),
        )
    };
    (read == ERROR_SUCCESS && size == 32).then_some(data)
}
