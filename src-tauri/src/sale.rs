//! Chinese POS item rows shared by Feishu Base and Bark.
pub fn money(s: &str) -> Option<f64> {
    s.trim_start_matches(['￥', '¥'])
        .trim_end_matches('元')
        .replace(',', "")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

pub struct Item {
    pub number: Option<String>,
    pub name: String,
    pub each: f64,
    pub quantity: f64,
    pub unit: String,
    pub price: f64,
}

fn item(line: &str) -> Option<Item> {
    let line = line
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("／", "/")
        .replace("/ ", "/")
        .replace(" /", "/");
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
    let (number, name) = name
        .split_once(['.', '、'])
        .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or((None, name.as_str()), |(n, s)| {
            (Some(n.to_owned()), s.trim())
        });
    if name.is_empty() || name.starts_with("合计") {
        return None;
    }
    Some(Item {
        number,
        name: name.to_owned(),
        each,
        quantity,
        unit: unit.to_owned(),
        price,
    })
}

// Stop at category bands, adjustments and metadata even without a subtotal.
fn boundary(line: &str) -> bool {
    let label = line.trim_start_matches(['[', '【', '（', '(']);
    [
        "---",
        "===",
        "***",
        "——",
        "小计",
        "备注",
        "让价",
        "优惠",
        "折扣",
        "整单让价",
        "现金",
        "支付宝",
        "微信",
        "参与折扣统计",
        "订单号",
        "流水号",
        "联系方式",
        "电话",
        "地址",
        "顾客",
        "客户",
        "会员",
        "收银员",
        "打印:",
        "打印：",
        "欢迎下次",
    ]
    .iter()
    .any(|prefix| label.starts_with(prefix))
}

pub fn items(body: &str) -> Vec<Item> {
    let mut rows: Vec<Item> = Vec::new();
    let mut active = false;
    let mut continuation = false;
    let mut partial = None;
    for line in body.lines().map(str::trim) {
        let compact: String = line.split_whitespace().collect();
        if compact.contains("单价") && (compact.contains("数量") || compact.starts_with("商品"))
        {
            partial = None;
            active = true;
            continuation = false;
        } else if [
            "合计",
            "应付",
            "实付",
            "付款合计",
            "商品原价",
            "操作员",
            "打印时间",
        ]
        .iter()
        .any(|s| compact.starts_with(s))
        {
            active = false;
        } else if active && !compact.is_empty() {
            if boundary(&compact) {
                continuation = false;
                partial = None;
                continue;
            }
            // Some senders insert a hard line break between the unit price and quantity.
            let previous: Option<&str> = partial.take();
            let row = item(line).or_else(|| {
                let start = previous?;
                (line.split_whitespace().count() <= 3).then(|| item(&format!("{start} {line}")))?
            });
            if let Some(row) = row {
                rows.push(row);
                continuation = true;
            } else {
                let numbered = line.split_once(['.', '、']).is_some_and(|(index, _)| {
                    !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit())
                });
                if numbered {
                    continuation = false;
                    if line.split_whitespace().last().and_then(money).is_some() {
                        partial = Some(line);
                    }
                } else if continuation {
                    // A fixed-width name column can wrap repeatedly, even mid-SKU.
                    // Keep internal spaces but do not insert spaces at a soft wrap.
                    if let Some(row) = rows.last_mut() {
                        let suffix = line.trim_start_matches(|c: char| c.is_ascii_digit());
                        if suffix.len() < line.len()
                            && suffix.starts_with('页')
                            && row.name.ends_with(|c: char| c.is_ascii_digit())
                        {
                            row.name.push(' ');
                        }
                        row.name.push_str(line);
                    }
                }
            }
        }
    }
    rows
}
