use bolpos_core::Shop;
use bolpos_types::*;

fn id(s: &State, name: &str) -> i64 {
    s.menu.iter().find(|m| m.name == name).unwrap().id
}
fn order<'a>(s: &'a State, key: &str) -> &'a Order {
    s.orders.iter().find(|o| o.key == key).unwrap()
}
fn stock(path: &std::path::Path, ing: &str) -> i64 {
    rusqlite::Connection::open(path).unwrap().query_row("SELECT stock FROM ingredients WHERE name = ?", [ing], |r| r.get(0)).unwrap()
}

#[test]
fn a_table_from_order_to_payment_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.db");
    let mut shop = Shop::open(&path).unwrap();
    let out = shop.run("टेबल 4 पर दो मसाला चाय, एक वेज सैंडविच और एक पनीर टिक्का", "T1").unwrap();
    assert_eq!(out.open.as_deref(), Some("T4"));
    assert_eq!(order(&out.state, "T4").totals.total, 38900);
    drop(shop); // as if the app closed

    let mut shop = Shop::open(&path).unwrap();
    assert_eq!(order(&shop.state().unwrap(), "T4").lines.len(), 3);
    assert_eq!(stock(&path, "Paneer"), 3000);
    let err = shop.pay("T4", &[(PayMode::Cash, 38800)], 38800).unwrap_err().to_string();
    assert!(err.contains("₹389"), "{err}");

    let out = shop.pay("T4", &[(PayMode::Upi, 38900)], 38900).unwrap();
    assert_eq!(out.slips.len(), 2, "a kitchen ticket and the bill");
    assert!(order(&out.state, "T4").lines.is_empty());
    assert_eq!(stock(&path, "Paneer"), 2800);
    assert_eq!(stock(&path, "Milk"), 11800);
    assert!(shop.pay("T4", &[(PayMode::Upi, 38900)], 38900).is_err(), "cannot be paid twice");
    assert_eq!(stock(&path, "Paneer"), 2800);
}

#[test]
fn kitchen_hears_only_changes_and_cancellations() {
    let mut shop = Shop::in_memory().unwrap();
    let chai = id(&shop.state().unwrap(), "Masala Chai");
    shop.change("T2", chai, 3).unwrap();
    let out = shop.send_kot("T2").unwrap();
    assert_eq!(out.slips[0].rows[0].0, "3 × Masala Chai");
    assert!(!order(&out.state, "T2").unsent);
    assert!(shop.send_kot("T2").is_err());

    shop.change("T2", chai, 1).unwrap();
    assert_eq!(shop.send_kot("T2").unwrap().slips[0].rows[0].0, "1 × Masala Chai");

    let out = shop.change("T2", chai, -4).unwrap();
    assert!(order(&out.state, "T2").lines.is_empty() && order(&out.state, "T2").unsent, "the kitchen still has to be told");
    assert!(shop.pay("T2", &[(PayMode::Cash, 0)], 0).is_err());
    assert_eq!(shop.send_kot("T2").unwrap().slips[0].rows[0].0, "CANCEL 4 × Masala Chai");
    assert!(!order(&shop.state().unwrap(), "T2").unsent);
}

#[test]
fn takeaways_get_their_own_number() {
    let mut shop = Shop::in_memory().unwrap();
    let a = shop.run("parcel 2 samose", "T1").unwrap();
    let b = shop.new_takeaway().unwrap();
    assert_eq!((a.open.as_deref(), b.open.as_deref()), (Some("P1"), Some("P2")));
    let total = order(&b.state, "P1").totals.total;
    let paid = shop.pay("P1", &[(PayMode::Cash, total)], total).unwrap();
    assert_eq!(paid.open.as_deref(), Some("T1"));
    assert!(paid.state.orders.iter().all(|o| o.key != "P1"));
    assert_eq!(shop.new_takeaway().unwrap().open.as_deref(), Some("P2"), "P2 is still empty, so it is used first");
    shop.change("P2", 1, 1).unwrap();
    assert_eq!(shop.new_takeaway().unwrap().open.as_deref(), Some("P3"), "a used number does not come back the same day");
}

#[test]
fn a_bad_command_changes_nothing() {
    let mut shop = Shop::in_memory().unwrap();
    let before = shop.state().unwrap();
    for bad in ["parcel two pizza", "table 40 one chai", "table 0 chai", "parcel kot"] {
        assert!(shop.run(bad, "T1").is_err(), "{bad}");
    }
    assert_eq!(shop.state().unwrap(), before);
    assert!(shop.change("T99", 1, 1).is_err());
    assert!(shop.change("T1", 9999, 1).is_err());
    assert!(shop.change("T1", 1, -1).is_ok());
    assert_eq!(shop.state().unwrap(), before);
}

#[test]
fn settings_and_upi_qr() {
    let mut shop = Shop::in_memory().unwrap();
    let chai = 1;
    shop.change("T6", chai, 1).unwrap();
    assert_eq!(shop.upi_qr("T6", 3200).unwrap(), None, "no QR before there is a UPI ID");
    let mut s = shop.state().unwrap().settings;
    s.upi = "not an id".into();
    assert!(shop.save_settings(s.clone()).is_err());
    s.upi = " cafe@examplebank ".into();
    s.tables = 2;
    let out = shop.save_settings(s).unwrap();
    assert_eq!(out.state.settings.upi, "cafe@examplebank");
    assert_eq!(out.state.orders.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), ["T1", "T2", "T6"], "an open table never disappears");
    assert!(shop.upi_qr("T6", 3200).unwrap().unwrap().size > 20);
    assert_eq!(shop.upi_qr("T1", 3200).unwrap(), None);
}

#[test]
fn a_spoken_order_names_what_it_added() {
    let mut shop = Shop::in_memory().unwrap();
    let out = shop.hear("केबल चार पर दू मसाला चाय और एक पनीर टिका दे दो", "T1").unwrap();
    assert_eq!(out.note, "T4: 2 × Masala Chai, 1 × Paneer Tikka");
    assert_eq!(order(&out.state, "T4").totals.sub, 28000);
    assert!(shop.hear("दो पिज़्ज़ा", "T1").is_err());
    assert!(order(&shop.state().unwrap(), "T1").lines.is_empty());
}

fn dish(shop: &Shop, name: &str) -> Dish {
    shop.menu_book().unwrap().dishes.into_iter().find(|d| d.name == name).unwrap()
}

#[test]
fn menu_changes_reach_orders_voice_and_stock() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.db");
    let mut shop = Shop::open(&path).unwrap();
    let ghee = shop.add_ingredient("Ghee", "kg").unwrap();
    assert!(shop.add_ingredient("ghee", "kg").is_err());
    let new = Dish { name: " Masala Dosa ".into(), cat: "South Indian".into(), price: 9000, gst: 5, recipe: vec![(ghee.id, 15)], ..Default::default() };
    shop.save_dish(new.clone()).unwrap();
    assert!(shop.save_dish(new).is_err(), "the same name twice");
    let out = shop.hear("टेबल दो पर तीन मसाला डोसा", "T1").unwrap();
    assert_eq!(out.note, "T2: 3 × Masala Dosa");

    // A new price is for new orders. Switched off and removed dishes can still be taken off a bill, and paid.
    let mut d = dish(&shop, "Masala Dosa");
    (d.price, d.off) = (10000, true);
    let out = shop.save_dish(d.clone()).unwrap();
    assert_eq!(order(&out.state, "T2").totals.sub, 27000);
    assert!(shop.change("T2", d.id, 1).unwrap_err().to_string().contains("switched off"));
    let out = shop.remove_dish(d.id).unwrap();
    assert!(out.state.menu.iter().all(|m| m.id != d.id));
    let total = order(&shop.change("T2", d.id, -1).unwrap().state, "T2").totals.total;
    let out = shop.pay("T2", &[(PayMode::Cash, total)], total).unwrap();
    assert!(!out.note.contains("low"), "{}", out.note);
    assert_eq!(out.slips[1].rows[0].0, "2 × Masala Dosa");
    assert_eq!(stock(&path, "Ghee"), -30);

    // The name can be used again, and a dish called Chai takes that name from Masala Chai.
    d.id = 0;
    shop.save_dish(d).unwrap();
    shop.save_dish(Dish { name: "Chai".into(), price: 1500, gst: 5, ..Default::default() }).unwrap();
    assert_eq!(shop.hear("दो चाय बना दो", "T1").unwrap().note, "T1: 2 × Chai");
    let mut coffee = dish(&shop, "Cold Coffee");
    coffee.aliases = "chai".into();
    assert!(shop.save_dish(coffee).unwrap_err().to_string().contains("already means Chai"));
}

#[test]
fn a_whole_menu_can_be_pasted() {
    let mut shop = Shop::in_memory().unwrap();
    let before = shop.menu_book().unwrap();
    assert!(shop.paste_menu("Idli, 40\nVada", true).unwrap_err().to_string().contains("Line 2"));
    assert_eq!(shop.menu_book().unwrap(), before);
    let out = shop.paste_menu("Name\tPrice\tCategory\tGST\nIdli\t₹40\tSouth Indian\t5%\nmasala chai\t20.50\n", true).unwrap();
    assert_eq!(out.note, "1 new dishes, 1 updated, 12 removed");
    let chai = dish(&shop, "masala chai");
    assert_eq!((chai.price, chai.cat.as_str(), chai.recipe.len()), (2050, "Drinks", 3), "the recipe is kept");
    assert_eq!(out.state.menu.len(), 2);
}

#[test]
fn discount_split_reprint_and_refund() {
    let mut shop = Shop::in_memory().unwrap();
    assert!(shop.set_discount("T1", Discount::Percent(1000)).is_err());
    shop.run("table 1 2 chai 1 paneer tikka", "T1").unwrap(); // 280
    assert!(shop.set_discount("T1", Discount::Amount(28001)).is_err());
    let out = shop.set_discount("T1", Discount::Percent(1000)).unwrap();
    let total = order(&out.state, "T1").totals.total;
    assert_eq!(total, 26500); // 252 + 12.60, rounded
    assert!(shop.pay("T1", &[(PayMode::Cash, 10000), (PayMode::Upi, 16000)], total).is_err());
    let out = shop.pay("T1", &[(PayMode::Cash, 10000), (PayMode::Upi, 16500)], total).unwrap();
    assert_eq!(out.slips[1].foot, "Paid by Cash ₹100, UPI ₹165. Thank you!");
    assert_eq!(out.slips[1].sums[1], ("Discount".into(), "-28.00".into()));

    let day = shop.past_bills(0).unwrap();
    let b = &day.bills[0];
    assert_eq!((b.no, b.total, b.refunded, b.paid_by.as_str()), (1, 26500, 0, "Cash ₹100, UPI ₹165"));
    assert!(shop.past_bills(1).unwrap().bills.is_empty());
    assert!(shop.refund(b.id, 26501, PayMode::Cash, "").is_err());
    shop.refund(b.id, 6500, PayMode::Cash, "cold food").unwrap();
    assert!(shop.refund(b.id, 20001, PayMode::Cash, "").is_err());
    let copy = &shop.reprint(b.id).unwrap().slips[0];
    assert_eq!(copy.sums, out.slips[1].sums);
    assert!(copy.head.iter().any(|h| h.ends_with("(copy)")) && copy.foot.ends_with("Refunded ₹65."));

    shop.run("1 chai", "T1").unwrap();
    assert_eq!(order(&shop.state().unwrap(), "T1").discount, Discount::None, "the next bill starts without a discount");
    shop.set_discount("T1", Discount::Percent(10000)).unwrap();
    assert!(shop.pay("T1", &[(PayMode::Cash, 0)], 0).unwrap().slips[1].foot.starts_with("Nothing to pay"));
}

/// A shop saved by version 0.2.0 opens with its bills and menu.
#[test]
fn old_data_is_carried_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../src/schema.sql")).unwrap();
    db.execute_batch(
        r#"INSERT INTO settings VALUES (1, '{"name":"Old","address":"","gstin":"","upi":"","tables":3,"prices_include_gst":false}');
        INSERT INTO menu VALUES (1, 'Tea', 'Drinks', 1000, 5, '');
        INSERT INTO orders VALUES (1, 'T1', 0, '2026-12-01', 7, 1000, 'UPI', 1100, '{"sub":1000,"cgst":25,"sgst":25,"round":50,"total":1100}');
        INSERT INTO lines VALUES (1, 1, 'Tea', 1000, 5, 1, 1);
        PRAGMA user_version = 2;"#,
    )
    .unwrap();
    drop(db);
    let mut shop = Shop::open(&path).unwrap();
    let slip = shop.reprint(1).unwrap().slips.remove(0);
    assert_eq!((slip.sums.last().unwrap().1.as_str(), slip.foot.as_str()), ("₹11", "Paid by UPI. Thank you!"));
    shop.refund(1, 1100, PayMode::Upi, "").unwrap();
}
