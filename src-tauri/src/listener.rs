//! TCP listener: accepts print jobs on port 9100, like a network receipt printer. Every
//! connection runs in its own task, so a slow or broken client never blocks the others.

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use crate::capture::Capture;
use crate::receipts::{ReceiptState, Receipts};
use crate::settings::Settings;

const READ_BUFFER_BYTES: usize = 8 * 1024;
/// How long `answers` waits for a connection; a local listener accepts at once.
const PROBE_TIMEOUT: Duration = Duration::from_millis(500);
/// Pause after a failed `accept` (e.g. out of file descriptors), so it does not spin.
const ACCEPT_ERROR_PAUSE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_connections: usize,
    /// A connection that sends nothing for this long is closed.
    pub idle_timeout: Duration,
    /// Until its first bytes, a connection gets only this long: a silent one holds one of
    /// the `max_connections` slots.
    pub first_bytes_timeout: Duration,
    /// Wait between bind attempts while the port is unavailable.
    pub bind_retry: Duration,
    /// Bytes one receipt may take, counted from the end of the previous one (a POS may keep
    /// one connection open for many receipts); past it, the receipt ends `too_large`.
    pub max_receipt_bytes: usize,
}

impl Limits {
    pub const PRODUCTION: Self = Self {
        max_connections: 16,
        idle_timeout: Duration::from_secs(5 * 60),
        first_bytes_timeout: Duration::from_secs(10),
        bind_retry: Duration::from_secs(3),
        max_receipt_bytes: 16 * 1024 * 1024,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BindError {
    PortInUse,
    /// Also Windows' reserved port ranges (Hyper-V / WinNAT), which answer "access denied".
    PermissionDenied,
    Other,
}

impl From<&std::io::Error> for BindError {
    fn from(error: &std::io::Error) -> Self {
        match error.kind() {
            ErrorKind::AddrInUse => Self::PortInUse,
            ErrorKind::PermissionDenied => Self::PermissionDenied,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ListenerStatus {
    Starting,
    Listening { port: u16 },
    Failed { port: u16, error: BindError },
}

/// State the listener writes and the UI commands read.
pub struct Shared {
    pub receipts: Mutex<Receipts>,
    pub status: Mutex<ListenerStatus>,
    /// Paper and code page are read by each new connection.
    pub settings: Arc<Mutex<Settings>>,
    pub(crate) archive: Option<Arc<crate::archive::Archive>>,
    pub(crate) push: crate::push::Queue,
    pub(crate) takeaways: Mutex<crate::takeaway::History>,
    pub(crate) takeaway_status: Mutex<&'static str>,
    #[cfg(windows)]
    pub(crate) takeaway_changes: Notify,
    /// Wakes the UI forwarder after receipts or the status changed. It reads the current
    /// state when it wakes, so a burst of changes is one wake-up: a client printing receipts
    /// as fast as it can never queues memory.
    pub changes: Notify,
}

impl Shared {
    pub fn new(receipts: Receipts, settings: Settings) -> Self {
        Self {
            receipts: Mutex::new(receipts),
            status: Mutex::new(ListenerStatus::Starting),
            settings: Arc::new(Mutex::new(settings)),
            archive: None,
            push: Default::default(),
            takeaways: Mutex::default(),
            takeaway_status: Mutex::new("off"),
            #[cfg(windows)]
            takeaway_changes: Notify::new(),
            changes: Notify::new(),
        }
    }

    pub(crate) fn delivery(&self, target: crate::push::Push, order: crate::takeaway::Notification) {
        if lock(&self.takeaways).record(&order, chrono::Local::now()) {
            self.changed();
        }
        // A failed push can be retried on a new copy without duplicating the UI entry.
        self.push.takeaway(&self.settings, target, order);
    }

    /// Call after changing receipts, deliveries or status.
    pub fn changed(&self) {
        // One stored permit at most: changes made while nobody waits are one wake-up.
        self.changes.notify_one();
    }
}

/// A panic in another task while holding the lock leaves plain data behind (no invariant
/// spans a lock), so keep going instead of spreading the panic.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Binds `addr` (retrying while it is unavailable), then accepts connections until the
/// task is aborted, which also aborts every open connection.
pub async fn run(addr: SocketAddr, limits: Limits, shared: Arc<Shared>) {
    let listener = loop {
        match bind(addr).await {
            Ok(listener) => break listener,
            Err(error) => {
                let status = ListenerStatus::Failed {
                    port: addr.port(),
                    error: BindError::from(&error),
                };
                if set_status(&shared, status) {
                    log::warn!("bind_failed addr={addr} error={error}");
                }
                sleep(limits.bind_retry).await;
            }
        }
    };
    let port = listener
        .local_addr()
        .map(|local| local.port())
        .unwrap_or(addr.port());
    set_status(&shared, ListenerStatus::Listening { port });
    log::info!("listening addr={addr} port={port}");

    let connections = Arc::new(Semaphore::new(limits.max_connections));
    // Owned here, so dropping this future (a restart aborts the task) aborts them all.
    let mut tasks = JoinSet::new();
    loop {
        while let Some(ended) = tasks.try_join_next() {
            // The default panic hook writes to stderr only: get it into the log file too.
            if let Err(error) = ended {
                if error.is_panic() {
                    log::error!("connection_panicked error={error}");
                }
            }
        }
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                log::warn!("accept_failed error={error}");
                sleep(ACCEPT_ERROR_PAUSE).await;
                continue;
            }
        };
        let Ok(permit) = Arc::clone(&connections).try_acquire_owned() else {
            log::warn!("connection_refused peer={peer} reason=too_many_connections");
            continue; // Dropping the stream closes it.
        };
        let shared = Arc::clone(&shared);
        tasks.spawn(async move {
            receive(stream, peer, limits, &shared).await;
            drop(permit);
        });
    }
}

/// Binds without stealing a port another app holds. `SO_REUSEADDR` is what lets a rebind
/// succeed while old connections of ours sit in TIME_WAIT (30–60 s after a restart or a
/// relaunch), but on macOS it also lets a wildcard bind share a port another app listens on
/// at one address (or the reverse): we would say "Listening" while that app got the jobs.
/// On Linux it never allows that, so it is always on. On macOS, it is used only when
/// nothing answers on the port, i.e. what holds it is TIME_WAIT. Windows needs neither (its
/// `SO_REUSEADDR` would allow stealing).
async fn bind(addr: SocketAddr) -> std::io::Result<TcpListener> {
    let reuse = cfg!(all(unix, not(target_os = "macos")));
    match bind_with(addr, reuse) {
        Err(error)
            if cfg!(target_os = "macos")
                && error.kind() == ErrorKind::AddrInUse
                && !answers(addr).await =>
        {
            bind_with(addr, true)
        }
        result => result,
    }
}

fn bind_with(addr: SocketAddr, reuse: bool) -> std::io::Result<TcpListener> {
    let socket = match addr {
        SocketAddr::V4(_) => TcpSocket::new_v4()?,
        SocketAddr::V6(_) => TcpSocket::new_v6()?,
    };
    socket.set_reuseaddr(reuse)?;
    socket.bind(addr)?;
    socket.listen(1024)
}

/// Whether something accepts connections on `addr`'s port: on loopback for a wildcard
/// address. ponytail: a listener on another specific address (a LAN IP) is not probed, so
/// a wildcard bind on macOS can still share with it; probe each interface if that matters.
async fn answers(addr: SocketAddr) -> bool {
    let mut probe = addr;
    if probe.ip().is_unspecified() {
        probe.set_ip(match addr {
            SocketAddr::V4(_) => std::net::Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    matches!(
        timeout(PROBE_TIMEOUT, TcpStream::connect(probe)).await,
        Ok(Ok(_))
    )
}

const ESC: u8 = 0x1b;
const DLE: u8 = 0x10;
const FS: u8 = 0x1c;
const GS: u8 = 0x1d;
/// `ESC %`: what PJL's Universal Exit Language (`ESC %-12345X`) opens with.
const UEL: u8 = b'%';

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Accept,
    Reject,
    /// Only a lone `ESC` so far: the next byte decides.
    Incomplete,
}

/// Decision 5: a print job opens with an ESC/POS command: `ESC …` (most libraries send
/// `ESC @` first, some a setting like `ESC a`), `GS …`, `FS …` or a status query `DLE …`.
/// Port scanners probing 9100 open with something else: HTTP `G`, TLS `0x16`, PJL `@PJL`,
/// PJL's UEL `ESC %-12345X`, Redis `*`, a null byte. `ESC %` is not an ESC/POS command:
/// turning it away is what stops the UEL.
fn classify(head: &[u8]) -> Verdict {
    match head {
        [] | [ESC] => Verdict::Incomplete,
        [ESC, UEL, ..] => Verdict::Reject,
        [ESC, ..] | [DLE, ..] | [FS, ..] | [GS, ..] => Verdict::Accept,
        _ => Verdict::Reject,
    }
}

/// Reads one connection to its end and turns it into receipts (`capture.rs`). Decoding
/// starts once the first bytes pass `classify`: a connection that closes without sending
/// anything, or is rejected, leaves nothing behind.
async fn receive(mut stream: TcpStream, peer: SocketAddr, limits: Limits, shared: &Shared) {
    let started = Instant::now();
    let mut buffer = vec![0u8; READ_BUFFER_BYTES];
    let mut capture: Option<Capture> = None;
    // Bytes read before the verdict: a lone `ESC` at most, plus the read that decides.
    let mut head: Vec<u8> = Vec::new();
    let mut received = 0u64;

    let state = loop {
        let wait = match capture {
            Some(_) => limits.idle_timeout,
            None => limits.first_bytes_timeout,
        };
        let read = match timeout(wait, stream.read(&mut buffer)).await {
            Err(_) => break ReceiptState::IdleTimeout,
            Ok(Ok(0)) => break ReceiptState::Done,
            Ok(Ok(read)) => read,
            Ok(Err(error)) => {
                log::warn!("read_failed peer={peer} error={error}");
                break ReceiptState::ConnectionError;
            }
        };
        received += read as u64;
        let fed = match capture.as_mut() {
            Some(capture) => capture.feed(&buffer[..read]),
            None => {
                head.extend_from_slice(&buffer[..read]);
                match classify(&head) {
                    Verdict::Incomplete => continue,
                    Verdict::Reject => {
                        let first = &head[..head.len().min(4)];
                        log::info!("connection_rejected peer={peer} first_bytes={first:02x?}");
                        return;
                    }
                    Verdict::Accept => {}
                }
                log::info!("connection_accepted peer={peer}");
                let (paper, code_page) = {
                    let settings = lock(&shared.settings);
                    (settings.paper, settings.code_page())
                };
                capture
                    .insert(Capture::new(peer, paper, code_page, shared))
                    .feed(&std::mem::take(&mut head))
            }
        };
        let open = capture.as_ref().map_or(0, Capture::open_bytes);
        if fed.is_err() || open > limits.max_receipt_bytes as u64 {
            break ReceiptState::TooLarge;
        }
        let replies = capture
            .as_mut()
            .map(Capture::take_replies)
            .unwrap_or_default();
        if !replies.is_empty() {
            // A client that never reads its replies must not hold the task forever.
            match timeout(limits.idle_timeout, stream.write_all(&replies)).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    log::warn!("reply_failed peer={peer} error={error}");
                    break ReceiptState::ConnectionError;
                }
                Err(_) => break ReceiptState::IdleTimeout,
            }
        }
    };

    let Some(capture) = capture else {
        return;
    };
    let receipts = capture.finish(state);
    log::info!(
        "connection_ended peer={peer} state={state:?} bytes={received} receipts={receipts} ms={}",
        started.elapsed().as_millis()
    );
}

/// Stores and announces a new status. False when it did not change.
fn set_status(shared: &Shared, status: ListenerStatus) -> bool {
    {
        let mut current = lock(&shared.status);
        if *current == status {
            return false;
        }
        *current = status;
    }
    shared.changed();
    true
}

#[cfg(test)]
mod tests {
    use super::{classify, Verdict};

    #[test]
    fn accepts_escpos_openings() {
        for head in [
            &b"\x1b@"[..],
            b"\x1b@Hello",
            b"\x10\x04\x01",
            b"\x1dV\x00",
            // Libraries that skip `ESC @` and open with a setting.
            b"\x1ba\x01Total",
            b"\x1b!\x30",
            b"\x1bt\x02",
            b"\x1c.",
        ] {
            assert_eq!(classify(head), Verdict::Accept, "{head:02x?}");
        }
    }

    #[test]
    fn waits_for_the_byte_after_esc() {
        assert_eq!(classify(b""), Verdict::Incomplete);
        assert_eq!(classify(b"\x1b"), Verdict::Incomplete);
    }

    #[test]
    fn rejects_other_protocols_and_plain_text() {
        for head in [
            &b"GET / HTTP/1.1\r\n"[..],
            b"\x16\x03\x01",
            b"@PJL INFO STATUS",
            b"\x1b%-12345X@PJL",
            b"*1\r\n$4\r\nPING",
            b"\x00",
            b"Hello\n",
        ] {
            assert_eq!(classify(head), Verdict::Reject, "{head:02x?}");
        }
    }
}
