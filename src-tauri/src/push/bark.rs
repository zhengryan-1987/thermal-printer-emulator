//! Presentation for Bark's proportional text. Keep other channels and raw receipts intact.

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
}

pub(crate) fn order(text: &str) -> Order {
    let mut number = None;
    let mut serial = None;
    let mut method = None;
    let mut paid = None;
    let mut tender = None;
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
        number,
        method: if mixed { None } else { method },
        paid: paid.or(if mixed { None } else { tender }),
    }
}

pub(super) fn title(text: &str) -> String {
    let order = order(text);
    let prefix = order.serial.map_or_else(String::new, |n| format!("{n}号"));
    match (order.method, order.paid) {
        (Some(name), Some(sum)) => format!("{prefix}（{name}：{sum}元）"),
        _ if !prefix.is_empty() => prefix,
        _ => "Thermal Printer Emulator".to_owned(),
    }
}

// Hundredths of an em, approximated from the iOS receipt view.
fn width(s: &str) -> usize {
    s.chars()
        .map(|c| match c {
            ' ' | '.' | ',' | ':' => 28,
            '/' => 33,
            '-' => 47,
            '0'..='9' => 58,
            '\u{2009}' => 20,
            _ if c.is_ascii() => 55,
            _ => 100,
        })
        .sum()
}

fn right(row: &mut String, field: &str, edge: usize) {
    let gap = edge.saturating_sub(width(row) + width(field));
    if gap < 28 {
        row.push(' ');
    } else {
        row.push_str(&"　".repeat(gap / 100));
        row.push_str(&"\u{2009}".repeat((gap % 100 + 10) / 20));
    }
    row.push_str(field);
}

fn columns(name: &str, unit: &str, count: &str, total: &str, edge: usize) -> String {
    let mut row = name.to_owned();
    right(&mut row, unit, edge * 55 / 100);
    right(&mut row, count, edge * 75 / 100);
    right(&mut row, total, edge);
    row
}

pub(super) fn layout(text: &str) -> String {
    let edge = text
        .lines()
        .map(str::trim)
        .filter(|s| s.len() >= 24 && s.bytes().all(|b| b == b'-'))
        .map(width)
        .max()
        .unwrap_or(2200)
        .min(2240);
    let mut items = false;
    text.lines()
        .map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.starts_with(&["商品", "单价", "数量"]) && line.contains("价格") {
                items = true;
                return columns("商品", "单价", "数量", &fields[3..].join(""), edge);
            }
            let [labels @ .., total] = fields.as_slice() else {
                return line.to_owned();
            };
            if labels.is_empty() || amount(total).is_none() {
                return line.to_owned();
            }
            if let (true, [name @ .., unit, count]) = (items, labels) {
                if !name.is_empty() && amount(unit).is_some() {
                    return columns(&name.join(" "), unit, count, total, edge);
                }
            }
            let mut row = if let ["合计", count] = labels {
                items = false;
                let mut row = "合计".to_owned();
                right(&mut row, count, edge * 75 / 100);
                row
            } else if total.contains('.')
                || matches!(
                    labels[0],
                    "现金" | "微信" | "支付宝" | "合计" | "实付金额" | "付款合计"
                )
            {
                labels.join(" ")
            } else {
                return line.to_owned();
            };
            right(&mut row, total, edge);
            row
        })
        .collect::<Vec<_>>()
        .join("\n")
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
    fn aligns_prices_and_totals_without_changing_the_order_number() {
        let result = layout("订单号:12345678\n商品 单价 数量 价格 (￥)\n1.商品4 10.00 7/个 70.00\n合计 7 70.00\n实付金额 70.00\n现金 70.00");
        assert_eq!(result.lines().next(), Some("订单号:12345678"));
        for line in result.lines().skip(1) {
            assert!(width(line).abs_diff(2200) <= 30, "{line}");
        }
    }
}
