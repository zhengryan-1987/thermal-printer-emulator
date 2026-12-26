//! Optional text-only notifications. Only known HTTPS endpoints receive receipt data.
pub(crate) mod bark;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::escpos::model::Block;
use crate::listener::lock;
use crate::settings::Settings;
use crate::takeaway::Notification;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    Off,
    Bark,
    Wecom,
    Feishu,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Push {
    pub channel: Channel,
    pub url: String,
}

impl std::fmt::Debug for Push {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Push")
            .field("channel", &self.channel)
            .finish_non_exhaustive()
    }
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

impl Push {
    pub fn valid(&self) -> bool {
        if self.channel == Channel::Off {
            return self.url.is_empty();
        }
        if self.url.len() > 1024 {
            return false;
        }
        let prefix = match self.channel {
            Channel::Bark => "https://api.day.app/",
            Channel::Wecom => "https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=",
            Channel::Feishu => "https://open.feishu.cn/open-apis/bot/v2/hook/",
            Channel::Off => return false,
        };
        self.url.strip_prefix(prefix).is_some_and(token)
    }

    fn request(&self, text: &str) -> Option<(Url, Value)> {
        self.payload(text, None)
    }

    fn payload(&self, text: &str, delivery: Option<&Notification>) -> Option<(Url, Value)> {
        if delivery.is_some() && self.channel != Channel::Bark {
            return None;
        }
        if !self.valid() {
            return None;
        }
        let mut url = Url::parse(&self.url).ok()?;
        let body = match self.channel {
            Channel::Off => return None,
            Channel::Bark => {
                let key = url.path().trim_start_matches('/').to_owned();
                url.set_path("/push");
                match delivery {
                    Some(order) => {
                        json!({"device_key":key,"title":order.title(),"body":order.body()})
                    }
                    None => {
                        json!({"device_key": key, "title": bark::title(text), "body": bark::layout(text)})
                    }
                }
            }
            Channel::Wecom => json!({"msgtype":"text","text":{"content":text}}),
            Channel::Feishu => json!({"msg_type":"text","content":{"text":text}}),
        };
        Some((url, body))
    }

    fn accepted(&self, response: &Value) -> bool {
        match self.channel {
            Channel::Off => false,
            Channel::Bark => response["code"] == 200,
            Channel::Wecom => response["errcode"] == 0,
            Channel::Feishu => {
                response
                    .get("code")
                    .or_else(|| response.get("StatusCode"))
                    .and_then(Value::as_i64)
                    == Some(0)
            }
        }
    }

    pub async fn send(&self, text: &str) -> Option<()> {
        self.post(self.request(text)?).await
    }

    async fn post(&self, (url, body): (Url, Value)) -> Option<()> {
        static CLIENT: OnceLock<Option<Client>> = OnceLock::new();
        let client = CLIENT
            .get_or_init(|| {
                let _ = rustls::crypto::ring::default_provider().install_default();
                Client::builder()
                    .https_only(true)
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(8))
                    .build()
                    .ok()
            })
            .as_ref()?;
        let mut response = client.post(url).json(&body).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > 16384 {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        self.accepted(&serde_json::from_slice(&bytes).ok()?)
            .then_some(())
    }
}

// WeCom limits a text message to 2048 UTF-8 bytes. Leave room for an ellipsis.
pub fn receipt_text(blocks: &[Block], channel: Channel) -> String {
    // Bark extracts payment details near the end before limiting its outgoing summary.
    let limit = if channel == Channel::Bark {
        64 * 1024 - 3
    } else {
        2045
    };
    let mut text = String::new();
    for block in blocks {
        let Block::Line { segments, .. } = block else {
            continue;
        };
        let mut end = 0;
        for segment in segments {
            if segment.x as usize > end && end != 0 && text.len() < limit {
                text.push(' ');
            }
            for ch in segment.text.chars() {
                if text.len() + ch.len_utf8() > limit {
                    text.push('…');
                    return text;
                }
                text.push(ch);
            }
            end = segment.x as usize + segment.advance as usize * segment.text.chars().count();
        }
        if text.len() < limit && !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
    }
    text.trim().to_owned()
}

enum Message {
    Sale(String),
    Takeaway(Notification),
}
#[derive(Default)]
pub struct Queue(OnceLock<mpsc::Sender<(Push, Message)>>);

impl Queue {
    pub fn enqueue(&self, settings: &Arc<Mutex<Settings>>, target: Push, text: String) {
        if text.is_empty() {
            return;
        }
        self.submit(settings, target, Message::Sale(text))
    }

    pub(crate) fn takeaway(
        &self,
        settings: &Arc<Mutex<Settings>>,
        target: Push,
        order: Notification,
    ) {
        if target.channel == Channel::Bark {
            self.submit(settings, target, Message::Takeaway(order))
        }
    }

    fn submit(&self, settings: &Arc<Mutex<Settings>>, target: Push, message: Message) {
        let tx = self.0.get_or_init(|| {
            let (tx, mut rx) = mpsc::channel::<(Push, Message)>(16);
            let settings = Arc::clone(settings);
            tokio::spawn(async move {
                let mut sent = crate::takeaway::Sent::default();
                while let Some((target, message)) = rx.recv().await {
                    if lock(&settings).push != target {
                        continue;
                    }
                    let result = match message {
                        Message::Sale(text) => target.send(&text).await,
                        Message::Takeaway(order) => {
                            let day = chrono::Local::now().date_naive();
                            if sent.contains(day, &order) {
                                continue;
                            }
                            let Some(payload) = target.payload("", Some(&order)) else {
                                continue;
                            };
                            let result = target.post(payload).await;
                            if result.is_some() {
                                sent.remember(day, order);
                            }
                            result
                        }
                    };
                    if result.is_none() {
                        log::warn!("receipt_push_failed channel={:?}", target.channel);
                    }
                }
            });
            tx
        });
        if tx.try_send((target, message)).is_err() {
            log::warn!("receipt_push_queue_full");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::Capture;
    use crate::escpos::{codepage::CodePage, model::Paper};
    use crate::listener::Shared;
    use crate::receipts::{ReceiptState, Receipts};

    fn target(channel: Channel, url: &str) -> Push {
        Push {
            channel,
            url: url.into(),
        }
    }

    #[test]
    fn delivery_cuts_send_only_items_to_bark_and_leave_sales_alone() {
        use crate::takeaway::tests::{BAG, TAO};
        for channel in [Channel::Bark, Channel::Off, Channel::Wecom, Channel::Feishu] {
            let settings = Settings {
                push: target(channel, "https://api.day.app/example"),
                ..Settings::default()
            };
            let shared = Shared::new(Receipts::default(), settings);
            let (tx, mut rx) = mpsc::channel(8);
            shared.push.0.set(tx).expect("mock queue");
            let mut capture = Capture::new(
                "127.0.0.1:9100".parse().expect("address"),
                Paper::Mm58,
                CodePage::Gbk,
                &shared,
            );
            for ticket in [BAG, TAO] {
                for chunk in encoding_rs::GBK.encode(ticket).0.chunks(7) {
                    capture.feed(chunk).expect("ticket fragment");
                }
                capture.feed(b"\x1dV\x01").expect("cut");
            }
            assert!(lock(&shared.receipts).summaries().is_empty());
            let history = lock(&shared.takeaways).snapshot();
            assert_eq!(history.len(), 2);
            let json = serde_json::to_value(history).expect("view");
            assert_eq!(json[0]["platform"], "taobao");
            assert_eq!(json[0]["items"][0]["quantity"], 8);
            assert_eq!(json[0]["items"][1]["number"], 2);
            assert!(!json.to_string().contains("12345678901"));
            if channel == Channel::Bark {
                for (title, item) in [
                    ("袋鼠来了#17（共2样）", "2、【蓝色】【细头】【2个】彩笔"),
                    ("桃桃来了#1（共2样）", "1、【A4黑白单面】【8个】文件打印"),
                ] {
                    let (target, Message::Takeaway(order)) = rx.try_recv().expect("delivery")
                    else {
                        panic!("expected delivery")
                    };
                    let (_, payload) = target.payload("", Some(&order)).expect("Bark");
                    assert_eq!(payload["title"], title);
                    assert!(payload["body"].as_str().expect("text").contains(item));
                    assert!(!payload.to_string().contains("12345678901"));
                }
            }
            assert!(rx.try_recv().is_err());
            capture
                .feed(&encoding_rs::GBK.encode("美团闪购物袋 3.00\n").0)
                .expect("sale");
            capture.finish(ReceiptState::Done);
            assert_eq!(lock(&shared.receipts).summaries().len(), 1);
            if channel != Channel::Off {
                assert!(matches!(rx.try_recv().expect("sale").1, Message::Sale(_)));
            }
        }
    }

    #[test]
    fn rejects_other_hosts_and_extra_parameters() {
        assert!(Push::default().request("text").is_none());
        for url in [
            "http://api.day.app/key",
            "https://api.day.app.evil.test/key",
            "https://api.day.app/",
            "https://api.day.app/a?url=x",
            "https://api.day.app/a/b",
        ] {
            assert!(!target(Channel::Bark, url).valid());
        }
        assert!(!target(Channel::Feishu, "https://api.day.app/key").valid());
    }

    #[test]
    fn maps_payloads_and_checks_service_status() {
        let bark = target(Channel::Bark, "https://api.day.app/example_key");
        let (url, body) = bark.request("小票").expect("Bark");
        assert_eq!(url.as_str(), "https://api.day.app/push");
        assert_eq!(body["device_key"], "example_key");
        assert_eq!(body["body"], "小票");
        assert!(!format!("{bark:?}").contains("example_key"));
        assert!(bark.accepted(&json!({"code":200})));
        let wecom = target(
            Channel::Wecom,
            "https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=sample-1",
        );
        assert_eq!(
            wecom.request("小票").expect("WeCom").1,
            json!({"msgtype":"text","text":{"content":"小票"}})
        );
        assert!(wecom.accepted(&json!({"errcode":0})));
        let feishu = target(
            Channel::Feishu,
            "https://open.feishu.cn/open-apis/bot/v2/hook/sample-1",
        );
        assert_eq!(
            feishu.request("小票").expect("Feishu").1,
            json!({"msg_type":"text","content":{"text":"小票"}})
        );
        assert!(feishu.accepted(&json!({"code":0})));
        assert!(feishu.accepted(&json!({"StatusCode":0})));
        for provider in [bark, wecom, feishu] {
            assert!(!provider.accepted(&json!({"code":403,"errcode":100})));
            assert!(!provider.accepted(&json!({})));
        }
    }

    #[test]
    fn bark_reads_payment_after_long_receipts_before_limiting_the_body() {
        let text = format!(
            "流水号:83\n商品 单价 数量 价格\n{}合计 200 300.00\n支付宝 300.00\n让价 -3.00",
            "1.英语本 1.50 2/个 3.00\n".repeat(100)
        );
        let settings = Settings {
            push: target(Channel::Bark, "https://api.day.app/key"),
            ..Settings::default()
        };
        let shared = Shared::new(Receipts::default(), settings);
        let (tx, mut rx) = mpsc::channel(1);
        shared.push.0.set(tx).expect("mock queue");
        let mut capture = Capture::new(
            "127.0.0.1:9100".parse().expect("address"),
            Paper::Mm58,
            CodePage::Gbk,
            &shared,
        );
        capture
            .feed(&encoding_rs::GBK.encode(&text).0)
            .expect("feed");
        capture.finish(ReceiptState::Done);
        let (target, Message::Sale(body)) = rx.try_recv().expect("push") else {
            panic!("expected sale")
        };
        let (_, request) = target.request(&body).expect("payload");
        assert_eq!(request["title"], "83号（支付宝:300元，让价:3元）");
        let body = request["body"].as_str().expect("body");
        assert!(
            body.len() <= 2048
                && body.contains("1.英语本 1.50 2/个 3.00")
                && body.ends_with("…\n合计                             200   300.00")
        );
    }

    #[test]
    fn sends_only_complete_text_receipts_once_per_cut_or_eof() {
        let settings = Settings {
            push: target(Channel::Bark, "https://api.day.app/key"),
            ..Settings::default()
        };
        let shared = Shared::new(Receipts::default(), settings);
        let (tx, mut rx) = mpsc::channel(8);
        shared.push.0.set(tx).expect("mock queue");
        let start = || {
            Capture::new(
                "127.0.0.1:9100".parse().expect("address"),
                Paper::Mm80,
                CodePage::Gbk,
                &shared,
            )
        };
        let mut capture = start();
        capture.feed(b"\xd6").expect("lead");
        capture
            .feed(b"\xd0\xce\xc4\n123\n\x1dV\x00abc")
            .expect("rest");
        assert!(matches!(rx.try_recv().expect("cut").1, Message::Sale(s) if s=="中文\n123"));
        assert!(rx.try_recv().is_err());
        capture.finish(ReceiptState::Done);
        assert!(matches!(rx.try_recv().expect("eof").1,Message::Sale(s) if s=="abc"));
        for state in [
            ReceiptState::ConnectionError,
            ReceiptState::IdleTimeout,
            ReceiptState::TooLarge,
        ] {
            let mut capture = start();
            capture.feed(b"partial\n").expect("partial");
            capture.finish(state);
        }
        let mut capture = start();
        capture.feed(b"   \n").expect("blank");
        capture.finish(ReceiptState::Done);
        assert!(rx.try_recv().is_err());
        let mut capture = start();
        capture.feed(&[0xd6, 0xd0].repeat(1500)).expect("long");
        capture.finish(ReceiptState::Done);
        let Message::Sale(text) = rx.try_recv().expect("long text").1 else {
            panic!("expected sale")
        };
        assert!(text.len() > 2048);
        assert!(bark::layout(&text).len() <= 2048);
        lock(&shared.settings).push = Push::default();
        let mut capture = start();
        capture.feed(b"disabled\n").expect("disabled");
        capture.finish(ReceiptState::Done);
        assert!(rx.try_recv().is_err());
    }
}
