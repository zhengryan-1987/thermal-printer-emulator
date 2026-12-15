//! Compact sales summaries for Bark. Keep other channels and raw receipts intact.

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn amount(s: &str) -> Option<&str> {
    let s = s.trim_start_matches(['￥', '¥']).trim_end_matches('元');
    let unsigned = s.strip_prefix('-').unwrap_or(s);
    if let Some((whole, fraction)) = unsigned.split_once('.') {
        if !digits(whole) || !digits(fraction) || fraction.len() > 2 {
            return None;
        }
        Some(s.trim_end_matches('0').trim_end_matches('.'))
    } else {
        digits(unsigned).then_some(s)
    }
}

fn value(s: &str) -> &str {
    s.trim_start_matches([':', '：', '¥', '￥'])
}

pub(crate) struct Order {
    pub serial: Option<String>,
    pub number: Option<String>,
    pub method: Option<&'static str>,
    pub paid: Option<String>,
    discount: Option<String>,
}

pub(crate) fn order(text: &str) -> Order {
    let mut number = None;
    let mut serial = None;
    let mut method = None;
    let mut paid = None;
    let mut tender = None;
    let mut discount = None;
    let mut mixed = false;
    for line in text.lines() {
        let compact: String = line.split_whitespace().collect();
        if let Some(id) = compact
            .strip_prefix("订单号")
            .map(value)
            .filter(|v| !v.is_empty())
        {
            number = Some(id.to_owned());
            continue;
        }
        if let Some(number) = compact
            .strip_prefix("流水号")
            .map(value)
            .filter(|s| digits(s))
        {
            serial = Some(number.to_owned());
            continue;
        }
        if let Some(rest) = [
            "整单让价",
            "订单让价",
            "销售让价",
            "本单让价",
            "让价金额",
            "让价合计",
            "让价",
            "优惠合计",
            "优惠金额",
            "整单优惠",
            "总优惠",
            "优惠",
        ]
        .iter()
        .find_map(|label| compact.strip_prefix(label))
        {
            if let Some(sum) = amount(value(
                rest.strip_prefix("(￥)")
                    .or_else(|| rest.strip_prefix("（￥）"))
                    .unwrap_or(rest),
            )) {
                let sum = sum.trim_start_matches('-');
                if sum != "0" {
                    discount = Some(sum.to_owned());
                }
            }
            continue;
        }
        if let Some(total) = compact
            .strip_prefix("实付金额")
            .or_else(|| compact.strip_prefix("付款合计"))
        {
            if paid.is_none() {
                let total = total
                    .strip_prefix("(￥)")
                    .or_else(|| total.strip_prefix("（￥）"))
                    .unwrap_or(total);
                paid = amount(value(total)).map(str::to_owned);
            }
            continue;
        }
        let line = compact
            .strip_prefix("支付方式")
            .or_else(|| compact.strip_prefix("付款方式"))
            .map(value)
            .unwrap_or(&compact);
        for (label, name) in [
            ("微信支付", "微信"),
            ("支付宝支付", "支付宝"),
            ("微信", "微信"),
            ("支付宝", "支付宝"),
            ("现金", "现金"),
        ] {
            let Some(rest) = line.strip_prefix(label) else {
                continue;
            };
            let rest = value(rest);
            if !rest.is_empty() && amount(rest).is_none() {
                continue;
            }
            mixed |= method.is_some_and(|old| old != name);
            method = Some(name);
            if !rest.is_empty() {
                tender = amount(rest).map(str::to_owned);
            }
            break;
        }
    }
    Order {
        serial,
        discount,
        number,
        method: if mixed { None } else { method },
        paid: paid.or(if mixed { None } else { tender }),
    }
}

pub(super) fn title(text: &str) -> String {
    let order = order(text);
    let prefix = order.serial.map_or_else(String::new, |n| format!("{n}号"));
    let discount = order
        .discount
        .map_or_else(String::new, |d| format!("，让价{d}元"));
    match (order.method, order.paid) {
        (Some(name), Some(sum)) => format!("{prefix}（{name}：{sum}元{discount}）"),
        _ if !prefix.is_empty() => prefix,
        _ => "Thermal Printer Emulator".to_owned(),
    }
}

const RULE: &str = "------------------------";

pub(super) fn layout(text: &str) -> String {
    let items = crate::sale::items(text);
    if items.is_empty() {
        // Do not forward an unparsed receipt, addresses or payment references.
        if text.contains("流水号") || text.contains("实付金额") || text.contains("单价") {
            return "未识别到商品明细".to_owned();
        }
        return text
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(100)
            .collect();
    }
    let mut body = format!("{RULE}\n商品 单价 数量 价格（￥）\n");
    for item in items {
        let row = format!(
            "{} {} {} {:.2}\n",
            item.name, item.each, item.quantity, item.price
        );
        if body.len() + row.len() + RULE.len() + 4 > 2048 {
            body.push_str("…\n");
            break;
        }
        body.push_str(&row);
    }
    body.push_str(RULE);
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_serial_and_paid_amount_instead_of_order_id_or_change() {
        let text = "流水号:4\n订单号:12345678\n实付金额   70.00\n现金  70.00\n付款合计 70.00\n现金实收 100.00";
        assert_eq!(title(text), "4号（现金：70元）");
        assert_eq!(title("流水号：5\n微信支付  70.50"), "5号（微信：70.5元）");
        assert_eq!(
            title("流水号:6\n付款方式：支付宝\n实付金额 ￥9.05"),
            "6号（支付宝：9.05元）"
        );
        assert_eq!(title("流水号:7\n现金 3.00\n微信 4.00"), "7号");
    }

    #[test]
    fn combines_hard_wrapped_item_columns() {
        let input = "商品                  单价\n  数量  价格(￥)\n1.7-9凤凰双汇英语     1.50\n  2/个      3.00\n本\n合计";
        assert_eq!(
            layout(input),
            format!("{RULE}\n商品 单价 数量 价格（￥）\n7-9凤凰双汇英语本 1.5 2 3.00\n{RULE}")
        );
    }

    #[test]
    fn summarizes_only_goods_and_discount() {
        let receipt="晨光文具永怡店\n流水号:83\n订单号:1012612\n商品 单价 数量 价格(￥)\n------办公文体(3.00)------\n1.7-9凤凰双汇英语 1.50 2/个 3.00\n本\n---书本(15.00)---\n2.新版教育书 15.00 1/ 个 15.00\n合计 3 18.00\n让价（￥） -3.00\n实付金额 18.00\n支付宝 18.00\n操作员:永怡文具店\n电话:12345";
        assert_eq!(title(receipt), "83号（支付宝：18元，让价3元）");
        assert_eq!(layout(receipt),format!("{RULE}\n商品 单价 数量 价格（￥）\n7-9凤凰双汇英语本 1.5 2 3.00\n新版教育书 15 1 15.00\n{RULE}"));
        assert_eq!(
            title("流水号:1\n现金 3.00\n整单让价:0.00"),
            "1号（现金：3元）"
        );
        assert_eq!(
            title("流水号:2\n微信 3.00\n让价:0.50"),
            "2号（微信：3元，让价0.5元）"
        );
        assert!(!layout("流水号:1\n订单号:12345").contains("12345"));
    }
}
