use chrono::{DateTime, Local};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const ORDERS: &[(&str, u8)] = &[
    ("订单号", 1),
    ("流水号", 1),
    ("接收时间", 5),
    ("支付方式", 1),
    ("实付金额", 2),
    ("小票原文", 1),
    ("识别明细数", 2),
];
pub const ITEMS: &[(&str, u8)] = &[
    ("明细编号", 1),
    ("订单号", 1),
    ("商品名称", 1),
    ("单价", 2),
    ("数量", 2),
    ("单位", 1),
    ("金额", 2),
];

pub struct Rows {
    pub key: String,
    pub order: Value,
    pub items: Vec<Value>,
}

fn money(s: &str) -> Option<f64> {
    s.trim_start_matches(['￥', '¥'])
        .trim_end_matches('元')
        .replace(',', "")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn item(line: &str) -> Option<Value> {
    let line = line.replace("/ ", "/").replace(" /", "/");
    let mut parts = line.split_whitespace().collect::<Vec<_>>();
    let price = money(parts.pop()?)?;
    let count = parts.pop()?;
    let split = count
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
        .unwrap_or(count.len());
    let quantity = money(&count[..split])?;
    let unit = count[split..].trim_start_matches('/');
    let each = money(parts.pop()?)?;
    let name = parts.join(" ");
    let name = name
        .split_once(['.', '、'])
        .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(name.as_str(), |(_, s)| s.trim());
    if name.is_empty() || name.starts_with("合计") {
        return None;
    }
    Some(json!({"商品名称":name,"单价":each,"数量":quantity,"单位":unit,"金额":price}))
}

pub fn parse(time: u64, body: &str) -> Rows {
    let order = crate::push::bark::order(body);
    let key = order.number.unwrap_or_else(|| {
        let day = DateTime::from_timestamp_millis(time as i64)
            .unwrap_or_default()
            .with_timezone(&Local)
            .format("%Y%m%d");
        format!(
            "TPE-{day}-{}",
            Sha256::digest(body.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        )
    });
    let mut items = Vec::new();
    let mut active = false;
    for line in body.lines().map(str::trim) {
        let compact: String = line.split_whitespace().collect();
        if compact.contains("单价") && compact.contains("数量") {
            active = true;
        } else if compact.starts_with("合计")
            || compact.starts_with("应付")
            || compact.starts_with("实付")
        {
            active = false;
        } else if active {
            if let Some(mut fields) = item(line) {
                fields["订单号"] = json!(key);
                fields["明细编号"] = json!(format!("{}-{}", key, items.len() + 1));
                items.push(fields);
            }
        }
    }
    let mut fields = json!({"订单号":key,"接收时间":time,"小票原文":body,"识别明细数":items.len()});
    if let Some(serial) = order.serial {
        fields["流水号"] = json!(serial);
    }
    if let Some(method) = order.method {
        fields["支付方式"] = json!(method);
    }
    if let Some(total) = order.paid.as_deref().and_then(money) {
        fields["实付金额"] = json!(total);
    }
    Rows {
        key,
        order: fields,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sales_lines_and_links_repeated_products() {
        let receipt="流水号:4\n订单号:00123456789012345678\n商品 单价 数量 价格(￥)\n-----玩具(70.00)----\n1.玩具 摩托 4 10.00 7/ 个 70.00\n2.玩具 摩托 4 10.00 2/个 20.00\n合计 9 90.00\n实付金额 90.00\n现金 90.00";
        let rows = parse(123, receipt);
        assert_eq!(rows.key, "00123456789012345678");
        assert_eq!(rows.order["实付金额"], 90.0);
        assert_eq!(rows.order["支付方式"], "现金");
        assert_eq!(rows.items.len(), 2);
        assert_eq!(rows.items[0]["商品名称"], "玩具 摩托 4");
        assert_eq!(rows.items[0]["数量"], 7.0);
        assert_eq!(rows.items[0]["单位"], "个");
        assert_eq!(rows.items[1]["订单号"], rows.key);
        assert_ne!(rows.items[0]["明细编号"], rows.items[1]["明细编号"]);
    }

    #[test]
    fn unknown_formats_keep_text_and_a_stable_key() {
        let a = parse(123, "小票");
        assert_eq!(a.key, parse(124, "小票").key);
        assert!(a.items.is_empty());
        assert_eq!(a.order["小票原文"], "小票");
    }
}
