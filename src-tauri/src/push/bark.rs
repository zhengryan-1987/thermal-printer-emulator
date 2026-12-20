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
            "[让价]",
            "【让价】",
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
        .map_or_else(String::new, |d| format!("，让价:{d}元"));
    match (order.method, order.paid) {
        (Some(name), Some(sum)) => format!("{prefix}（{name}:{sum}元{discount}）"),
        _ if !prefix.is_empty() => prefix,
        _ => "Thermal Printer Emulator".to_owned(),
    }
}

const RULE: &str = "-----------------------------------";

fn totals(text: &str, items: &[crate::sale::Item]) -> String {
    // Use the printed merchandise total even when the payment differs or a row was missed.
    let printed = text.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix("合计")?;
        let mut fields = rest.trim_start_matches([':', '：']).split_whitespace();
        let quantity = crate::sale::money(fields.next()?.split('/').next()?)?;
        let total = crate::sale::money(fields.next()?)?;
        Some((quantity, total))
    });
    let (quantity, total) = printed.unwrap_or_else(|| {
        let count: f64 = items.iter().map(|i| i.quantity).sum();
        let cents: f64 = items.iter().map(|i| (i.price * 100.0).round()).sum();
        ((count * 1_000_000.0).round() / 1_000_000.0, cents / 100.0)
    });
    format!("合计{quantity:>32}{total:>9.2}")
}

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
    let footer = totals(text, &items);
    let mut body = format!("商品 单价 数量 价格（￥）\n{RULE}\n");
    for (index, item) in items.into_iter().enumerate() {
        let number = item.number.unwrap_or_else(|| (index + 1).to_string());
        let unit = if item.unit.is_empty() {
            String::new()
        } else {
            format!("/{}", item.unit)
        };
        let row = format!(
            "{number}.{} {:.2} {}{unit} {:.2}\n",
            item.name, item.each, item.quantity, item.price
        );
        if body.len() + row.len() + footer.len() + "…\n".len() > 2048 {
            body.push_str("…\n");
            break;
        }
        body.push_str(&row);
    }
    body.push_str(&footer);
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_serial_and_paid_amount_instead_of_order_id_or_change() {
        let text = "流水号:4\n订单号:12345678\n实付金额   70.00\n现金  70.00\n付款合计 70.00\n现金实收 100.00";
        assert_eq!(title(text), "4号（现金:70元）");
        assert_eq!(title("流水号：5\n微信支付  70.50"), "5号（微信:70.5元）");
        assert_eq!(
            title("流水号:6\n付款方式：支付宝\n实付金额 ￥9.05"),
            "6号（支付宝:9.05元）"
        );
        assert_eq!(title("流水号:7\n现金 3.00\n微信 4.00"), "7号");
    }

    #[test]
    fn joins_all_name_lines_without_category_or_discount_text() {
        let text = "流水号:109
商品 单价 数量 价格(￥)
------办公文体(1.00)------
1.得力档案袋27044( 1.00 1/个 1.00
货品上无任何标志的
)
------打印(1.00)------
2.打印1元 1.00 1/个 1.00
------文具(12.00)------
3.国誉Campus无线装 12.00 1/本 12.00
订本 牛皮纸系列 A5
80页WCN-CNB3815[ca
mpus无线装订本
牛皮纸系列 a5
80页]
[让价] -3.54
-----------------------
合计 3 10.46
实付金额 10.46
现金 10.46";
        let body = layout(text);
        let rows: Vec<_> = body.lines().collect();
        assert_eq!(rows.len(), 6);
        assert_eq!(
            rows[2],
            "1.得力档案袋27044(货品上无任何标志的) 1.00 1/个 1.00"
        );
        assert_eq!(rows[3], "2.打印1元 1.00 1/个 1.00");
        assert_eq!(rows[4],"3.国誉Campus无线装订本 牛皮纸系列 A5 80页WCN-CNB3815[campus无线装订本牛皮纸系列 a5 80页] 12.00 1/本 12.00");
        assert!(rows[5].ends_with("10.46"));
        assert_eq!(title(text), "109号（现金:10.46元，让价:3.54元）");
    }

    #[test]
    fn exact_wechat_receipt() {
        let input="流水号:3\n商品 单价 数量 价格(￥)\n1.3-6凤凰双汇英语 1.50 2/个 3.00\n合计 2 3.00\n让价 -1.00\n微信支付 3.00";
        assert_eq!(title(input), "3号（微信:3元，让价:1元）");
        assert_eq!(layout(input),"商品 单价 数量 价格（￥）\n-----------------------------------\n1.3-6凤凰双汇英语 1.50 2/个 3.00\n合计                               2     3.00");
    }

    #[test]
    fn keeps_pos_number_and_printed_totals() {
        let input = "商品 单价 数量 价格\n4.文具 2 1/ 套 2\n合计 12 35.00\n实付金额 34.00";
        let body = layout(input);
        assert!(body.contains("4.文具 2.00 1/套 2.00"));
        assert!(body.ends_with("合计                              12    35.00"));
    }

    #[test]
    fn combines_hard_wrapped_item_columns() {
        let input = "商品                  单价\n  数量  价格(￥)\n1.7-9凤凰双汇英语     1.50\n  2/个      3.00\n本\n合计";
        assert_eq!(
            layout(input),
            format!("商品 单价 数量 价格（￥）\n{RULE}\n1.7-9凤凰双汇英语本 1.50 2/个 3.00\n合计                               2     3.00")
        );
    }

    #[test]
    fn summarizes_only_goods_and_discount() {
        let receipt="晨光文具永怡店\n流水号:83\n订单号:1012612\n商品 单价 数量 价格(￥)\n------办公文体(3.00)------\n1.7-9凤凰双汇英语 1.50 2/个 3.00\n本\n---书本(15.00)---\n2.新版教育书 15.00 1/ 个 15.00\n合计 3 18.00\n让价（￥） -3.00\n实付金额 18.00\n支付宝 18.00\n操作员:永怡文具店\n电话:12345";
        assert_eq!(title(receipt), "83号（支付宝:18元，让价:3元）");
        assert_eq!(layout(receipt),format!("商品 单价 数量 价格（￥）\n{RULE}\n1.7-9凤凰双汇英语本 1.50 2/个 3.00\n2.新版教育书 15.00 1/个 15.00\n合计                               3    18.00"));
        assert_eq!(
            title("流水号:1\n现金 3.00\n整单让价:0.00"),
            "1号（现金:3元）"
        );
        assert_eq!(
            title("流水号:2\n微信 3.00\n让价:0.50"),
            "2号（微信:3元，让价:0.5元）"
        );
        assert!(!layout("流水号:1\n订单号:12345").contains("12345"));
    }
}
