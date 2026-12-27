//! Starting together with Windows. A plain exe registers itself in the Run key; a package from the
//! Microsoft Store has its own private registry, so there Windows has to be asked for a startup task.

use crate::shell;
use std::path::Path;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Task Manager notes here that the user has turned the autostart off.
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

/// A program that can start together with Windows. The name is the one it has in the registry and in the
/// manifest of its package.
#[derive(Clone, Copy)]
pub struct Startup(pub PCWSTR);

impl Startup {
    pub fn enabled(self) -> bool {
        match self.task() {
            Some(task) => matches!(task.State(), Ok(StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)),
            None => self.registered(),
        }
    }

    pub fn set(self, on: bool) {
        match self.task() {
            Some(task) if on => {
                let state = task.RequestEnableAsync().and_then(|request| request.join());
                // Whoever turned it off in the Windows settings can only turn it on there.
                if state == Ok(StartupTaskState::DisabledByUser) {
                    shell::open(w!("ms-settings:startupapps"));
                }
            }
            Some(task) => drop(task.Disable()),
            None => self.register(on),
        }
    }

    /// The program was moved to another folder while the autostart still points to the old one.
    pub fn repair(self) {
        if !packaged() && self.entry().is_some_and(|entry| !Path::new(entry.trim_matches('"')).exists()) {
            self.register(true);
        }
    }

    fn task(self) -> Option<StartupTask> {
        let name = || HSTRING::from_wide(unsafe { self.0.as_wide() });
        packaged().then(|| StartupTask::GetAsync(&name()).and_then(|task| task.join()).ok()).flatten()
    }

    /// The command registered under our name.
    fn entry(self) -> Option<String> {
        shell::registry_text(HKEY_CURRENT_USER, RUN, self.0)
    }

    fn registered(self) -> bool {
        if self.entry().is_none_or(|entry| entry != command().to_string_lossy()) {
            return false;
        }
        let mut flags = [0u8; 12];
        let mut size = flags.len() as u32;
        let to = Some(flags.as_mut_ptr() as _);
        let read =
            unsafe { RegGetValueW(HKEY_CURRENT_USER, APPROVED, self.0, RRF_RT_REG_BINARY, None, to, Some(&mut size)) };
        read != ERROR_SUCCESS || flags[0] & 1 == 0
    }

    fn register(self, on: bool) {
        unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, self.0);
            if on {
                let command = command();
                let (data, bytes) = (Some(command.as_ptr() as _), (command.len() + 1) as u32 * 2);
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, self.0, REG_SZ.0, data, bytes);
            } else {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, self.0);
            }
        }
    }
}

/// Installed from the Microsoft Store.
pub fn packaged() -> bool {
    unsafe { GetCurrentPackageFullName(&mut 0, None) != APPMODEL_ERROR_NO_PACKAGE }
}

fn command() -> HSTRING {
    HSTRING::from(format!("\"{}\"", std::env::current_exe().unwrap_or_default().display()))
}
