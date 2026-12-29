//! Tells when somebody connects to the Bluetooth adapter and when the adapter itself comes or goes.

use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A subscription to events of the Bluetooth adapter: devices connecting and disconnecting arrive as messages.
pub struct RadioWatch {
    radio: HANDLE,
    notify: HDEVNOTIFY,
}

impl RadioWatch {
    pub fn new(window: HWND) -> Option<Self> {
        unsafe {
            let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
            let mut radio = HANDLE::default();
            let find = BluetoothFindFirstRadio(&params, &mut radio).ok()?;
            let _ = BluetoothFindRadioClose(find);
            let filter = DEV_BROADCAST_HANDLE {
                dbch_size: size_of::<DEV_BROADCAST_HANDLE>() as u32,
                dbch_devicetype: DBT_DEVTYP_HANDLE.0,
                dbch_handle: radio,
                ..Default::default()
            };
            let notify =
                RegisterDeviceNotificationW(HANDLE(window.0), &raw const filter as _, DEVICE_NOTIFY_WINDOW_HANDLE);
            match notify {
                Ok(notify) => Some(Self { radio, notify }),
                Err(_) => {
                    let _ = CloseHandle(radio);
                    None
                }
            }
        }
    }
}

impl Drop for RadioWatch {
    fn drop(&mut self) {
        // An open handle would prevent a USB adapter from being removed safely.
        unsafe {
            let _ = UnregisterDeviceNotification(self.notify);
            let _ = CloseHandle(self.radio);
        }
    }
}

/// Tells when a Bluetooth adapter is added to the system, for example a USB one.
pub fn watch_adapters(window: HWND) {
    let filter = DEV_BROADCAST_DEVICEINTERFACE_W {
        dbcc_size: size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
        dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE.0,
        dbcc_classguid: GUID_BTHPORT_DEVICE_INTERFACE,
        ..Default::default()
    };
    let _ =
        unsafe { RegisterDeviceNotificationW(HANDLE(window.0), &raw const filter as _, DEVICE_NOTIFY_WINDOW_HANDLE) };
}

pub enum RadioEvent {
    /// Somebody has connected or disconnected.
    Link,
    AdapterAdded,
    AdapterGone,
}

pub fn radio_event(wparam: WPARAM, lparam: LPARAM) -> Option<RadioEvent> {
    let header = lparam.0 as *const DEV_BROADCAST_HDR;
    if header.is_null() {
        return None;
    }
    // The system guarantees that the structure matches its type while the message is being handled.
    unsafe {
        match (wparam.0 as u32, (*header).dbch_devicetype) {
            (DBT_CUSTOMEVENT, DBT_DEVTYP_HANDLE) => {
                let event = lparam.0 as *const DEV_BROADCAST_HANDLE;
                ((*event).dbch_eventguid == GUID_BLUETOOTH_HCI_EVENT).then_some(RadioEvent::Link)
            }
            (DBT_DEVICEARRIVAL, DBT_DEVTYP_DEVICEINTERFACE) => Some(RadioEvent::AdapterAdded),
            (DBT_DEVICEQUERYREMOVE | DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_HANDLE) => Some(RadioEvent::AdapterGone),
            _ => None,
        }
    }
}
