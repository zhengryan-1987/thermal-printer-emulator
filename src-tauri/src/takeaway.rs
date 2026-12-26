//! Text-only delivery orders. Do not forward the customer block or the raw receipt.
use std::sync::LazyLock;

use regex::Regex;

use crate::escpos::{command::Command, parser::Parser};

#[cfg(test)]
pub(crate) mod tests;
#[cfg(windows)]
pub(crate) mod usb;

const REVIEW: &str = "商品明细未核对，请查看商家端";
const MAX_TEXT: usize = 64 * 1024;

pub(crate) fn candidate(raw: &[u8]) -> bool {
    let prefix = &raw[..raw.len().min(MAX_TEXT)];
    prefix.windows(4).any(|w| {
        matches!(
            w,
            b"\xc3\xc0\xcd\xc5" | b"\xcc\xd4\xb1\xa6" | b"\xe7\xbe\x8e\xe5" | b"\xe6\xb7\x98\xe5"
        )
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Notification {
    pub title: String,
    pub body: String,
}

#[derive(Default)]
pub(crate) struct Sent(std::collections::VecDeque<(chrono::NaiveDate, String, bool)>);

impl Sent {
    pub fn contains(&self, day: chrono::NaiveDate, order: &Notification) -> bool {
        self.0.iter().any(|(date, title, complete)| {
            *date == day && title == &order.title && (*complete || order.body == REVIEW)
        })
    }

    pub fn remember(&mut self, day: chrono::NaiveDate, order: Notification) {
        if self.0.len() == 512 {
            self.0.pop_front();
        }
        self.0.push_back((day, order.title, order.body != REVIEW));
    }
}

fn pattern(s: &str) -> Regex {
    Regex::new(s).expect("constant receipt pattern")
}
static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?m)^[ \t*-]*(?:(美团闪购|美团外卖|淘宝闪购)\s*[#＃]\s*([0-9]{1,6})|[#＃]\s*([0-9]{1,6})\s*(美团闪购|美团外卖))(?:-[0-9]{4})?[ \t*-]*$",
    )
});
static END: LazyLock<Regex> = LazyLock::new(|| pattern(r"[#＃]\s*([0-9]{1,6})(?:-[0-9]{4})?\s*完"));
static BAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([1-9][0-9]?)\s*号\s*口袋$"));
static ITEM_COUNT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:共\s*)?([1-9][0-9]{0,4})\s*件商品$"));
static CODE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:货号|货架号|条形码|条码|SKU|UPC)\s*[:： ]"));
static ROW: LazyLock<Regex> = LazyLock::new(|| pattern(r"^([1-9][0-9]{0,2})[.．、]\s*(.+)$"));
static COLUMNS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"^(.+?)\s*[xX*×＊]\s*([1-9][0-9]{0,4})(?:\s+[￥¥]?\s*|\s*[￥¥]\s*)[0-9]{1,7}(?:\.[0-9]{1,2})?元?$",
    )
});
static COUNT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^[Xx×*]\s*(?:【([1-9][0-9]{0,4})】|([1-9][0-9]{0,4}))$"));
static TOTAL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^总件数\s*[:：]\s*([0-9]+)$"));
static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)电话|地址|顾客|收件|收货|虚拟号|备用号|微信|手机号|联系|订单编?号|取货码|下单时间|备注|vx\s*[:：]|https?://|@|[\x00-\x1f]|(?:[0-9][- ]?){10,}",
    )
});

fn label(name: &str) -> Option<String> {
    if name.len() > 768 || name.contains('\u{fffd}') {
        return None;
    }
    let mut plain = String::new();
    let mut specs = String::new();
    let mut current = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '(' | '（' | '[' | '【' => {
                if depth > 0 {
                    current.push(c);
                }
                depth += 1;
            }
            ')' | '）' | ']' | '】' if depth > 0 => {
                depth -= 1;
                if depth > 0 {
                    current.push(c);
                } else {
                    let mut part = current.trim();
                    // A size inside a SKU can be followed by a nested contact instruction.
                    if SENSITIVE.is_match(part) {
                        let (prefix, _) = part.split_once(['(', '（']).unwrap_or(("", ""));
                        part = prefix.trim().trim_matches(['【', '】', '[', ']']);
                    }
                    if !part.is_empty() && !SENSITIVE.is_match(part) {
                        specs.push_str(&format!("【{part}】"));
                    }
                    current.clear();
                }
            }
            _ if depth > 0 => current.push(c),
            _ => plain.push(c),
        }
    }
    if depth != 0 {
        return None;
    }
    let mut base = plain.trim_matches([' ', '-', '/']);
    if SENSITIVE.is_match(base) {
        base = ["作业/合同打印", "文件打印", "证件照照片打印", "证件照冲印"]
            .into_iter()
            .find(|p| base.contains(p))?;
    }
    if base.is_empty() && specs.is_empty() {
        return None;
    }
    Some(format!("{specs}{base}"))
}

#[derive(Default)]
struct Items {
    name: String,
    qty: Option<u32>,
    seq: usize,
    rows: Vec<String>,
    total: u32,
}
impl Items {
    fn flush(&mut self) -> Option<()> {
        if self.name.is_empty() {
            return Some(());
        }
        let count = self.qty.take()?;
        self.total = self.total.checked_add(count)?;
        self.rows.push(format!("{} ×{count}", label(&self.name)?));
        self.name.clear();
        Some(())
    }
    fn start(&mut self, index: &str, name: &str) -> Option<()> {
        self.flush()?;
        self.seq += 1;
        if self.rows.len() >= 160 || index.parse::<usize>().ok()? != self.seq {
            return None;
        }
        self.name = name.trim().to_owned();
        Some(())
    }
    fn wrap(&mut self, line: &str) -> Option<()> {
        if self.name.is_empty() || self.name.len() + line.len() > 768 {
            return None;
        }
        self.name.push_str(line);
        Some(())
    }
    fn body(mut self) -> Option<String> {
        self.flush()?;
        if self.rows.is_empty() {
            return None;
        }
        let mut body = String::new();
        for row in self.rows {
            if body.len() + row.len() + 5 > 2048 {
                body.push_str("\n…");
                break;
            }
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&row);
        }
        Some(body)
    }
}

fn trim_rule(line: &str) -> &str {
    line.trim_matches([' ', '-', '*', '─', '—', '=', '＝'])
}

fn meituan(text: &str, serial: &str) -> Option<String> {
    let footer = END.captures(text);
    let lines = match &footer {
        Some(end) if &end[1] == serial => &text[..end.get(0)?.start()],
        Some(_) => return None,
        None => text,
    };
    let mut items = Items::default();
    let mut bag = 0;
    let mut total = None;
    for line in lines.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let stripped = trim_rule(line);
        if let Some(count) = ITEM_COUNT.captures(stripped) {
            if total.replace(count[1].parse::<u32>().ok()?).is_some() {
                return None;
            }
            continue;
        }
        if let Some(b) = BAG.captures(stripped) {
            if b[1].parse::<usize>().ok()? != bag + 1 || (bag != 0 && items.name.is_empty()) {
                return None;
            }
            items.flush()?;
            bag += 1;
            continue;
        }
        if (bag == 0 && total.is_none()) || stripped.is_empty() || CODE.is_match(line) {
            continue;
        }
        if matches!(stripped, "其他" | "其它" | "其他费用" | "其它费用" | "费用")
            || [
                "打包袋",
                "配送费",
                "包装费",
                "合计",
                "小计",
                "实付",
                "商品总额",
                "原价:",
                "原价：",
                "已付款",
                "订单编号",
                "下单时间",
            ]
            .iter()
            .any(|s| line.starts_with(s))
        {
            break;
        }
        if let Some(row) = ROW.captures(line) {
            if let Some(cols) = COLUMNS.captures(&row[2]) {
                if items.name.is_empty() && row[1].eq("1") {
                    items.seq = 0;
                }
                items.start(&row[1], &cols[1])?;
                items.qty = Some(cols[2].parse().ok()?);
                continue;
            }
            // A wrapped model such as "2.0" is not another numbered item.
            if !row[2].starts_with(|c: char| c.is_ascii_digit()) {
                items.start(&row[1], &row[2])?;
                continue;
            }
        }
        if let Some(cols) = COLUMNS.captures(line) {
            if items.qty.is_some() {
                return None;
            }
            items.wrap(&cols[1])?;
            items.qty = Some(cols[2].parse().ok()?);
            continue;
        }
        items.wrap(line)?;
    }
    if items.name.is_empty() {
        return None;
    }
    items.flush()?;
    if total.map_or(footer.is_none(), |n| items.total != n) {
        return None;
    }
    items.body()
}

fn taobao(text: &str) -> Option<String> {
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    lines.find(|l| trim_rule(l) == "商品")?;
    let mut items = Items::default();
    for line in lines {
        if let Some(total) = TOTAL.captures(line) {
            items.flush()?;
            if items.total != total[1].parse::<u32>().ok()? {
                return None;
            }
            return items.body();
        }
        if trim_rule(line).is_empty() {
            continue;
        }
        if let Some(q) = COUNT.captures(line) {
            if items.name.is_empty() || items.qty.is_some() {
                return None;
            }
            items.qty = Some(q.get(1).or_else(|| q.get(2))?.as_str().parse().ok()?);
        } else if let Some(row) = ROW.captures(line) {
            items.start(&row[1], &row[2])?;
        } else if items.qty.is_none() {
            items.wrap(line)?;
        } else {
            return None;
        }
    }
    None
}

fn notification(text: &str) -> Option<Notification> {
    let head = HEADER.captures(text)?;
    let platform = head.get(1).or_else(|| head.get(4))?.as_str();
    let serial = head.get(2).or_else(|| head.get(3))?.as_str();
    let rest = &text[head.get(0)?.end()..];
    let (prefix, body) = if platform == "淘宝闪购" {
        ("桃桃来了", taobao(rest))
    } else {
        ("袋鼠来了", meituan(rest, serial))
    };
    Some(Notification {
        title: format!("（{prefix}#{serial}）"),
        body: body.unwrap_or_else(|| REVIEW.into()),
    })
}

fn collect(bytes: &[u8], out: &mut Vec<Notification>) {
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => std::borrow::Cow::Borrowed(s),
        Err(_) => encoding_rs::GBK.decode_without_bom_handling(bytes).0,
    };
    let text = text.replace(['\r', '\u{3000}'], " ");
    let mut headers = HEADER.find_iter(&text).peekable();
    while let Some(head) = headers.next() {
        if out.len() >= 32 {
            break;
        }
        let end = headers.peek().map_or(text.len(), |h| h.start());
        if let Some(order) = notification(&text[head.start()..end]) {
            out.push(order);
        }
    }
}

// Parse before paper layout wraps columns. The emulator's parser consumes graphic
// and barcode payloads by length, including any cut-like bytes in those payloads.
pub(crate) fn orders(raw: &[u8]) -> Vec<Notification> {
    let mut results = Vec::new();
    let mut text = Vec::new();
    Parser::default().feed(raw, |cmd, _| {
        if results.len() >= 32 {
            return;
        }
        match cmd {
            Command::Cut { .. } => {
                collect(&text, &mut results);
                text.clear();
            }
            _ if text.len() >= MAX_TEXT => {}
            Command::Text(v) => text.extend_from_slice(&v[..v.len().min(MAX_TEXT - text.len())]),
            Command::LineFeed
            | Command::CarriageReturn
            | Command::FeedLines(_)
            | Command::FeedDots(_) => text.push(b'\n'),
            Command::Tab | Command::AbsolutePosition(_) | Command::RelativePosition(_) => {
                text.push(b' ')
            }
            _ => {}
        }
    });
    if !text.is_empty() {
        collect(&text, &mut results);
    }
    results
}
