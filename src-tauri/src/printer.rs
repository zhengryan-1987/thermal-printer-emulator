//! Windows RAW spooler for installed ESC/POS printers. Never replay incoming commands.
mod usb;
use crate::commands::PrinterChoice;
use std::ptr::{null, null_mut};
pub(crate) use usb::selected_device;
use windows_sys::Win32::Graphics::Printing::*;

pub fn installed() -> Vec<PrinterChoice> {
    let mut choices = usb::choices();
    choices.extend(queues().into_iter().map(|name| PrinterChoice {
        id: name.clone(),
        label: name,
        usb: false,
    }));
    choices
}

fn queues() -> Vec<String> {
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut size, mut count) = (0, 0);
    // SAFETY: level 4 writes records and their UTF-16 names into the same aligned buffer.
    unsafe {
        EnumPrintersW(flags, null(), 4, null_mut(), 0, &mut size, &mut count);
        if size == 0 || size > 16 * 1024 * 1024 {
            return vec![];
        }
        let mut buffer = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        let start = buffer.as_mut_ptr().cast::<u8>();
        let capacity = size;
        if EnumPrintersW(flags, null(), 4, start, capacity, &mut size, &mut count) == 0
            || count as usize > capacity as usize / size_of::<PRINTER_INFO_4W>()
        {
            return vec![];
        }
        let mut names = Vec::new();
        for record in std::slice::from_raw_parts(start.cast::<PRINTER_INFO_4W>(), count as usize) {
            let address = record.pPrinterName as usize;
            let Some(offset) = address.checked_sub(start as usize) else {
                continue;
            };
            if offset >= capacity as usize || offset % 2 != 0 {
                continue;
            }
            let tail = std::slice::from_raw_parts(
                start.add(offset).cast::<u16>(),
                (capacity as usize - offset) / 2,
            );
            if let Some(n) = tail.iter().position(|&c| c == 0) {
                if let Ok(name) = String::from_utf16(&tail[..n]) {
                    names.push(name);
                }
            }
        }
        names.sort();
        names
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

pub enum Job<'a> {
    Test,
    Order(usize, &'a [u8]),
}

impl Job<'_> {
    fn write(self, mut write: impl FnMut(&[u8]) -> bool) -> bool {
        match self {
            Self::Test => write(b"\x1b@ESC/POS - Printer test\n0123456789\n\n\n\n"),
            Self::Order(stride, bits) => raster(stride, bits, write),
        }
    }
}

pub fn submit(name: &str, job: Job<'_>) -> bool {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = crate::listener::lock(&LOCK);
    if let Some(path) = name.strip_prefix(usb::PREFIX) {
        return usb::submit(path, job);
    }
    if !queues().iter().any(|installed| installed == name) {
        return false;
    }
    let name = wide(name);
    let mut title = wide("Receipt");
    let mut kind = wide("RAW");
    let doc = DOC_INFO_1W {
        pDocName: title.as_mut_ptr(),
        pDatatype: kind.as_mut_ptr(),
        pOutputFile: null_mut(),
    };
    let mut handle = PRINTER_HANDLE::default();
    // SAFETY: buffers and nul-terminated strings live until the synchronous calls return.
    unsafe {
        if OpenPrinterW(name.as_ptr(), &mut handle, null()) == 0 {
            return false;
        }
        let started = StartDocPrinterW(handle, 1, &doc) != 0;
        let ok = started
            && StartPagePrinter(handle) != 0
            && job.write(|mut data| {
                while !data.is_empty() {
                    let mut written = 0;
                    if WritePrinter(
                        handle,
                        data.as_ptr().cast(),
                        data.len() as u32,
                        &mut written,
                    ) == 0
                        || written == 0
                        || written as usize > data.len()
                    {
                        return false;
                    }
                    data = &data[written as usize..];
                }
                true
            })
            && EndPagePrinter(handle) != 0
            && EndDocPrinter(handle) != 0;
        if started && !ok {
            AbortPrinter(handle);
        }
        ClosePrinter(handle);
        ok
    }
}

fn raster(stride: usize, bits: &[u8], mut write: impl FnMut(&[u8]) -> bool) -> bool {
    if !write(b"\x1b@") {
        return false;
    }
    for band in bits.chunks(stride * 128) {
        let rows = band.len() / stride;
        if !write(&[0x1d, b'v', b'0', 0, stride as u8, 0, rows as u8, 0]) || !write(band) {
            return false;
        }
    }
    write(b"\x1bd\x03\x1dV\x01")
}

#[cfg(test)]
mod tests {
    use super::raster;

    #[test]
    fn sends_raster_bands_and_one_cut() {
        let mut bytes = Vec::new();
        assert!(raster(48, &vec![0; 48 * 129], |part| {
            bytes.extend_from_slice(part);
            true
        }));
        assert!(bytes.starts_with(b"\x1b@\x1dv0\x00\x30\x00\x80\x00"));
        assert!(bytes[10 + 48 * 128..].starts_with(b"\x1dv0\x00\x30\x00\x01\x00"));
        assert!(bytes.ends_with(b"\x1bd\x03\x1dV\x01"));
        assert!(!bytes.windows(2).any(|pair| pair == b"\x1bp"));
    }
}
