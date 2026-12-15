//! Opt-in Feishu Bitable sync. Receipt bodies never enter the settings file or disk queue.
mod api;
mod rows;
mod secure;

use crate::{escpos::model::Block, listener::lock, receipts::ReceiptSummary};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

const STORAGE: &str = "bitable.storage";
const INVALID: &str = "bitable.invalid";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Serialize, Deserialize)]
struct Config {
    app_id: String,
    secret: String,
    base: String,
    orders: String,
    items: String,
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn base_token(s: &str) -> Result<String> {
    if identifier(s) {
        return Ok(s.to_owned());
    }
    let url = reqwest::Url::parse(s).map_err(|_| INVALID)?;
    let host = url.host_str().ok_or(INVALID)?;
    if url.scheme() != "https" || !(host == "feishu.cn" || host.ends_with(".feishu.cn")) {
        return Err(INVALID);
    }
    let mut parts = url.path_segments().ok_or(INVALID)?;
    if parts.next() != Some("base") {
        return Err(INVALID);
    }
    parts
        .next()
        .filter(|v| identifier(v))
        .map(str::to_owned)
        .ok_or(INVALID)
}

impl Config {
    fn validate(&self) -> Result<()> {
        if !identifier(&self.app_id)
            || !self.app_id.starts_with("cli_")
            || self.secret.is_empty()
            || self.secret.len() > 512
            || !identifier(&self.base)
            || ![&self.orders, &self.items]
                .iter()
                .all(|s| s.is_empty() || identifier(s))
        {
            return Err(INVALID);
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct Status {
    app_id: String,
    base: String,
    enabled: bool,
    pending: usize,
    synced: usize,
    failed: Option<&'static str>,
    skipped: usize,
}
struct Entry {
    time: u64,
    body: String,
}
#[derive(Default)]
struct State {
    config: Option<Arc<Config>>,
    queue: VecDeque<Arc<Entry>>,
    synced: usize,
    skipped: usize,
    failed: Option<&'static str>,
}
pub struct Archive {
    path: PathBuf,
    state: Mutex<State>,
    change: tokio::sync::Mutex<()>,
    wake: Notify,
}

impl Archive {
    pub fn new(path: PathBuf) -> Arc<Self> {
        let mut state = State::default();
        match secure::load(&path) {
            Ok(config) => state.config = config.map(Arc::new),
            Err(error) => state.failed = Some(error),
        }
        Arc::new(Self {
            path,
            state: Mutex::new(state),
            change: Default::default(),
            wake: Notify::new(),
        })
    }

    pub fn enabled(&self) -> bool {
        lock(&self.state).config.is_some()
    }

    pub fn status(&self) -> Status {
        let s = lock(&self.state);
        let cfg = s.config.as_ref();
        Status {
            app_id: cfg.map(|c| c.app_id.clone()).unwrap_or_default(),
            base: cfg.map(|c| c.base.clone()).unwrap_or_default(),
            enabled: cfg.is_some(),
            pending: s.queue.len(),
            synced: s.synced,
            failed: s.failed,
            skipped: s.skipped,
        }
    }

    pub async fn configure(
        &self,
        action: &str,
        app_id: String,
        secret: String,
        base: String,
    ) -> Result<Status> {
        let _change = self.change.lock().await;
        if action == "disable" {
            let path = self.path.clone();
            tokio::task::spawn_blocking(move || match std::fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(_) => Err(STORAGE),
            })
            .await
            .map_err(|_| STORAGE)??;
            *lock(&self.state) = State::default();
        } else if action == "retry" {
            self.wake.notify_one();
        } else if matches!(action, "test" | "init") {
            let old = lock(&self.state).config.clone();
            let secret = if secret.is_empty() {
                old.as_ref()
                    .filter(|cfg| cfg.app_id == app_id)
                    .ok_or(INVALID)?
                    .secret
                    .clone()
            } else {
                secret
            };
            let mut cfg = Config {
                app_id,
                secret,
                base: base_token(base.trim())?,
                orders: String::new(),
                items: String::new(),
            };
            let session = api::Session::login(&cfg).await?;
            let tables = session.tables().await?;
            if action == "init" {
                if old
                    .as_ref()
                    .is_some_and(|c| c.app_id != cfg.app_id || c.base != cfg.base)
                {
                    return Err("bitable.switch");
                }
                session.init(&mut cfg, &tables).await?;
                let path = self.path.clone();
                let cfg =
                    tokio::task::spawn_blocking(move || secure::save(&path, &cfg).map(|_| cfg))
                        .await
                        .map_err(|_| STORAGE)??;
                let mut state = lock(&self.state);
                state.config = Some(Arc::new(cfg));
                state.failed = None;
                self.wake.notify_one();
            }
        } else {
            return Err(INVALID);
        }
        Ok(self.status())
    }

    pub fn save(&self, receipt: &ReceiptSummary, body: String) {
        if body.trim().is_empty() {
            return;
        }
        let mut s = lock(&self.state);
        if s.config.is_none() {
            return;
        }
        if s.queue.len() >= 100 || body.chars().count() > 20000 {
            s.skipped += 1;
            return;
        }
        s.queue.push_back(Arc::new(Entry {
            time: receipt.started_at,
            body,
        }));
        self.wake.notify_one();
    }

    pub async fn run(self: Arc<Self>) {
        let mut session = None;
        let mut current: Option<Arc<Config>> = None;
        loop {
            self.wake.notified().await;
            loop {
                let (cfg, entry) = {
                    let s = lock(&self.state);
                    let (Some(cfg), Some(entry)) = (s.config.clone(), s.queue.front().cloned())
                    else {
                        break;
                    };
                    (cfg, entry)
                };
                if !current.as_ref().is_some_and(|v| Arc::ptr_eq(v, &cfg)) {
                    session = None;
                    current = Some(cfg.clone());
                }
                let rows = rows::parse(entry.time, &entry.body);
                let outcome = async {
                    if session.as_ref().is_none_or(api::Session::expired) {
                        session = Some(api::Session::login(&cfg).await?);
                    }
                    session.as_ref().ok_or(INVALID)?.sync(&cfg, &rows).await
                }
                .await;
                {
                    let mut s = lock(&self.state);
                    if !s.config.as_ref().is_some_and(|v| Arc::ptr_eq(v, &cfg)) {
                        continue;
                    }
                    s.failed = outcome.err();
                    if outcome.is_ok() {
                        s.queue.pop_front();
                        s.synced += 1;
                    }
                }
                if outcome.is_err() {
                    session = None;
                    tokio::select! {_=tokio::time::sleep(Duration::from_secs(60))=>{},_=self.wake.notified()=>{}}
                } else {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
            }
        }
    }
}

pub fn text(blocks: &[Block]) -> String {
    let mut body = String::new();
    for block in blocks {
        if let Block::Line { segments, .. } = block {
            let mut end = 0;
            for segment in segments {
                if end > 0 && segment.x as usize > end {
                    body.push(' ');
                }
                body.push_str(&segment.text);
                end = segment.x as usize + segment.advance as usize * segment.text.chars().count();
            }
            body.push('\n');
        }
    }
    body.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_base_links_without_forwarding_arbitrary_urls() {
        assert_eq!(
            base_token("https://example.feishu.cn/base/ABC123?table=tbl123").as_deref(),
            Ok("ABC123")
        );
        assert!(base_token("https://example.feishu.cn.evil.org/base/a").is_err());
        assert!(base_token("https://example.feishu.cn/wiki/abc").is_err());
        assert!(base_token("a/b").is_err());
    }
}
