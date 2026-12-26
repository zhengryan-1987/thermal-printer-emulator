use super::*;

pub(crate) const BAG: &str = "* 给顾客 *\n美团闪购\n#17\n门店\n备注：示例\n虚拟号码：12345678901\n-----1号口袋-----\n1. 风阻跳绳 * 1 32.45\n2.0-轴承款（一个）\n2. 彩笔（蓝色）(细头) * 2 5.00\n-----其它-----\n配送费 5\n*#17完*\n";
pub(crate) const TAO: &str = "顾客联\n淘宝闪购 #1\n订单编号: 12345678901234\n----商品----\n1.文件打印-[A4黑白单面]\nX【8】\n2. 笔记本(大号)\nX2\n--------\n总件数:10\n地址:示例\n";

#[test]
fn duplicate_copies_do_not_hide_a_later_complete_order() {
    let mut sent = Sent::default();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).expect("date");
    let incomplete = || notification("美团闪购 #17").expect("header");
    let complete = || notification(BAG).expect("order");
    sent.remember(day, incomplete());
    assert!(sent.contains(day, &incomplete()));
    assert!(!sent.contains(day, &complete()));
    sent.remember(day, complete());
    assert!(sent.contains(day, &complete()));
    assert!(!sent.contains(day.succ_opt().expect("tomorrow"), &complete()));
    assert!(!sent.contains(day, &notification("淘宝闪购 #17").expect("other")));
}

#[test]
fn recognizes_bags_and_keeps_decimal_continuations() {
    let msg = notification(BAG).expect("Meituan");
    assert_eq!(msg.title(), "袋鼠来了#17（共2样）");
    assert_eq!(
        msg.body(),
        "1、【一个】【1个】风阻跳绳2.0-轴承款\n2、【蓝色】【细头】【2个】彩笔"
    );
    assert!(!msg.body().contains("配送费"));
}

#[test]
fn checks_numbered_total_and_keeps_wrapped_print_options() {
    let text="#8 美团闪购\n3件商品\n1号口袋\n1.作业/合同打印\n（A4黑白单面） x2 ￥1.00\n2.中性笔 x1 ￥2.00\n合计 ￥3.00\n";
    assert_eq!(
        notification(text).expect("total").body(),
        "1、【A4黑白单面】【2个】作业/合同打印\n2、【1个】中性笔"
    );
    assert_eq!(
        notification(&text.replace("3件", "2件"))
            .expect("mismatch")
            .body(),
        REVIEW
    );
    assert_eq!(
        item(1, "照片打印-[2寸4张（vx:12345678901发）]", 2)
            .expect("photo")
            .specs,
        "【2寸4张】"
    );
}

#[test]
fn highlights_specs_and_checks_taobao_totals() {
    let msg = notification(TAO).expect("Taobao");
    assert_eq!(msg.title(), "桃桃来了#1（共2样）");
    assert_eq!(
        msg.body(),
        "1、【A4黑白单面】【8个】文件打印\n2、【大号】【2个】笔记本"
    );
    assert!(!msg.body().contains("地址"));
    for broken in [
        TAO.replace(":10", ":11"),
        BAG.replace("#17完", "#9完"),
        BAG.replace("* 1 32.45", ""),
        BAG.replace("风阻跳绳", "顾客电话"),
    ] {
        assert_eq!(notification(&broken).expect("header").body(), REVIEW);
    }
    assert!(notification("流水号:17\n1. 美团闪购物袋\n实付金额 5").is_none());
}

#[test]
fn reads_both_encodings_and_ignores_embedded_graphics() {
    for text in [TAO, BAG] {
        let mut raw = b"\x1b@\x1dv0\x00\x04\x00\x01\x00\x1dV\x01X".to_vec();
        raw.extend_from_slice(&encoding_rs::GBK.encode(text).0);
        raw.extend_from_slice(b"\x1dV\x01");
        assert_eq!(orders(&raw), orders(text.as_bytes()));
        assert_eq!(orders(&raw).len(), 1);
        assert_eq!(orders(&[raw.clone(), raw].concat()).len(), 2);
    }
    assert_eq!(orders(format!("{BAG}{BAG}").as_bytes()).len(), 2);
}

#[test]
fn limits_utf8_and_rejects_contact_fields() {
    let mut s = String::from("淘宝闪购 #3\n----商品----\n");
    for n in 1..=100 {
        s.push_str(&format!("{n}. 笔记本（大号）蓝色图案\nX1\n"));
    }
    s.push_str("--------\n总件数:100");
    let msg = notification(&s).expect("long");
    assert!(msg.body().len() <= 2048 && msg.body().ends_with('…'));
    assert_eq!(msg.items.len(), 100);
    assert_eq!(msg.title(), "桃桃来了#3（共100样）");
    let msg = notification(&TAO.replace("文件打印", "文件打印 微信 12345678901")).expect("safe");
    assert!(!msg.body().contains("12345678901"));
}

#[test]
fn history_groups_copies_by_day_platform_and_serial_and_backfills_missing_items() {
    let mut history = History::default();
    let mut revision = 0;
    let now = Local::now();
    let partial = notification("美团闪购 #17").expect("header");
    let full = notification(BAG).expect("full");
    assert!(history.record(&partial, now));
    assert_eq!(partial.title(), "袋鼠来了#17");
    assert!(history.changed_since(&mut revision).is_some());
    assert!(!history.record(&partial, now));
    assert!(history.changed_since(&mut revision).is_none());
    assert!(history.record(&full, now));
    assert!(!history.record(&partial, now));
    assert!(!history.record(&full, now));
    let rows = history.changed_since(&mut revision).expect("updated");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, 1);
    assert_eq!(rows[0].order.items.len(), 2);
    assert!(history.record(&notification("淘宝闪购 #17").expect("other"), now));
    assert!(history.record(&full, now + chrono::Duration::days(2)));
    assert_eq!(history.snapshot().len(), 3);
    for n in 100..160 {
        history.record(
            &notification(&format!("美团闪购 #{n}")).expect("order"),
            now,
        );
    }
    let rows = history.snapshot();
    assert_eq!(rows.len(), 50);
    assert_eq!(rows[0].order.serial, "159");
}

#[test]
fn numbers_items_across_bags_and_counts_product_lines() {
    let text="美团闪购 #20\n1号口袋\n1.彩笔（黑色） * 3 6.00\n2号口袋\n1.文件打印（A4单面） * 8 4.00\n#20完";
    let msg = notification(text).expect("two bags");
    assert_eq!(msg.title(), "袋鼠来了#20（共2样）");
    assert_eq!(
        msg.body(),
        "1、【黑色】【3个】彩笔\n2、【A4单面】【8个】文件打印"
    );
}
