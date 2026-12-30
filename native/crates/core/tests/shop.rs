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
    let err = shop.pay("T4", PayMode::Cash, 38800).unwrap_err().to_string();
    assert!(err.contains("₹389"), "{err}");

    let out = shop.pay("T4", PayMode::Upi, 38900).unwrap();
    assert_eq!(out.slips.len(), 2, "a kitchen ticket and the bill");
    assert!(order(&out.state, "T4").lines.is_empty());
    assert_eq!(stock(&path, "Paneer"), 2800);
    assert_eq!(stock(&path, "Milk"), 11800);
    assert!(shop.pay("T4", PayMode::Upi, 38900).is_err(), "cannot be paid twice");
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
    assert!(shop.pay("T2", PayMode::Cash, 0).is_err());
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
    let paid = shop.pay("P1", PayMode::Cash, total).unwrap();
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
    assert_eq!(shop.upi_qr("T6").unwrap(), None, "no QR before there is a UPI ID");
    let mut s = shop.state().unwrap().settings;
    s.upi = "not an id".into();
    assert!(shop.save_settings(s.clone()).is_err());
    s.upi = " cafe@examplebank ".into();
    s.tables = 2;
    let out = shop.save_settings(s).unwrap();
    assert_eq!(out.state.settings.upi, "cafe@examplebank");
    assert_eq!(out.state.orders.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), ["T1", "T2", "T6"], "an open table never disappears");
    assert!(shop.upi_qr("T6").unwrap().unwrap().size > 20);
    assert_eq!(shop.upi_qr("T1").unwrap(), None);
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
