//! Bluetooth devices that Windows knows, and the charge it knows about them.

use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::{DEVPROP_TYPE_BYTE, DEVPROPTYPE};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::{GUID, HSTRING, PCWSTR, w};

/// The property that the Windows settings take the percentage from.
const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub address: u64,
    pub name: String,
    pub class: u32,
    pub connected: bool,
}

impl Device {
    /// Headphones, speakers and whatever else plays sound.
    pub fn audio(&self) -> bool {
        self.class >> 8 & 0x1F == 4
    }
}

/// Everything that is connected right now, with `paired` also what only could be. The radio is not used: Windows
/// answers from memory.
pub fn devices(paired: bool) -> Vec<Device> {
    let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: paired.into(),
        fReturnRemembered: paired.into(),
        fReturnConnected: true.into(),
        ..Default::default()
    };
    let new = || BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    let (mut found, mut info) = (Vec::new(), new());
    unsafe {
        let Ok(find) = BluetoothFindFirstDevice(&search, &mut info) else { return found };
        loop {
            let connected = info.fConnected.as_bool();
            if connected || paired {
                let end = info.szName.iter().position(|c| *c == 0).unwrap_or(info.szName.len());
                found.push(Device {
                    address: info.Address.Anonymous.ullLong,
                    name: String::from_utf16_lossy(&info.szName[..end]),
                    class: info.ulClassofDevice,
                    connected,
                });
            }
            info = new();
            if BluetoothFindNextDevice(find, &mut info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(find);
    }
    found
}

/// The records of a device in the system: every Bluetooth profile has its own.
pub fn records(address: u64) -> impl Iterator<Item = String> {
    let address = format!("{address:012X}");
    let all = [w!("BTHENUM"), w!("BTHLE")].into_iter().flat_map(all_records);
    all.filter(move |id| id.to_uppercase().contains(&address))
}

fn all_records(enumerator: PCWSTR) -> Vec<String> {
    unsafe {
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut size = 0;
        if CM_Get_Device_ID_List_SizeW(&mut size, enumerator, flags) != CR_SUCCESS {
            return Vec::new();
        }
        let mut buf = vec![0u16; size as usize];
        if CM_Get_Device_ID_ListW(enumerator, &mut buf, flags) != CR_SUCCESS {
            return Vec::new();
        }
        buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// The charge in percent, if this record has it.
pub fn battery(record: &str) -> Option<u8> {
    unsafe {
        let mut node = 0;
        if CM_Locate_DevNodeW(&mut node, &HSTRING::from(record), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
        let (mut kind, mut value, mut size) = (DEVPROPTYPE::default(), 0u8, 1u32);
        let read = CM_Get_DevNode_PropertyW(node, &BATTERY, &mut kind, Some(&mut value), &mut size, 0);
        (read == CR_SUCCESS && kind == DEVPROP_TYPE_BYTE && (1..=100).contains(&value)).then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tells only numbers: names of devices often have names of people in them.
    #[test]
    #[ignore = "asks the real adapter"]
    fn live() {
        let (all, now) = (devices(true), devices(false));
        assert!(now.len() <= all.len() && now.iter().all(|d| d.connected));
        let charged = now.iter().filter(|d| records(d.address).any(|r| battery(&r).is_some())).count();
        println!("paired {}, connected {}, with a charge {charged}", all.len(), now.len());
    }
}
