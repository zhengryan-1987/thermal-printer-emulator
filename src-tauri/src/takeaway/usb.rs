//! Optional Windows Gprinter observer. No writes to the printer or the emulator.
mod device;
#[cfg(test)]
mod tests;

use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout, Instant};
use windows_sys::Win32::System::JobObjects::*;

use crate::listener::{lock, Shared};
use crate::push::{Channel, Push};
use device::Device;

const LIMIT: usize = 2 * 1024 * 1024;
const GAP: Duration = Duration::from_millis(1600);
type Result<T> = std::result::Result<T, &'static str>;

fn tool() -> Option<PathBuf> {
    [
        r"C:\Program Files\USBPcap\USBPcapCMD.exe",
        r"C:\Program Files\Wireshark\extcap\USBPcapCMD.exe",
        r"C:\Program Files (x86)\USBPcap\USBPcapCMD.exe",
        r"C:\Program Files (x86)\Wireshark\extcap\USBPcapCMD.exe",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|p| {
        p.is_file()
            && p.canonicalize().is_ok_and(|s| {
                s.to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .eq_ignore_ascii_case(&p.to_string_lossy())
            })
    })
}
fn command(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    cmd.creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true);
    cmd
}

fn lifetime(child: &Child) -> Result<OwnedHandle> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let process = child.raw_handle().ok_or("failed")?;
    // SAFETY: the job has a single owner, the borrowed process handle stays live,
    // and the limits buffer matches JobObjectExtendedLimitInformation.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err("failed");
        }
        let owner = OwnedHandle::from_raw_handle(job);
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(job, process) == 0
        {
            return Err("failed");
        }
        Ok(owner)
    }
}

async fn query(exe: &Path, args: &[&str]) -> Result<String> {
    let output = timeout(Duration::from_secs(8), command(exe).args(args).output())
        .await
        .map_err(|_| "failed")?
        .map_err(|_| "failed")?;
    if !output.status.success() || output.stdout.len() > 512 * 1024 {
        return Err("failed");
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
async fn locate(selected: &str) -> Result<Device> {
    let selected = selected.to_owned();
    tokio::task::spawn_blocking(move || Device::locate(&selected))
        .await
        .map_err(|_| "failed")?
        .ok_or("missing")
}

async fn filter(exe: &Path, device: &Device) -> Result<(String, u16)> {
    let list = query(exe, &["--extcap-interfaces"]).await?;
    let target = device.clone();
    let (path, bus) = tokio::task::spawn_blocking(move || {
        let mut matches = list.lines().filter_map(|l| {
            let name = l.strip_prefix("interface {value=")?.split('}').next()?;
            let bus = name.strip_prefix(r"\\.\USBPcap")?.parse::<u16>().ok()?;
            (bus > 0 && name == format!(r"\\.\USBPcap{bus}") && target.matches(name))
                .then(|| (name.to_owned(), bus))
        });
        let one = matches.next()?;
        matches.next().is_none().then_some(one)
    })
    .await
    .map_err(|_| "failed")?
    .ok_or("missing")?;
    let config = query(exe, &["--extcap-interface", &path, "--extcap-config"]).await?;
    let key = format!("}}{{value={}}}{{display=", device.address);
    if !config.contains("{call=--devices}")
        || config
            .lines()
            .filter(|s| {
                s.starts_with("value {arg=") && s.contains(&key) && s.contains("}{enabled=true}")
            })
            .count()
            != 1
    {
        return Err("missing");
    }
    Ok((path, bus))
}

// https://desowin.org/usbpcap/captureformat.html
async fn header(reader: &mut (impl AsyncRead + Unpin)) -> Result<usize> {
    let mut h = [0u8; 24];
    reader.read_exact(&mut h).await.map_err(|_| "failed")?;
    if h[..8] != [212, 195, 178, 161, 2, 0, 4, 0] || h[20..] != 249u32.to_le_bytes() {
        return Err("failed");
    }
    Ok(u32::from_le_bytes(h[16..20].try_into().map_err(|_| "failed")?) as usize)
}

enum Record {
    Ignore,
    Failed,
    Write(Vec<u8>),
}
async fn record(
    reader: &mut (impl AsyncRead + Unpin),
    bus: u16,
    address: u16,
    snap: usize,
) -> Result<Record> {
    let mut h = [0u8; 16];
    reader.read_exact(&mut h).await.map_err(|_| "failed")?;
    let size = u32::from_le_bytes(h[8..12].try_into().map_err(|_| "failed")?) as usize;
    if !(27..=snap.min(LIMIT)).contains(&size) || h[8..12] != h[12..16] {
        return Err("failed");
    }
    let mut b = vec![0; size];
    reader.read_exact(&mut b).await.map_err(|_| "failed")?;
    if b[17..19] != bus.to_le_bytes() || b[19..21] != address.to_le_bytes() {
        return Err("missing");
    }
    let offset = u16::from_le_bytes([b[0], b[1]]) as usize;
    if offset < 27 || offset > size || b[23..27] != ((size - offset) as u32).to_le_bytes() {
        return Err("failed");
    }
    if b[21] != 1 || b[22] != 3 {
        return Ok(Record::Ignore);
    }
    if b[16] & 1 == 1 {
        return Ok(if b[10..14] != [0; 4] {
            Record::Failed
        } else {
            Record::Ignore
        });
    }
    b.drain(..offset);
    Ok(Record::Write(b))
}

async fn session(shared: &Shared, printer: &str, push: &Push) -> Result<()> {
    let exe = tokio::task::spawn_blocking(tool)
        .await
        .map_err(|_| "failed")?
        .ok_or("driver")?;
    let device = locate(printer).await?;
    let (path, bus) = filter(&exe, &device).await?;
    if locate(printer).await? != device {
        return Err("missing");
    }
    let mut child = command(&exe)
        .args([
            "-d",
            &path,
            "--devices",
            &device.address.to_string(),
            "-o",
            "-",
        ])
        .spawn()
        .map_err(|_| "failed")?;
    let _job = lifetime(&child)?;
    let mut reader = child.stdout.take().ok_or("failed")?;
    let snap = timeout(Duration::from_secs(40), header(&mut reader))
        .await
        .map_err(|_| "failed")??;
    *lock(&shared.takeaway_status) = "listening";
    let mut check = tokio::time::interval(Duration::from_secs(1));
    let mut bytes = Vec::new();
    let mut failed = false;
    let mut last = Instant::now();
    loop {
        // Keep a partially read packet alive across timers. Cancelling read_exact
        // on every tick would lose bytes and misalign the next pcap header.
        let next = record(&mut reader, bus, device.address, snap);
        tokio::pin!(next);
        let packet = loop {
            tokio::select! {
                result = &mut next => break result?,
                _ = check.tick() => {
                    if locate(printer).await? != device {
                        return Err("missing");
                    }
                    if last.elapsed() < GAP {
                        continue;
                    }
                    failed = false;
                    if bytes.is_empty() {
                        continue;
                    }
                    let raw = std::mem::take(&mut bytes);
                    let orders = tokio::task::spawn_blocking(move || super::orders(&raw))
                        .await.map_err(|_| "failed")?;
                    for order in orders {
                        *lock(&shared.takeaway_status) = "listening";
                        shared.push.takeaway(&shared.settings, push.clone(), order);
                    }
                }
            }
        };
        match packet {
            Record::Ignore => continue,
            Record::Write(piece) if !failed && piece.len() <= LIMIT - bytes.len() => {
                bytes.extend(piece)
            }
            _ => {
                failed = true;
                bytes.clear();
                *lock(&shared.takeaway_status) = "write";
            }
        }
        last = Instant::now();
    }
}

pub(crate) async fn watch(shared: Arc<Shared>) {
    loop {
        let (on, printer, push) = {
            let s = lock(&shared.settings);
            (s.takeaway_usb, s.printer.clone(), s.push.clone())
        };
        if !on || push.channel != Channel::Bark {
            *lock(&shared.takeaway_status) = if on { "bark" } else { "off" };
            shared.takeaway_changes.notified().await;
            continue;
        }
        *lock(&shared.takeaway_status) = "connecting";
        tokio::select! {
            _ = shared.takeaway_changes.notified() => continue,
            result = session(&shared, &printer, &push) => {
                *lock(&shared.takeaway_status) = result.err().unwrap_or("failed");
            }
        }
        tokio::select! {
            _ = shared.takeaway_changes.notified() => {},
            _ = sleep(Duration::from_secs(10)) => {}
        }
    }
}
