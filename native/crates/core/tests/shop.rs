use bolpos_core::{may, Page, Shop};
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
    let err = shop.pay("T4", &[(PayMode::Cash, 38800)], 38800, None).unwrap_err().to_string();
    assert!(err.contains("₹389"), "{err}");

    let out = shop.pay("T4", &[(PayMode::Upi, 38900)], 38900, None).unwrap();
    assert_eq!(out.slips.len(), 2, "a kitchen ticket and the bill");
    assert!(order(&out.state, "T4").lines.is_empty());
    assert_eq!(stock(&path, "Paneer"), 2800);
    assert_eq!(stock(&path, "Milk"), 11800);
    assert!(shop.pay("T4", &[(PayMode::Upi, 38900)], 38900, None).is_err(), "cannot be paid twice");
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
    assert!(shop.pay("T2", &[(PayMode::Cash, 0)], 0, None).is_err());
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
    let paid = shop.pay("P1", &[(PayMode::Cash, total)], total, None).unwrap();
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
    assert_eq!(State { now: before.now, ..shop.state().unwrap() }, before);
    assert!(shop.change("T99", 1, 1).is_err());
    assert!(shop.change("T1", 9999, 1).is_err());
    assert!(shop.change("T1", 1, -1).is_ok());
    assert_eq!(State { now: before.now, ..shop.state().unwrap() }, before);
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
    let out = shop.pay("T2", &[(PayMode::Cash, total)], total, None).unwrap();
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
    assert!(shop.pay("T1", &[(PayMode::Cash, 10000), (PayMode::Upi, 16000)], total, None).is_err());
    let out = shop.pay("T1", &[(PayMode::Cash, 10000), (PayMode::Upi, 16500)], total, None).unwrap();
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
    assert!(shop.pay("T1", &[(PayMode::Cash, 0)], 0, None).unwrap().slips[1].foot.starts_with("Nothing to pay"));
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

#[test]
fn khata_and_shift_cash() {
    let mut shop = Shop::in_memory().unwrap();
    assert!(shop.close_shift(0, "").is_err());
    shop.open_shift(50000).unwrap();
    assert!(shop.open_shift(0).is_err());
    let ravi = Who { name: "Ravi".into(), phone: "+91 98765 43210".into() };

    shop.run("table 1 1 paneer tikka", "T1").unwrap(); // 231
    assert!(shop.pay("T1", &[(PayMode::Khata, 23100)], 23100, None).is_err());
    assert!(shop.pay("T1", &[(PayMode::Khata, 23100)], 23100, Some(&Who { name: "Ravi".into(), phone: "123".into() })).is_err());
    assert!(shop.khata().unwrap().is_empty(), "a refused payment leaves no customer behind");
    let out = shop.pay("T1", &[(PayMode::Khata, 23100)], 23100, Some(&ravi)).unwrap();
    assert_eq!(out.slips[1].foot, "On the khata of Ravi. Thank you!");
    shop.run("table 1 1 paneer tikka", "T1").unwrap();
    shop.pay("T1", &[(PayMode::Cash, 10000), (PayMode::Khata, 13100)], 23100, Some(&Who { name: "ravi".into(), ..Default::default() })).unwrap();
    let c = shop.khata().unwrap().remove(0);
    assert_eq!((c.phone.as_str(), c.owes, c.entries.len()), ("9876543210", 36200, 2));

    assert!(shop.khata_receive(c.id, 36201, PayMode::Cash).is_err());
    shop.khata_receive(c.id, 6200, PayMode::Cash).unwrap();
    shop.khata_receive(c.id, 10000, PayMode::Upi).unwrap();
    let first = shop.past_bills(0).unwrap().bills.remove(1);
    assert_eq!(first.khata.as_deref(), Some("Ravi"));
    shop.refund(first.id, 5000, PayMode::Khata, "").unwrap();
    assert_eq!(shop.khata().unwrap()[0].owes, 15000);

    shop.run("table 1 1 paneer tikka", "T1").unwrap();
    shop.pay("T1", &[(PayMode::Cash, 23100)], 23100, None).unwrap();
    let id = shop.past_bills(0).unwrap().bills[0].id;
    assert!(shop.refund(id, 100, PayMode::Khata, "").is_err());
    shop.refund(id, 3100, PayMode::Cash, "").unwrap();
    shop.add_expense("Milk", 4000, PayMode::Cash).unwrap();
    shop.add_expense("LPG", 90000, PayMode::Upi).unwrap();
    // 500 + 100 + 231 bills, + 62 khata, - 31 refund, - 40 milk
    assert_eq!(shop.shifts().unwrap().open.unwrap().expected, 82200);
    assert_eq!(shop.close_shift(82000, "tip").unwrap().note, "Shift closed. ₹2 short");
    let book = shop.shifts().unwrap();
    assert!(book.open.is_none() && book.past[0].expected == 82200);
}

#[test]
fn stock_is_counted() {
    let mut shop = Shop::in_memory().unwrap();
    let find = |shop: &Shop, n: &str| shop.stock().unwrap().into_iter().find(|i| i.name == n);
    let onion = find(&shop, "Onion").unwrap();
    shop.move_stock(onion.id, StockMove::Received, 2500).unwrap();
    shop.move_stock(onion.id, StockMove::Wasted, 500).unwrap();
    assert_eq!(find(&shop, "Onion").unwrap().stock, 10000);
    assert_eq!(shop.move_stock(onion.id, StockMove::Counted, 9250).unwrap().note, "Onion: now 9.25 kg");
    assert!(shop.move_stock(onion.id, StockMove::Received, 0).is_err());
    assert!(shop.remove_ingredient(onion.id).unwrap_err().to_string().contains("uses this"));
    shop.save_ingredient(Ingredient { id: 0, name: "Ghee".into(), unit: "kg".into(), stock: 2000, low: 500, ..Default::default() }).unwrap();
    let ghee = find(&shop, "Ghee").unwrap();
    assert_eq!((ghee.stock, ghee.low), (2000, 500));
    shop.remove_ingredient(ghee.id).unwrap();
    assert!(find(&shop, "Ghee").is_none());
}

#[test]
fn web_backup_is_brought_in() {
    let mut shop = Shop::in_memory().unwrap();
    let file = r#"{"settings":{"name":"Sharma Dhaba","address":"","gstin":"","upi":"","tables":8,"incl":true},
      "ingredients":[{"id":"a","name":"Milk","unit":"l","stock":7.5,"low":2},{"id":"b","name":"Bread","unit":"pcs","stock":40,"low":10},{"id":"c","name":"Saffron","unit":"g","stock":25,"low":5}],
      "menu":[{"id":"m1","name":"masala chai","cat":"Beverages","price":32.5,"gst":5,"aliases":"kadak","recipe":[{"ing":"a","qty":0.1},{"ing":"zz","qty":1}]},
              {"id":"m2","name":"Kesar Milk","cat":"Beverages","price":80,"gst":5,"aliases":"chai","off":true,"recipe":[{"ing":"c","qty":0.5},{"ing":"a","qty":0.2}]}],
      "customers":[{"id":"x","name":"Asha","phone":"9000000001","balance":120.5,"entries":[]}],"orders":[]}"#;
    assert!(shop.import_web("hello").is_err() && shop.import_web("{}").is_err());
    let out = shop.import_web(file).unwrap();
    assert_eq!(out.note, "Brought in 2 dishes, 3 ingredients and 1 khata customers");
    assert_eq!((out.state.settings.name.as_str(), out.state.settings.address.as_str(), out.state.settings.tables), ("Sharma Dhaba", "Shop 4, Main Road", 8));
    let chai = dish(&shop, "masala chai");
    let stock = shop.stock().unwrap();
    assert_eq!(stock.iter().map(|i| (i.name.as_str(), i.unit.as_str(), i.stock)).collect::<Vec<_>>(), [("Bread", "pc", 40000), ("Milk", "L", 7500), ("Saffron", "kg", 25)]);
    assert_eq!((chai.price, chai.recipe), (3250, vec![(stock[1].id, 100)]));
    assert!(chai.aliases.contains("चाय") && chai.aliases.contains("kadak"));
    let kesar = dish(&shop, "Kesar Milk");
    assert!(kesar.off && kesar.aliases.is_empty(), "chai already means masala chai");
    shop.import_web(file).unwrap();
    assert_eq!(shop.khata().unwrap()[0].owes, 12050, "a second import does not double the balance");
}

#[test]
fn dishes_stop_when_stock_runs_out() {
    let mut shop = Shop::in_memory().unwrap();
    let tikka = id(&shop.state().unwrap(), "Paneer Tikka"); // 200 g each, 3 kg in stock
    let out = |s: &State| s.menu.iter().find(|m| m.id == tikka).unwrap().out;
    shop.change("T1", tikka, 14).unwrap();
    assert!(!out(&shop.state().unwrap()));
    assert!(shop.change("T2", tikka, 2).unwrap_err().to_string().contains("Only 1 more"));
    assert!(out(&shop.change("T2", tikka, 1).unwrap().state), "open bills count too");
    assert!(shop.hear("टेबल तीन पर एक पनीर टिक्का", "T1").unwrap_err().to_string().contains("no Paneer left"));
    assert!(!out(&shop.change("T1", tikka, -1).unwrap().state));
    shop.change("T1", tikka, 1).unwrap();
    let mut s = shop.state().unwrap().settings;
    s.sell_without_stock = true;
    shop.save_settings(s).unwrap();
    assert!(!out(&shop.change("T1", tikka, 1).unwrap().state));
}

#[test]
fn kitchen_and_day_report() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.db");
    let mut shop = Shop::open(&path).unwrap();
    assert_eq!(shop.kitchen().unwrap(), Kitchen::default());
    shop.run("table 1 2 chai kot", "T1").unwrap();
    shop.run("table 2 1 paneer tikka kot", "T1").unwrap();
    let k = shop.kitchen().unwrap();
    assert_eq!(k.waiting.iter().map(|t| (t.no, t.label.as_str(), t.lines.clone())).collect::<Vec<_>>(), [(1, "T1", vec![("Masala Chai".into(), 2)]), (2, "T2", vec![("Paneer Tikka".into(), 1)])]);
    shop.kot_ready(1, true).unwrap();
    let k = shop.kitchen().unwrap();
    assert_eq!((k.waiting[0].no, k.done[0].no, k.waiting.len()), (2, 1, 1));
    shop.kot_ready(1, false).unwrap();
    assert_eq!(shop.kitchen().unwrap().waiting.len(), 2);

    shop.set_discount("T1", Discount::Amount(1000)).unwrap();
    shop.pay("T1", &[(PayMode::Cash, 5300)], 5300, None).unwrap(); // 50 + 2.50
    shop.pay("T2", &[(PayMode::Upi, 23100)], 23100, None).unwrap();
    let id = shop.past_bills(0).unwrap().bills[1].id;
    shop.refund(id, 300, PayMode::Cash, "").unwrap();
    shop.add_expense("Milk", 2000, PayMode::Cash).unwrap();
    assert!(shop.add_expense(" ", 2000, PayMode::Cash).is_err() && shop.add_expense("Gas", 0, PayMode::Cash).is_err());
    let onion = shop.stock().unwrap().into_iter().find(|i| i.name == "Onion").unwrap().id;
    shop.move_stock(onion, StockMove::Wasted, 250).unwrap();
    let r = shop.report(0).unwrap();
    assert_eq!((r.bills, r.sales, r.discounts, r.refunds, r.expenses, r.left), (2, 28400, 1000, 300, 2000, 26100));
    assert_eq!(r.modes, [("UPI".into(), 23100), ("Cash".into(), 5300)]);
    assert_eq!(r.dishes[0], ("Masala Chai".into(), 2));
    assert_eq!(r.wasted, [("Onion".into(), "0.25 kg".into())]);
    assert_eq!(shop.print_report(0).unwrap().slips[0].sums[0].1, "₹261");
    shop.remove_expense(r.spent[0].id).unwrap();
    assert_eq!(shop.report(0).unwrap().expenses, 0);
    assert_eq!(shop.report(1).unwrap().bills, 0);

    // A week later the same weekday is expected again.
    rusqlite::Connection::open(&path).unwrap().execute("UPDATE orders SET paid_at = paid_at - 7 * 86400000", []).unwrap();
    let paneer = shop.stock().unwrap().into_iter().find(|i| i.name == "Paneer").unwrap().id;
    shop.move_stock(paneer, StockMove::Counted, 50).unwrap();
    let k = shop.kitchen().unwrap();
    assert_eq!(k.expect, [("Masala Chai".into(), 2), ("Paneer Tikka".into(), 1)]);
    assert_eq!(k.buy, [("Paneer".into(), "0.15 kg".into())]);
}

fn ing(shop: &Shop, name: &str) -> Ingredient {
    shop.stock().unwrap().into_iter().find(|i| i.name == name).unwrap()
}

#[test]
fn oldest_stock_goes_first() {
    let mut shop = Shop::in_memory().unwrap();
    let day = |n: i64| (chrono::Local::now().date_naive() + chrono::Duration::days(n)).to_string();
    let paneer = ing(&shop, "Paneer").id; // 3 kg without a date
    let left = |shop: &Shop| ing(shop, "Paneer").batches.iter().map(|b| (b.left, b.days)).collect::<Vec<_>>();
    shop.move_dated(paneer, StockMove::Received, 1000, 40000, &day(5)).unwrap();
    shop.move_dated(paneer, StockMove::Received, 500, 0, &day(-1)).unwrap();
    assert!(shop.move_dated(paneer, StockMove::Received, 500, 0, "soon").is_err());
    assert_eq!((ing(&shop, "Paneer").stock, ing(&shop, "Paneer").cost), (4500, 40000));
    assert_eq!(left(&shop), [(500, -1), (1000, 5)]);
    shop.run("table 1 3 paneer tikka", "T1").unwrap(); // 600 g
    let total = shop.state().unwrap().orders.iter().find(|o| o.key == "T1").unwrap().totals.total;
    shop.pay("T1", &[(PayMode::Cash, total)], total, None).unwrap();
    assert_eq!(left(&shop), [(900, 5)]);
    let batch = ing(&shop, "Paneer").batches[0].id;
    shop.waste_batch(batch).unwrap();
    assert!(shop.waste_batch(batch).is_err());
    assert_eq!((ing(&shop, "Paneer").stock, left(&shop).len()), (3000, 0));
    // Stock below 0 eats into what comes in.
    shop.move_stock(paneer, StockMove::Wasted, 4000).unwrap();
    shop.move_dated(paneer, StockMove::Received, 3000, 0, &day(2)).unwrap();
    assert_eq!(left(&shop), [(2000, 2)]);

    let (onion, milk) = (ing(&shop, "Onion").id, ing(&shop, "Milk").id);
    assert_eq!(shop.count_stock(&[(paneer, 1900), (onion, 7850), (milk, 12500)]).unwrap().note, "3 counted, 2 different. See Report");
    assert_eq!(left(&shop), [(1900, 2)]);
    let r = shop.report(0).unwrap();
    assert_eq!(r.differences, [("Milk".into(), "0.5 L".into()), ("Paneer".into(), "-0.1 kg, −₹40".into())]);
    assert_eq!(r.wasted, [("Paneer".into(), "4.9 kg, ₹1,960".into())]);
}

#[test]
fn gravy_is_made_from_stock() {
    let mut shop = Shop::in_memory().unwrap();
    let (onion, tomato) = (ing(&shop, "Onion").id, ing(&shop, "Tomato").id); // 8 kg, 6 kg
    let gravy = Ingredient { name: "Gravy".into(), unit: "kg".into(), makes: 2000, parts: vec![(onion, 1000), (tomato, 1500)], ..Default::default() };
    assert!(shop.save_ingredient(Ingredient { parts: vec![], ..gravy.clone() }).is_err());
    shop.save_ingredient(gravy).unwrap();
    let mut gravy = ing(&shop, "Gravy");
    shop.move_dated(onion, StockMove::Received, 1000, 3000, "").unwrap();
    shop.move_dated(tomato, StockMove::Received, 1000, 4000, "").unwrap();
    shop.move_stock(gravy.id, StockMove::Made, 4000).unwrap();
    assert_eq!((ing(&shop, "Onion").stock, ing(&shop, "Tomato").stock, ing(&shop, "Gravy").stock), (7000, 4000, 4000));
    assert_eq!(ing(&shop, "Gravy").cost, 4500); // (2 x 30 + 3 x 40) / 4
    assert!(shop.move_stock(gravy.id, StockMove::Made, 6000).unwrap_err().to_string().contains("Not enough Tomato"));
    assert_eq!(ing(&shop, "Onion").stock, 7000, "nothing is used when it fails");
    assert!(shop.move_stock(onion, StockMove::Made, 1000).is_err());
    assert!(shop.remove_ingredient(onion).is_err());
    gravy.parts.push((gravy.id, 5));
    assert!(shop.save_ingredient(gravy).unwrap_err().to_string().contains("itself"));
}

#[test]
fn vendors_orders_and_dues() {
    let mut shop = Shop::in_memory().unwrap();
    shop.open_shift(100000).unwrap();
    assert!(shop.save_vendor(0, "Gupta Dairy", "123").is_err());
    shop.save_vendor(0, "Gupta Dairy", "98765 43210").unwrap();
    assert!(shop.save_vendor(0, "gupta dairy", "").is_err());
    let v = shop.buying().unwrap().vendors[0].id;
    let (paneer, milk) = (ing(&shop, "Paneer"), ing(&shop, "Milk"));
    shop.save_ingredient(Ingredient { vendor: v, ..paneer.clone() }).unwrap();
    shop.move_stock(paneer.id, StockMove::Counted, 400).unwrap(); // warns at 1 kg
    shop.move_stock(milk.id, StockMove::Counted, 400).unwrap();
    let b = shop.buying().unwrap();
    assert_eq!((b.vendors[0].low[0].qty, b.no_vendor), (1600, vec!["Milk".to_owned()]));
    assert!(shop.order_stock(v, &[(paneer.id, 0)]).is_err());
    shop.order_stock(v, &[(paneer.id, 1600), (milk.id, 5000)]).unwrap();
    let b = shop.buying().unwrap();
    assert!(b.vendors[0].low.is_empty() && b.no_vendor.is_empty(), "already ordered");
    let (phone, text) = shop.order_text(b.open[0].id).unwrap();
    assert!(text.ends_with("Order 1\nPaneer: 1.6 kg\nMilk: 5 L"), "{text}");
    assert!(whatsapp(&phone, &text).unwrap().starts_with("https://wa.me/919876543210?text="));
    assert!(shop.remove_vendor(v).is_err());

    let came = |ing, qty, price| Came { ing, qty, price, expires: String::new() };
    let lines = [came(paneer.id, 1500, 60000), came(milk.id, 5000, 30000)];
    assert!(shop.receive_order(1, &lines, 100000, PayMode::Cash).is_err());
    assert_eq!(ing(&shop, "Paneer").stock, 400);
    assert_eq!(shop.receive_order(1, &lines, 50000, PayMode::Cash).unwrap().note, "Order 1 is in stock. Gupta Dairy is owed ₹400");
    assert!(shop.receive_order(1, &lines, 0, PayMode::Cash).is_err(), "only once");
    assert_eq!((ing(&shop, "Paneer").stock, ing(&shop, "Paneer").cost, ing(&shop, "Milk").cost), (1900, 40000, 6000));
    assert!(shop.pay_vendor(v, 50000, PayMode::Cash).is_err() && shop.remove_vendor(v).is_err());
    shop.pay_vendor(v, 40000, PayMode::Upi).unwrap();
    assert_eq!(shop.shifts().unwrap().open.unwrap().expected, 50000);
    let spent = shop.report(0).unwrap().spent;
    assert_eq!(spent.iter().map(|e| e.amount).sum::<i64>(), 90000);
    assert!(shop.remove_expense(spent[0].id).is_err());
    shop.remove_vendor(v).unwrap();
    assert_eq!(ing(&shop, "Paneer").vendor, 0);
}

#[test]
fn partner_takes_an_order() {
    let mut shop = Shop::in_memory().unwrap();
    let mut s = shop.state().unwrap().settings;
    s.upi = "cafe@upi".into();
    shop.save_settings(s).unwrap();
    assert_eq!(shop.partner_hear("एक चाय देना", false, Asked::Nothing).unwrap(), Heard::NotMe);
    assert_eq!(shop.partner_hear("हे पार्टनर", false, Asked::Nothing).unwrap(), Heard::Hello);
    assert_eq!(shop.partner_hear("कैश", false, Asked::Nothing).unwrap(), Heard::NotMe);
    assert_eq!(shop.partner_hear("कैश", false, Asked::CashOrUpi).unwrap(), Heard::Cash);
    let Heard::Order { items, .. } = shop.partner_hear("हे पार्टनर एक कोल्ड ड्रिंक चाहिए", false, Asked::Nothing).unwrap() else { panic!() };
    let price = shop.partner_price(&items).unwrap();
    assert_eq!((price.lines[0].name.as_str(), price.totals.total), ("Cold Drink", 4200));
    assert!(shop.partner_orders().unwrap().is_empty(), "nothing is saved yet");

    // Cash: a slip now, the kitchen only after payment.
    let out = shop.partner_order(&items, true, None).unwrap();
    assert!(out.slips[0].title == "Order P1" && out.slips[0].foot.starts_with("NOT PAID"));
    let first: i64 = out.open.unwrap().parse().unwrap();
    assert!(shop.kitchen().unwrap().waiting.is_empty());
    let paid = shop.pay("P1", &[(PayMode::Cash, 4200)], 4200, None).unwrap();
    assert!(paid.slips[1].head.contains(&"TOKEN P1".to_owned()));
    let o = &shop.partner_orders().unwrap()[0];
    assert!(o.paid && !o.ready);
    let no = shop.kitchen().unwrap().waiting[0].no;
    shop.kot_ready(no, true).unwrap();
    assert!(shop.partner_orders().unwrap()[0].ready);
    assert!(shop.partner_cancel(first).is_err());

    // More for the same customer: its own payment and token. UPI needs name and number first.
    let second: i64 = shop.partner_order(&items, false, Some(first)).unwrap().open.unwrap().parse().unwrap();
    let o = shop.partner_orders().unwrap().pop().unwrap();
    assert_eq!((o.key.as_str(), o.after.as_deref(), o.how.as_str()), ("P2", Some("P1"), "UPI"));
    assert!(shop.partner_customer(second, "", "9876543210").is_err());
    assert!(shop.partner_customer(second, "Asha", "12345").is_err());
    assert!(shop.partner_customer(second, "Asha", "98765 43210").unwrap().is_some());
    assert_eq!(shop.partner_orders().unwrap()[1].phone, "9876543210");
    shop.partner_cancel(second).unwrap();
    assert_eq!(shop.partner_orders().unwrap().len(), 1);

    // What has run out is not taken.
    let bottle = ing(&shop, "Cold drink bottle").id;
    shop.move_stock(bottle, StockMove::Counted, 0).unwrap();
    assert_eq!(shop.partner_hear("हे पार्टनर एक कोल्ड ड्रिंक चाहिए", false, Asked::Nothing).unwrap(), Heard::Order { items: vec![], out: vec!["Cold Drink".into()], skipped: String::new() });
    assert!(shop.partner_order(&items, true, None).is_err());
}

#[test]
fn tokens_follow_the_kitchen() {
    let mut shop = Shop::in_memory().unwrap();
    let tea = id(&shop.state().unwrap(), "Masala Chai");
    let key = |out: Outcome| out.open.unwrap();
    let (a, b) = (key(shop.new_takeaway().unwrap()), { shop.change("P1", tea, 1).unwrap(); key(shop.new_takeaway().unwrap()) });
    shop.change(&b, tea, 2).unwrap();
    assert_eq!(shop.tokens().unwrap(), Tokens::default());
    shop.send_kot(&a).unwrap();
    shop.send_kot(&b).unwrap();
    assert_eq!(shop.tokens().unwrap().preparing, ["P1", "P2"]);
    let no = shop.kitchen().unwrap().waiting[0].no;
    shop.kot_ready(no, true).unwrap();
    assert_eq!(shop.tokens().unwrap(), Tokens { preparing: vec!["P2".into()], ready: vec!["P1".into()] });
    // One more dish: not ready any more. A cancelled order disappears.
    shop.change(&a, tea, 1).unwrap();
    shop.send_kot(&a).unwrap();
    shop.change(&b, tea, -2).unwrap();
    shop.send_kot(&b).unwrap();
    assert_eq!(shop.tokens().unwrap(), Tokens { preparing: vec!["P1".into()], ready: vec![] });
}

#[test]
fn barcodes() {
    let mut shop = Shop::in_memory().unwrap();
    let code = "8901764012273";
    assert!(shop.run(code, "T2").is_err());
    let mut d = dish(&shop, "Cold Drink");
    d.barcode = "12".into();
    assert!(shop.save_dish(d.clone()).is_err());
    d.barcode = format!(" {code} ");
    shop.save_dish(d.clone()).unwrap();
    assert_eq!(dish(&shop, "Cold Drink").barcode, code);
    let out = shop.run(code, "T2").unwrap();
    assert_eq!(out.note, "1 × Cold Drink added to T2");
    let mut other = dish(&shop, "Samosa");
    other.barcode = code.into();
    assert!(shop.save_dish(other.clone()).unwrap_err().to_string().contains("Cold Drink"));
    shop.remove_dish(d.id).unwrap();
    shop.save_dish(other).unwrap();

    let bottle = ing(&shop, "Cold drink bottle");
    assert_eq!(shop.pack(code).unwrap(), None);
    assert!(shop.scan_pack(code, "").is_err());
    shop.link_pack(code, bottle.id, 24_000, "").unwrap();
    shop.scan_pack(code, "2030-01-01").unwrap();
    let now = ing(&shop, "Cold drink bottle");
    assert_eq!((now.stock - bottle.stock, now.batches.len()), (48_000, 1));
}

#[test]
fn said_to_the_main_app() {
    let mut shop = Shop::in_memory().unwrap();
    let check = |s: Spoken| if let Spoken::Check(n, _) = s { n } else { panic!("{s:?}") };
    let left = |shop: &Shop, name: &str| shop.stock().unwrap().iter().find(|i| i.name == name).unwrap().stock;
    let milk = "हे पार्टनर दूध के दो सौ रुपये दिए";
    // Nobody is on the staff list yet, so nobody has to be chosen.
    let n = check(shop.speak(milk, "T1", None).unwrap());
    assert_eq!((n.what.as_str(), n.amount, n.staff), ("दूध", 20000, 0));
    shop.save_noted(&n, "", false).unwrap();

    shop.save_staff(0, "Ramesh").unwrap();
    shop.save_staff(0, "Sita").unwrap();
    assert!(shop.save_staff(0, "ramesh").is_err());
    let id = |shop: &Shop, name: &str| shop.staff().unwrap().staff.iter().find(|s| s.name == name).unwrap().id;
    let (ramesh, sita) = (id(&shop, "Ramesh"), id(&shop, "Sita"));
    let (r, s, stranger) = (vec![1.0, 0.1, 0.0], vec![0.0, 1.0, 0.1], vec![0.1, 0.0, -1.0]);
    assert!(!shop.knows_voices().unwrap());
    assert!(shop.learn_voice(ramesh, &[r.clone(), r.clone()]).is_err());
    assert!(shop.learn_voice(ramesh, &[r.clone(), r.clone(), s.clone()]).is_err());
    shop.learn_voice(ramesh, &[r.clone(), vec![2.0, 0.3, 0.1], r.clone()]).unwrap();
    shop.learn_voice(sita, &[s.clone(), s.clone(), s.clone()]).unwrap();

    let n = check(shop.speak(milk, "T1", Some(&r)).unwrap());
    assert_eq!(n.staff, ramesh);
    shop.save_noted(&n, "", false).unwrap();
    // A strange voice: somebody must be chosen.
    let mut n = check(shop.speak(milk, "T1", Some(&stranger)).unwrap());
    assert_eq!(shop.save_noted(&n, "", false).unwrap_err().to_string(), "Choose who said it");
    n.staff = sita;
    shop.save_noted(&n, "", false).unwrap();
    let day = shop.report(0).unwrap();
    assert_eq!((day.expenses, day.spent.iter().map(|e| e.who.as_str()).collect::<Vec<_>>()), (60000, vec!["", "Ramesh", "Sita"]));

    // Goods with a bill: only with its photo.
    let onion = left(&shop, "Onion");
    let n = check(shop.speak("दस किलो प्याज तीन सौ रुपये का आया", "T1", Some(&r)).unwrap());
    assert_eq!(shop.save_noted(&n, "", false).unwrap_err().to_string(), "Add a photo of the bill");
    assert_eq!((left(&shop, "Onion"), shop.report(0).unwrap().expenses), (onion, 60000), "nothing is half saved");
    shop.save_noted(&n, "QUJD", false).unwrap();
    assert_eq!((left(&shop, "Onion"), shop.report(0).unwrap().expenses), (onion + 10_000, 90000));
    let last = shop.staff().unwrap().said[0].clone();
    assert_eq!((last.who.as_str(), last.what.as_str(), last.photo), ("Ramesh", "Onion 10 kg received", true));
    assert_eq!(shop.said_photo(last.id).unwrap().as_deref(), Some("QUJD"));

    // Goods without one wait for the owner.
    shop.save_owner_pin("", "12").unwrap_err();
    shop.save_owner_pin("", "4321").unwrap();
    assert!(shop.save_owner_pin("1", "1111").is_err() && shop.has_owner_pin().unwrap());
    let n = check(shop.speak("पांच किलो आलू आया", "T1", Some(&s)).unwrap());
    let potato = left(&shop, "Potato");
    assert_eq!(shop.save_noted(&n, "", true).unwrap_err().to_string(), "Add a photo of the goods");
    for keep in [true, false] {
        shop.save_noted(&n, "QUJD", true).unwrap();
        let wait = shop.goods_waiting().unwrap();
        assert_eq!((wait.len(), wait[0].who.as_str(), wait[0].photo), (1, "Sita", true));
        assert!(shop.settle_goods(wait[0].id, keep, "0000").is_err());
        shop.settle_goods(wait[0].id, keep, "4321").unwrap();
        assert!(shop.settle_goods(wait[0].id, keep, "4321").is_err());
        assert_eq!(left(&shop, "Potato"), potato + 5_000, "the second one was refused");
    }

    // Wasted, used and finished need no photo.
    let tomato = left(&shop, "Tomato");
    shop.save_noted(&check(shop.speak("दो किलो टमाटर खराब हो गए", "T1", Some(&s)).unwrap()), "", false).unwrap();
    shop.save_noted(&check(shop.speak("एक किलो टमाटर इस्तेमाल हुआ", "T1", Some(&s)).unwrap()), "", false).unwrap();
    assert_eq!((left(&shop, "Tomato"), shop.report(0).unwrap().wasted.len()), (tomato - 3_000, 1));
    shop.save_noted(&check(shop.speak("टमाटर खत्म", "T1", Some(&s)).unwrap()), "", false).unwrap();
    assert_eq!(left(&shop, "Tomato"), 0);
    // A name of their own.
    let mut i = shop.stock().unwrap().into_iter().find(|i| i.name == "Oil").unwrap();
    i.aliases = "रिफाइंड".into();
    shop.save_ingredient(i).unwrap();
    assert_eq!(check(shop.speak("दो लीटर रिफाइंड गिर गया", "T1", None).unwrap()).moves[0].name, "Oil");

    // The rest of the day.
    assert_eq!(shop.speak("प्याज कितना है", "T1", None).unwrap(), Spoken::Answer(format!("Onion: {} kg in stock", plain(onion + 10_000, 3))));
    assert!(matches!(shop.speak("कल की बिक्री कितनी थी", "T1", None).unwrap(), Spoken::Answer(a) if a.contains("from 0 bills")));
    assert_eq!(shop.speak("टेबल दो पर एक चाय", "T1", None).unwrap(), Spoken::Order);
    assert_eq!(shop.speak("केओटी भेजो", "T1", None).unwrap(), Spoken::Order);
    assert_eq!(shop.speak("रिपोर्ट दिखाओ", "T1", None).unwrap(), Spoken::Page("Report".into()));
    shop.hear("टेबल दो पर एक चाय", "T1").unwrap();
    assert_eq!(shop.speak("टेबल दो कैश", "T1", None).unwrap(), Spoken::Pay("T2".into(), PayMode::Cash));
    assert_eq!(shop.speak("यूपीआई पेमेंट", "T2", None).unwrap(), Spoken::Pay("T2".into(), PayMode::Upi));
    assert_eq!(shop.speak("मसाला चाय का दाम पैंतीस रुपये करो", "T1", None).unwrap(), Spoken::Price { id: 1, name: "Masala Chai".into(), old: 3000, new: 3500 });
    shop.set_price(1, 3500).unwrap();
    assert_eq!(shop.state().unwrap().menu.iter().find(|m| m.id == 1).unwrap().price, 3500);
    assert_eq!(shop.speak("मेन्यू में नया आइटम लस्सी पचास रुपये", "T1", None).unwrap(), Spoken::NewDish("लस्सी".into(), 5000));

    // Leaving takes the voice away, and the report keeps the name.
    shop.remove_staff(ramesh).unwrap();
    assert_eq!(check(shop.speak(milk, "T1", Some(&r)).unwrap()).staff, 0);
    assert_eq!(shop.report(0).unwrap().spent[1].who, "Ramesh");
}

#[test]
fn other_computers_may_do_only_their_part() {
    let mut shop = Shop::in_memory().unwrap();
    shop.add_device("AB12", " Kitchen ", Role::Kitchen, "secret", 0, "").unwrap();
    assert!(shop.add_device("CD34", "kitchen", Role::Till, "x", 0, "").is_err());
    let k = shop.device("AB12").unwrap().unwrap();
    assert_eq!((k.role, k.secret.as_str(), k.used), (Role::Kitchen, "secret", false));
    shop.remove_device("AB12").unwrap();
    assert!(shop.device("AB12").unwrap().is_none());

    // An owner's phone needs the owner's PIN, and a staff phone belongs to somebody.
    assert!(shop.add_device("EF56", "Mine", Role::Owner, "x", 0, "").is_err());
    shop.save_owner_pin("", "4321").unwrap();
    assert!(shop.add_device("EF56", "Mine", Role::Owner, "x", 0, "1111").is_err());
    shop.add_device("EF56", "Mine", Role::Owner, "x", 0, "4321").unwrap();
    assert!(shop.add_device("GH78", "", Role::Staff, "x", 9, "").is_err());
    shop.save_staff(0, "Ravi").unwrap();
    let ravi = shop.staff().unwrap().staff[0].id;
    shop.add_device("GH78", "", Role::Staff, "x", ravi, "").unwrap();
    assert_eq!(shop.device("GH78").unwrap().unwrap().name, "Ravi's phone");
    shop.remove_staff(ravi).unwrap();
    assert!(shop.device("GH78").unwrap().is_none());
    assert!(may(Role::Owner, "owner_home") && !may(Role::Owner, "save_owner_pin") && !may(Role::Till, "owner_settle") && !may(Role::Staff, "owner_home") && !may(Role::Till, "my_check"));
    assert!(may(Role::Manager, "manager_home") && !may(Role::Manager, "owner_home") && !may(Role::Manager, "owner_settle") && !may(Role::Manager, "pay") && !may(Role::Till, "manager_paid"));
    assert!(may(Role::Kitchen, "kot_ready") && !may(Role::Kitchen, "pay") && !may(Role::Kitchen, "khata"));
    assert!(may(Role::Till, "pay") && !may(Role::Till, "import_web"));
    assert!(may(Role::Partner, "partner_order") && !may(Role::Partner, "pay") && !may(Role::Kiosk, "refund") && !may(Role::Tokens, "partner_orders"));
}

#[test]
fn commands_by_name() {
    use serde_json::json;
    let mut shop = Shop::in_memory().unwrap();
    let before = shop.changes();
    let out = shop.call("change", json!({ "key": "T2", "item": 1, "by": 2 })).unwrap();
    assert_eq!((out["open"].as_str(), out["state"]["orders"][1]["lines"][0]["qty"].as_i64()), (Some("T2"), Some(2)));
    let after = shop.changes();
    assert!(after > before);
    shop.call("state", json!({})).unwrap();
    assert_eq!(shop.changes(), after);
    let note = json!({ "text": "x", "what": "Gas", "amount": 100, "moves": [], "staff": 0 });
    shop.call("save_noted", json!({ "noted": note, "photo": "", "noBill": false })).unwrap();
    assert!(shop.call("change", json!({ "key": "T2" })).is_err());
    assert_eq!(shop.call("ai_key", json!({})).unwrap_err(), "There is no command ai_key");
}

#[test]
fn a_supplier_bill_goes_in_stock_once() {
    let mut shop = Shop::in_memory().unwrap();
    let milk = shop.stock().unwrap().into_iter().find(|i| i.unit == "L").unwrap();
    let line = |ing, name: &str, qty, price| BillLine { ing, name: name.into(), unit: "kg".into(), qty, price, sure: true, ..Default::default() };
    let mut bill = SupplierBill { vendor_name: "Sharma Dairy".into(), no: "A-17".into(), lines: vec![line(milk.id, "", 10_000, 60_000), line(0, "Khoya", 2_000, 80_000)], total: 147_000, ..Default::default() };
    assert!(shop.receive_bill(&bill, 200_000, PayMode::Cash, "", 0, "").is_err());
    shop.receive_bill(&bill, 47_000, PayMode::Cash, "", 0, "").unwrap();
    let find = |shop: &Shop, name: &str| shop.stock().unwrap().into_iter().find(|i| i.name == name).unwrap();
    assert_eq!((find(&shop, &milk.name).stock - milk.stock, find(&shop, &milk.name).cost), (10_000, 6_000));
    let v = shop.buying().unwrap().vendors.into_iter().find(|v| v.name == "Sharma Dairy").unwrap();
    assert_eq!((v.owed, find(&shop, "Khoya").stock, find(&shop, "Khoya").vendor), (100_000, 2_000, v.id));
    // The same bill again, and one with a line nobody could read: nothing changes.
    assert_eq!(shop.receive_bill(&bill, 0, PayMode::Cash, "", 0, "").unwrap_err().to_string(), "Bill A-17 from Sharma Dairy is already in stock");
    bill.no = "A-18".into();
    bill.lines[1] = line(milk.id, "", 0, 0);
    assert!(shop.receive_bill(&bill, 0, PayMode::Cash, "", 0, "").is_err());
    assert_eq!(find(&shop, &milk.name).stock - milk.stock, 10_000);
    assert!(shop.save_ai_key("hello").is_err());
    shop.save_ai_key(" sk-ant-test ").unwrap();
    assert_eq!(shop.ai_key().unwrap().as_deref(), Some("sk-ant-test"));
    assert!(!serde_json::to_string(&shop.state().unwrap()).unwrap().contains("sk-ant"));
}

#[test]
fn duty_and_attendance() {
    let mut shop = Shop::in_memory().unwrap();
    shop.save_staff(0, "Ravi").unwrap();
    let ravi = shop.staff().unwrap().staff[0].id;
    let mut week = [Some((0, 1440)); 7];
    shop.save_duty(ravi, week).unwrap();
    week[2] = Some((600, 600));
    assert!(shop.save_duty(ravi, week).is_err());

    let here = Spot { lat: 28.6, lon: 77.2, sure: 12.0 };
    assert!(shop.save_place(Spot { sure: 900.0, ..here }).is_err());
    assert!(!shop.owner_home(0).unwrap().has_place);
    shop.save_place(here).unwrap();

    // A second tap does nothing.
    shop.my_check(ravi, false, Some(Spot { lat: 28.601, ..here })).unwrap();
    shop.my_check(ravi, false, None).unwrap();
    let mine = shop.my_day(ravi).unwrap();
    assert_eq!((mine.now_in, mine.visits.len(), mine.visits[0].came_far), (true, 1, Some(111)));
    shop.my_check(ravi, true, None).unwrap();
    assert!(shop.my_day(ravi).unwrap().can_undo);
    shop.my_undo(ravi).unwrap();
    assert!(shop.my_day(ravi).unwrap().now_in && shop.my_undo(ravi).is_err());

    shop.my_expense(ravi, "दूध", 20000).unwrap();
    assert!(shop.my_expense(ravi, "", 20000).is_err() && shop.my_expense(99, "x", 1).is_err());
    // Goods from the phone: with a bill they go in stock, without one the owner decides, and the same photo counts once.
    let onion = |shop: &Shop| shop.stock().unwrap().into_iter().find(|i| i.name == "Onion").unwrap().stock;
    let before = onion(&shop);
    let read = shop.my_goods_read("दस किलो प्याज").unwrap();
    assert_eq!((read.len(), read[0].qty), (1, 10_000));
    assert!(shop.my_goods_read("दस किलो प्याज खराब हो गया").is_err() && shop.my_goods_read("नमस्ते").is_err());
    assert!(shop.my_goods(ravi, "", read.clone(), 0, "", false).is_err() && shop.my_goods(99, "", read.clone(), 0, "a", false).is_err());
    shop.my_goods(ravi, "दस किलो प्याज", read.clone(), 0, "a", false).unwrap();
    shop.my_goods(ravi, "दस किलो प्याज", read.clone(), 0, "a", false).unwrap();
    assert_eq!(onion(&shop), before + 10_000);
    shop.my_goods(ravi, "दस किलो प्याज", read, 0, "b", true).unwrap();
    assert_eq!(onion(&shop), before + 10_000);
    let goods = shop.my_day(ravi).unwrap().goods;
    assert_eq!(goods.iter().map(|g| g.state.as_str()).collect::<Vec<_>>(), ["owner", "saved"]);
    shop.owner_settle(goods[0].id, true).unwrap();
    assert_eq!(onion(&shop), before + 20_000);
    let dish = shop.owner_menu().unwrap()[0].id;
    shop.owner_off(dish, true).unwrap();
    assert!(shop.owner_menu().unwrap().iter().any(|m| m.id == dish && m.off) && shop.owner_off(9999, true).is_err());
    // Refund, recipe and settings from the owner's phone.
    shop.owner_off(dish, false).unwrap();
    shop.change("T1", dish, 1).unwrap();
    let total = shop.state().unwrap().orders.iter().find(|o| o.key == "T1").unwrap().totals.total;
    shop.pay("T1", &[(PayMode::Cash, total)], total, None).unwrap();
    let bill = shop.past_bills(0).unwrap().bills[0].clone();
    shop.owner_refund(bill.id, 100, PayMode::Cash, "", 0).unwrap();
    assert!(shop.owner_refund(bill.id, 100, PayMode::Cash, "", 0).is_err());
    assert_eq!(shop.past_bills(0).unwrap().bills[0].refunded, 100);
    shop.save_settings(Settings { upi: "shop@bank".into(), ..shop.owner_shop().unwrap() }).unwrap();
    shop.owner_save_shop(Settings { name: "New name".into(), upi: "thief@bank".into(), printer: "net x".into(), ..shop.owner_shop().unwrap() }).unwrap();
    let s = shop.owner_shop().unwrap();
    assert_eq!((s.name.as_str(), s.upi.as_str(), s.printer.as_str()), ("New name", "shop@bank", ""));
    let home = shop.owner_home(0).unwrap();
    assert!(home.has_place && home.team[0].now_in && home.team[0].today == Some((0, 1440)));
    assert_eq!((home.report.spent[0].who.as_str(), shop.my_day(ravi).unwrap().spent.len()), ("Ravi", 1));
}

#[test]
fn customers_order_from_their_phones() {
    let mut shop = Shop::in_memory().unwrap();
    let html = |p: Page| match p { Page::Html(200, h) => h, p => panic!("{p:?}") };
    assert!(!shop.guest_on().unwrap());
    let tables = shop.guest_tables().unwrap();
    assert_eq!((tables.len(), &tables), (6, &shop.guest_tables().unwrap()));
    let (key, code) = tables[1].clone();
    shop.save_dish(Dish { name: "<b>Roll".into(), cat: "New".into(), price: 5000, gst: 5, ..Default::default() }).unwrap();
    let menu = html(shop.guest("/q/x/", &code, None));
    assert!(menu.contains("Table 2") && menu.contains("&lt;b&gt;Roll") && !menu.contains("<b>Roll"));
    assert!(matches!(shop.guest("/q/x/", "nonsense", None), Page::Html(404, _)));

    let once = |n: u8| format!("{n:020}");
    let send = |shop: &mut Shop, n: u8, items: &str| shop.guest("/q/x/", &code, Some(&format!("once={}&{items}", once(n))));
    // Twice the same one is one order. Nothing is on the bill until the counter accepts.
    for _ in 0..2 {
        assert_eq!(send(&mut shop, 1, "item_1=2&item_5="), Page::Go(format!("/q/x/{code}/{}", once(1))));
    }
    let waiting = shop.guest_waiting().unwrap();
    assert_eq!((waiting.len(), waiting[0].label.as_str(), waiting[0].items.as_str()), (1, key.as_str(), "2 × Masala Chai"));
    assert!(html(shop.guest("/q/x/", &format!("{code}/{}", once(1)), None)).contains("Order sent"));
    let bill = |shop: &Shop| shop.state().unwrap().orders.into_iter().find(|o| o.key == key).map_or(0, |o| o.lines.iter().map(|l| l.qty).sum::<i64>());
    assert_eq!(bill(&shop), 0);
    let done = shop.guest_settle(waiting[0].id, true).unwrap();
    assert_eq!((done.slips.len(), bill(&shop), shop.kitchen().unwrap().waiting.is_empty()), (1, 2, false));
    assert!(shop.guest_settle(waiting[0].id, true).is_err());
    assert!(html(shop.guest("/q/x/", &format!("{code}/{}", once(1)), None)).contains("Order confirmed"));
    // Another table's link does not show it.
    assert!(matches!(shop.guest("/q/x/", &format!("{}/{}", tables[0].1, once(1)), None), Page::Html(404, _)));

    // Refused, too many, nothing, switched off, and more than the counter should have waiting.
    send(&mut shop, 2, "item_1=1");
    let id = shop.guest_waiting().unwrap()[0].id;
    shop.guest_settle(id, false).unwrap();
    assert_eq!(bill(&shop), 2);
    for wrong in ["item_1=21", "", "item_1=-4", "item_999=1"] {
        assert!(html(send(&mut shop, 3, wrong)).contains("class=\"bad\""), "{wrong}");
    }
    shop.owner_off(1, true).unwrap();
    assert!(html(send(&mut shop, 3, "item_1=1&item_5=2")).contains("value=\"2\""));
    shop.owner_off(1, false).unwrap();
    for n in 4..7 {
        assert!(matches!(send(&mut shop, n, "item_1=1"), Page::Go(_)));
    }
    assert!(html(send(&mut shop, 7, "item_1=1")).contains("still waiting"));
    shop.guest_stop().unwrap();
    assert!(shop.guest_waiting().unwrap().is_empty() && matches!(shop.guest("/q/x/", &code, None), Page::Html(404, _)));
    assert_ne!(shop.guest_tables().unwrap()[1].1, code);
}

#[test]
fn manager_confirms_partner_orders() {
    let mut shop = Shop::in_memory().unwrap();
    let items = [(shop.state().unwrap().menu[0].id, 1)];
    let id: i64 = shop.partner_order(&items, true, None).unwrap().open.unwrap().parse().unwrap();
    let o = shop.manager_home().unwrap().orders.into_iter().find(|o| o.id == id).unwrap();
    // Once, and only the right amount.
    assert!(shop.manager_paid(id, o.total + 100).is_err() && shop.manager_paid(9999, o.total).is_err());
    assert!(!shop.manager_paid(id, o.total).unwrap().slips.is_empty());
    assert!(shop.manager_paid(id, o.total).unwrap().slips.is_empty() && shop.manager_home().unwrap().orders.is_empty());
}

#[test]
fn a_table_tells_where_its_dishes_are() {
    let mut shop = Shop::open(&tempfile::tempdir().unwrap().path().join("shop.db")).unwrap();
    let at = |s: &Shop| s.state().unwrap().orders[0].clone();
    let places = |o: &Order| o.lines.iter().map(|l| l.places()).collect::<Vec<_>>();
    assert_eq!((at(&shop).opened, at(&shop).waiting), (0, 0));
    shop.run("table 1 2 chai kot", "T1").unwrap();
    shop.run("table 1 1 chai 1 samosa", "T1").unwrap();
    let o = at(&shop);
    assert_eq!(places(&o), [(1, 2, 0), (1, 0, 0)]);
    assert!(o.opened > 0 && o.waiting >= o.opened);
    shop.kot_ready(1, true).unwrap();
    let o = at(&shop);
    assert_eq!((places(&o), o.waiting), (vec![(1, 0, 2), (1, 0, 0)], 0));

    // The bill before payment says so, has no number, and is forgotten when something changes.
    let out = shop.print_bill("T1").unwrap();
    assert!(out.state.orders[0].billed && out.slips[0].foot == "Not paid yet" && !out.slips[0].head.iter().any(|h| h.contains("Bill")));
    let samosa = o.lines[1].item;
    let o = shop.change("T1", samosa, 1).unwrap().state.orders[0].clone();
    assert!(!o.billed);

    // Everything is sent, then the samosas are cancelled: the kitchen still has to hear it.
    shop.send_kot("T1").unwrap();
    let o = shop.change("T1", samosa, -2).unwrap().state.orders[0].clone();
    assert_eq!(o.cancelled, [(samosa, "Samosa".to_owned(), 2)]);
    assert!(o.unsent);
    assert!(shop.print_bill("T2").is_err());
}

#[test]
fn people_sign_in_and_their_name_stays_on_what_they_do() {
    use serde_json::json;
    let mut shop = Shop::in_memory().unwrap();
    shop.save_staff(0, "Ravi").unwrap();
    shop.save_staff(0, "Meena").unwrap();
    let id = |s: &Shop, n: &str| s.staff().unwrap().staff.iter().find(|p| p.name == n).unwrap().id;
    let (ravi, meena) = (id(&shop, "Ravi"), id(&shop, "Meena"));
    let milk = shop.stock().unwrap().into_iter().find(|i| i.name == "Milk").unwrap();
    shop.move_stock(milk.id, StockMove::Received, 1000).unwrap();
    assert!(shop.allowed("save_settings", &json!({})).is_ok(), "nobody signs in yet");

    // The owner's PIN comes first, and turns it on.
    assert!(shop.save_login(ravi, Job::Staff, Some("1234"), &Job::Staff.pages(), "").is_err());
    shop.save_owner_pin("", "987654").unwrap();
    assert!(shop.save_login(ravi, Job::Staff, Some("1234"), &Job::Staff.pages(), "111111").is_err());
    assert!(shop.save_login(ravi, Job::Staff, Some("12"), &Job::Staff.pages(), "987654").is_err());
    shop.save_login(ravi, Job::Staff, Some("1234"), &Job::Staff.pages(), "987654").unwrap();
    assert!(shop.allowed("change", &json!({})).is_err() && shop.allowed("state", &json!({})).is_ok());
    assert!(shop.save_owner_pin("987654", "").is_err(), "the owner could not sign in any more");
    assert_eq!(shop.me(0).unwrap().people.len(), 2, "Meena has no PIN");
    assert!(shop.sign_in(ravi, "4321").is_err() && shop.sign_in(meena, "").is_err());
    shop.sign_in(ravi, "1234").unwrap();

    shop.work_as(ravi);
    let noted = |moves: serde_json::Value| json!({ "noted": { "moves": moves } });
    for (cmd, args, ok) in [("change", json!({}), true), ("move_stock", json!({}), true), ("save_noted", noted(json!([1])), true), ("refund", json!({}), false), ("report", json!({}), false), ("set_price", json!({}), false), ("save_ingredient", json!({}), false), ("save_login", json!({}), false), ("save_settings", json!({}), false), ("add_device", json!({}), false), ("nothing", json!({}), false)] {
        assert_eq!(shop.allowed(cmd, &args).is_ok(), ok, "{cmd}");
    }
    assert!(shop.speak("chai ka price 50 rupaye", "T1", None).is_err());
    let mut seen = json!([{ "name": "Milk", "cost": 6000, "vendor": 1 }]);
    shop.trim("stock", &mut seen).unwrap();
    assert_eq!(seen[0]["cost"], 0);

    // Stock, khata, payments, shifts and expenses.
    shop.move_stock(milk.id, StockMove::Wasted, 500).unwrap();
    let chai = shop.state().unwrap().menu[0].id;
    let total = shop.change("T1", chai, 1).unwrap().state.orders[0].totals.total;
    shop.pay("T1", &[(PayMode::Khata, total)], total, Some(&Who { name: "Asha".into(), phone: String::new() })).unwrap();
    shop.open_shift(0).unwrap();
    shop.add_expense("Gas", 100, PayMode::Cash).unwrap();
    let log = shop.stock_log(0).unwrap();
    assert_eq!((log[0].why.as_str(), log[0].who.as_str(), log[0].qty), ("Wasted", "Ravi", -500));
    assert_eq!((log[1].why.as_str(), log[1].who.as_str()), ("Received", ""));
    assert_eq!(shop.khata().unwrap()[0].entries[0].3, "Ravi");
    assert_eq!(shop.report(0).unwrap().spent[0].who, "Ravi");

    shop.sign_in(OWNER, "987654").unwrap();
    shop.work_as(OWNER);
    let bill = shop.past_bills(0).unwrap().bills.remove(0);
    shop.refund(bill.id, 100, PayMode::Cash, "cold").unwrap();
    let bill = shop.past_bills(0).unwrap().bills.remove(0);
    assert_eq!((bill.who.as_str(), bill.refunded_by.as_str()), ("Ravi", "Owner"));
    shop.close_shift(0, "").unwrap();
    let shift = shop.shifts().unwrap().past.remove(0);
    assert_eq!((shift.opened_by.as_str(), shift.closed_by.as_str()), ("Ravi", "Owner"));

    // One account for the counter and the phone: the phone follows the role.
    shop.add_device("AB12", "", Role::Staff, "x", ravi, "").unwrap();
    shop.save_login(ravi, Job::Manager, None, &Job::Manager.pages(), "").unwrap();
    let phone = shop.device("AB12").unwrap().unwrap();
    assert_eq!((phone.role, phone.doer()), (Role::Manager, Some(ravi)));
    shop.save_login(meena, Job::Owner, Some("5555"), &Job::Owner.pages(), "").unwrap();
    shop.work_as(meena);
    assert!(shop.allowed("save_settings", &json!({})).is_ok());
    shop.work_as(ravi);
    assert!(shop.allowed("order_stock", &json!({})).is_ok() && shop.allowed("refund", &json!({})).is_err());
    shop.change_pin("1234", "7777").unwrap();
    assert!(shop.sign_in(ravi, "1234").is_err() && shop.sign_in(ravi, "7777").is_ok());

    // A removed person is out at once, and their name stays on what they did.
    shop.work_as(OWNER);
    shop.remove_staff(ravi).unwrap();
    assert!(!shop.me(ravi).unwrap().signed());
    assert_eq!(shop.stock_log(0).unwrap()[0].who, "Ravi");
    for _ in 0..5 {
        assert!(shop.sign_in(meena, "0000").is_err());
    }
    assert!(shop.sign_in(meena, "5555").unwrap_err().to_string().contains("wait"));
}

#[test]
fn the_owner_tells_the_phone_what_came_without_a_bill() {
    let mut shop = Shop::open(std::path::Path::new(":memory:")).unwrap();
    shop.work_as(OWNER);
    let Spoken::Check(noted, _) = shop.speak("दस किलो प्याज आया", "", None).unwrap() else { panic!() };
    let before = shop.stock().unwrap().into_iter().find(|i| i.id == noted.moves[0].ing).unwrap().stock;
    assert!(shop.owner_noted(&noted, "", true).is_err(), "a photo is needed");
    shop.owner_noted(&noted, "x", true).unwrap();
    // The owner is the one who would approve it, so nothing waits.
    assert!(shop.goods_waiting().unwrap().is_empty());
    assert_eq!(shop.stock().unwrap().into_iter().find(|i| i.id == noted.moves[0].ing).unwrap().stock, before + 10_000);
    assert!(may(Role::Owner, "owner_speak") && !may(Role::Manager, "owner_speak") && !may(Role::Staff, "owner_noted"));
}
