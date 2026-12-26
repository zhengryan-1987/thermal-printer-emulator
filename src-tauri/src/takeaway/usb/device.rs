//! Match the selected USBPRINT instance to a single hub, address and bulk OUT endpoint.
use std::fs::OpenOptions;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::ptr::null_mut;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::{DeviceAndDriverInstallation::*, Properties::*};
use windows_sys::Win32::System::IO::DeviceIoControl;

const HUB: GUID = GUID::from_u128(0xf18a0e88_c30c_11d0_8815_00a0c906bed8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Device {
    root: String,
    hub: String,
    port: u32,
    pub address: u16,
}

fn wide(s: &[u16]) -> Option<String> {
    String::from_utf16(s.split(|c| *c == 0).next()?)
        .ok()
        .filter(|s| !s.is_empty())
}

fn parent(node: u32) -> Option<u32> {
    let mut hub = 0;
    // SAFETY: CM writes a single parent device instance into hub.
    (unsafe { CM_Get_Parent(&mut hub, node, 0) } == CR_SUCCESS).then_some(hub)
}
fn link(node: u32) -> Option<String> {
    let mut id = [0u16; 512];
    let mut paths = [0u16; 4096];
    // SAFETY: both buffers have the indicated WCHAR capacity. On success CM
    // supplies a terminated instance ID, then a MULTI_SZ for that ID only.
    unsafe {
        if CM_Get_Device_IDW(node, id.as_mut_ptr(), id.len() as u32, 0) != CR_SUCCESS
            || CM_Get_Device_Interface_ListW(
                &HUB,
                id.as_ptr(),
                paths.as_mut_ptr(),
                paths.len() as u32,
                0,
            ) != CR_SUCCESS
        {
            return None;
        }
    }
    let mut links = paths.split(|c| *c == 0).take_while(|p| !p.is_empty());
    let name = wide(links.next()?)?;
    links.next().is_none().then_some(name)
}
fn root_key(path: &str) -> Option<String> {
    let name = path
        .trim_start_matches(r"\\?\")
        .trim_start_matches(r"\??\")
        .trim_start_matches(r"\\.\")
        .to_ascii_lowercase();
    (name.starts_with("usb#root_hub") && name.ends_with("#{f18a0e88-c30c-11d0-8815-00a0c906bed8}"))
        .then_some(name)
}

fn query(path: &str, ioctl: u32, port: Option<u32>) -> Option<Vec<u8>> {
    let file = OpenOptions::new()
        .access_mode(0)
        .share_mode(if port.is_some() { 3 } else { 0 })
        .open(path)
        .ok()?;
    let mut buffer = vec![0u8; 8192];
    let mut n = 0;
    let input = if let Some(port) = port {
        buffer[..4].copy_from_slice(&port.to_le_bytes());
        buffer.len() as u32
    } else {
        0
    };
    // SAFETY: both metadata IOCTLs are synchronous. A buffered hub request uses
    // the same buffer for in/out. The USBPcap root name request has no input.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            ioctl,
            if input == 0 {
                std::ptr::null()
            } else {
                buffer.as_ptr().cast()
            },
            input,
            buffer.as_mut_ptr().cast(),
            buffer.len() as u32,
            &mut n,
            null_mut(),
        )
    };
    if ok == 0 || n as usize > buffer.len() {
        return None;
    }
    buffer.truncate(n as usize);
    Some(buffer)
}

fn port_address(hub: &str, port: u32) -> Option<u16> {
    let b = query(hub, 0x220448, Some(port))?;
    if b.len() < 35
        || b[..4] != port.to_le_bytes()
        || b[12..16] != [0x68, 0x68, 0, 2]
        || b[24] != 0
        || b[31..35] != 1u32.to_le_bytes()
    {
        return None;
    }
    let addr = u16::from_le_bytes([b[25], b[26]]);
    let n = u32::from_le_bytes(b[27..31].try_into().ok()?) as usize;
    if !(1..=127).contains(&addr) || n > 32 {
        return None;
    }
    let pipes = b.get(35..35 + 11 * n)?;
    let mut bulk = pipes
        .as_chunks::<11>()
        .0
        .iter()
        .filter(|p| p[0] == 7 && p[1] == 5 && p[3] & 3 == 2 && p[2] & 128 == 0);
    (bulk.next()?[2] == 1 && bulk.next().is_none()).then_some(addr)
}

impl Device {
    pub fn locate(selected: &str) -> Option<Self> {
        let instance = crate::printer::selected_device(selected)?;
        let id: Vec<u16> = instance.encode_utf16().chain([0]).collect();
        let (mut node, mut port, mut kind, mut size) = (0, 0u32, 0, 4);
        // SAFETY: id ends with NUL. CM writes a DWORD to the four-byte property buffer.
        unsafe {
            if CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) != CR_SUCCESS
                || CM_Get_DevNode_PropertyW(
                    node,
                    &DEVPKEY_Device_Address,
                    &mut kind,
                    (&mut port as *mut u32).cast(),
                    &mut size,
                    0,
                ) != CR_SUCCESS
                || kind != DEVPROP_TYPE_UINT32
                || size != 4
                || !(1..=255).contains(&port)
            {
                return None;
            }
        }
        let mut current = parent(node)?;
        let hub = link(current)?;
        let address = port_address(&hub, port)?;
        for _ in 0..7 {
            if let Some(root) = root_key(&link(current)?) {
                return Some(Self {
                    root,
                    hub,
                    port,
                    address,
                });
            }
            current = parent(current)?;
        }
        None
    }
    pub fn matches(&self, filter: &str) -> bool {
        let Some(raw) = query(filter, 0x22200c, None) else {
            return false;
        };
        let units: Vec<_> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        wide(&units).and_then(|s| root_key(&s)).as_ref() == Some(&self.root)
    }
}
