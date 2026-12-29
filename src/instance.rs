//! A program that runs only once.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, FindWindowW, PostMessageW};
use windows::core::{Owned, PCWSTR};

/// The program counts as running while this is kept.
pub struct Instance {
    _mutex: Option<Owned<HANDLE>>,
}

impl Instance {
    /// None if the program runs already. Then its window of the class `hub` gets `message` and may come to the front.
    /// `name` is the one of the mutex, such as `Local\BudsBar`.
    pub fn new(name: PCWSTR, hub: PCWSTR, message: u32) -> Option<Self> {
        unsafe {
            let mutex = CreateMutexW(None, false, name);
            let running = GetLastError() == ERROR_ALREADY_EXISTS;
            let mutex = mutex.ok().map(|m| Owned::new(m));
            if running {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                if let Ok(hub) = FindWindowW(hub, None) {
                    let _ = PostMessageW(Some(hub), message, WPARAM(0), LPARAM(0));
                }
                return None;
            }
            Some(Self { _mutex: mutex })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::{HSTRING, w};

    #[test]
    fn runs_once_at_a_time() {
        let name = HSTRING::from(format!(r"Local\barkit-{}", std::process::id()));
        let new = || Instance::new(PCWSTR(name.as_ptr()), w!("barkit.Nobody"), 0);
        let first = new();
        assert!(first.is_some() && new().is_none() && new().is_none());
        // A program that updates itself lets the new one in like this.
        drop(first);
        assert!(new().is_some());
    }
}
