//! Present USBPRINT interfaces, including devices without a spooler queue.
use std::fs::OpenOptions;
use std::io::Write;
use std::ptr::null;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Properties::*;
use windows_sys::Win32::Foundation::DEVPROPKEY;
use windows_sys::Win32::Graphics::Printing::GUID_DEVINTERFACE_USBPRINT;

use crate::commands::PrinterChoice;

pub(super) const PREFIX: &str = "usbprint:";

#[path = "target_usb.rs"]
mod target_usb;
use target_usb::identity;
use windows_sys::core::GUID;

const USB_DEVICE: GUID = GUID::from_u128(0xa5dcbf10_6530_11d2_901f_00c04fb951ed);

fn paths(guid: &GUID) -> Vec<String> {
    let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    for _ in 0..3 {
        let mut size = 0;
        // SAFETY: CM measures the MULTI_SZ buffer in UTF-16 code units, including terminators.
        unsafe {
            if CM_Get_Device_Interface_List_SizeW(&mut size, guid, null(), flags) != CR_SUCCESS
                || !(2..=1_048_576).contains(&size)
            {
                break;
            }
            let mut buffer = vec![0u16; size as usize];
            match CM_Get_Device_Interface_ListW(guid, null(), buffer.as_mut_ptr(), size, flags) {
                CR_BUFFER_SMALL => continue,
                CR_SUCCESS => {
                    return buffer
                        .split(|c| *c == 0)
                        .take_while(|s| !s.is_empty())
                        .filter_map(|s| String::from_utf16(s).ok())
                        .collect()
                }
                _ => break,
            }
        }
    }
    Vec::new()
}

fn property(path: &str, keys: &[DEVPROPKEY]) -> Option<String> {
    let path = super::wide(path);
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let mut kind = 0;
    let mut node = 0;
    // SAFETY: all string inputs are nul-terminated and property sizes are in bytes.
    unsafe {
        if CM_Get_Device_Interface_PropertyW(
            path.as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut size,
            0,
        ) != CR_SUCCESS
            || kind != DEVPROP_TYPE_STRING
            || !buffer.contains(&0)
            || CM_Locate_DevNodeW(&mut node, buffer.as_ptr(), CM_LOCATE_DEVNODE_NORMAL)
                != CR_SUCCESS
        {
            return None;
        }
        for key in keys {
            size = size_of_val(&buffer) as u32;
            if CM_Get_DevNode_PropertyW(
                node,
                key,
                &mut kind,
                buffer.as_mut_ptr().cast(),
                &mut size,
                0,
            ) == CR_SUCCESS
                && kind == DEVPROP_TYPE_STRING
            {
                let name = String::from_utf16(buffer.split(|c| *c == 0).next()?).ok()?;
                if !name.trim().is_empty() {
                    return Some(name);
                }
            }
        }
    }
    None
}

fn alternate_paths() -> Vec<String> {
    paths(&USB_DEVICE)
        .into_iter()
        .filter(|p| {
            identity(p).is_some()
                && property(p, &[DEVPKEY_Device_Service])
                    .is_some_and(|s| s.eq_ignore_ascii_case("usbprint"))
        })
        .collect()
}

fn same_device(a: &str, b: &str) -> bool {
    identity(a)
        .zip(identity(b))
        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

pub(crate) fn selected_device(selected: &str) -> Option<String> {
    let requested = selected.strip_prefix(PREFIX)?;
    let path = alternate_paths()
        .into_iter()
        .find(|p| same_device(p, requested))?;
    Some(format!(r"USB\VID_6868&PID_0200\{}", identity(&path)?))
}

pub(super) fn choices() -> Vec<PrinterChoice> {
    let mut paths = paths(&GUID_DEVINTERFACE_USBPRINT);
    for alt in alternate_paths() {
        if !paths.iter().any(|p| same_device(p, &alt)) {
            paths.push(alt);
        }
    }
    paths.sort();
    paths
        .into_iter()
        .enumerate()
        .map(|(index, path)| {
            let label = if let Some(instance) = identity(&path) {
                format!("USB · VID_6868&PID_0200 · {instance}")
            } else {
                let name = property(
                    &path,
                    &[
                        DEVPKEY_Device_BusReportedDeviceDesc,
                        DEVPKEY_Device_FriendlyName,
                        DEVPKEY_Device_DeviceDesc,
                    ],
                )
                .unwrap_or_else(|| "USBPRINT".into());
                let hardware = path
                    .split('#')
                    .nth(1)
                    .filter(|v| v.to_ascii_lowercase().starts_with("vid_"))
                    .unwrap_or("");
                format!("USB #{} · {name} {hardware}", index + 1)
            };
            PrinterChoice {
                id: format!("{PREFIX}{path}"),
                label,
                usb: true,
            }
        })
        .collect()
}

pub(super) fn submit(selected: &str, job: super::Job<'_>) -> bool {
    let printers = paths(&GUID_DEVINTERFACE_USBPRINT);
    let alternatives = if identity(selected).is_some() {
        alternate_paths()
    } else {
        Vec::new()
    };
    let candidates = printers.iter().chain(&alternatives);
    if !candidates.clone().any(|p| p.eq_ignore_ascii_case(selected)) {
        return false;
    }
    for path in candidates.filter(|p| p.eq_ignore_ascii_case(selected) || same_device(p, selected))
    {
        // USBPRINT may require OPEN_ALWAYS. Only use paths returned by Windows.
        let mut options = OpenOptions::new();
        options.write(true);
        if let Ok(mut device) = options
            .open(path)
            .or_else(|_| options.create(true).open(path))
        {
            // Never retry after writing any bytes.
            return job.write(|data| device.write_all(data).is_ok());
        }
    }
    false
}
