//! A single writer owns the daily CSV files, independently of the in-memory list.
use chrono::{DateTime, Local};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, SyncSender};
use tauri::{AppHandle, Emitter, Manager};

use crate::escpos::model::Block;
use crate::receipts::ReceiptSummary;

pub fn folder(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_local_data_dir()?.join("Orders"))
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

struct Entry {
    time: u64,
    id: u64,
    body: String,
}

enum Message {
    Order(Entry),
    Flush(mpsc::Sender<()>),
}

pub struct Archive(SyncSender<Message>);

impl Archive {
    pub fn new(app: &AppHandle) -> tauri::Result<Self> {
        let dir = folder(app)?;
        let (tx, rx) = mpsc::sync_channel(4);
        let handle = app.clone();
        std::thread::Builder::new()
            .name("orders-csv".into())
            .spawn(move || {
                while let Ok(message) = rx.recv() {
                    match message {
                        Message::Order(entry) => {
                            if append(&dir, &entry).is_err() {
                                log::error!("csv_write_failed id={}", entry.id);
                                let _ = handle.emit("archive_error", ());
                            }
                        }
                        Message::Flush(ack) => {
                            let _ = ack.send(());
                        }
                    }
                }
            })?;
        Ok(Self(tx))
    }

    pub fn save(&self, receipt: &ReceiptSummary, body: String) {
        let entry = Entry {
            time: receipt.started_at,
            id: receipt.id,
            body,
        };
        if self.0.send(Message::Order(entry)).is_err() {
            log::error!("csv_worker_unavailable id={}", receipt.id);
        }
    }

    pub fn flush(&self) {
        let (tx, rx) = mpsc::channel();
        if self.0.send(Message::Flush(tx)).is_ok() {
            let _ = rx.recv();
        }
    }
}

fn cell(value: &str) -> String {
    let guard = if value
        .trim_start()
        .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
    {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", value.replace('"', "\"\""))
}

fn append(dir: &Path, entry: &Entry) -> io::Result<()> {
    let time = DateTime::from_timestamp_millis(entry.time as i64)
        .ok_or_else(|| io::Error::other("invalid receipt timestamp"))?
        .with_timezone(&Local);
    let day = time.format("%Y-%m-%d");
    fs::create_dir_all(dir)?;
    let open = |path: PathBuf| OpenOptions::new().create(true).append(true).open(path);
    // Excel can lock the daily file. Keep new orders in a separate CSV in that case.
    let mut file = open(dir.join(format!("orders-{day}.csv")))
        .or_else(|_| open(dir.join(format!("orders-{day}-{}-{}.csv", entry.time, entry.id))))?;
    let order = crate::push::bark::order(&entry.body);
    let mut row = String::new();
    if file.metadata()?.len() == 0 {
        row.push_str("\u{feff}接收时间,流水号,订单号,支付方式,实付金额,小票正文\r\n");
    }
    // Keep long identifiers out of Excel's floating point conversion.
    let number = order
        .number
        .map(|n| format!("订单号:{n}"))
        .unwrap_or_default();
    row.push_str(
        &[
            cell(&time.format("%Y-%m-%d %H:%M:%S").to_string()),
            cell(order.serial.as_deref().unwrap_or_default()),
            cell(&number),
            cell(order.method.unwrap_or_default()),
            order.paid.unwrap_or_default(),
            cell(&entry.body),
        ]
        .join(","),
    );
    row.push_str("\r\n");
    file.write_all(row.as_bytes())?;
    file.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_and_spreadsheet_formulas() {
        assert_eq!(cell("a,\"b\"\nc"), "\"a,\"\"b\"\"\nc\"");
        assert_eq!(cell("  =1+1"), "\"'  =1+1\"");
    }

    #[test]
    fn daily_file_appends_full_orders_with_one_header() {
        let dir = std::env::temp_dir().join(format!("order-test-{}", std::process::id()));
        let entry = Entry {
            time: 1700000000000,
            id: 1,
            body: format!(
                "流水号:4\n订单号:1234567890123456789\n{}\n微信支付 70.00",
                "茶".repeat(2100)
            ),
        };
        append(&dir, &entry).expect("first");
        append(&dir, &entry).expect("second");
        let file = fs::read_dir(&dir)
            .expect("directory")
            .next()
            .expect("file")
            .expect("entry")
            .path();
        let content = fs::read_to_string(&file).expect("csv");
        assert_eq!(content.matches("接收时间").count(), 1);
        assert_eq!(content.matches("\"微信\",70,").count(), 2);
        assert!(content.contains(&entry.body));
        fs::remove_file(file).expect("cleanup");
        fs::remove_dir(dir).expect("cleanup");
    }
}
