//! Vendors, purchase orders and what is owed for them.
use crate::{note, clock_ms, report, say, settings, stock, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

type Lines = Vec<(i64, i64)>;

impl Shop {
    pub fn buying(&self) -> Result<Buying> {
        let ings = stock::all(&self.db)?;
        let named = |lines: &Lines| -> Vec<BuyLine> {
            lines.iter().filter_map(|(id, qty)| ings.iter().find(|i| i.id == *id).map(|i| BuyLine { ing: i.id, name: i.name.clone(), unit: i.unit.clone(), qty: *qty })).collect()
        };
        let open = self
            .db
            .prepare("SELECT p.id, p.vendor, v.name, p.at, p.lines FROM purchases p JOIN vendors v ON v.id = p.vendor WHERE p.received_at IS NULL ORDER BY p.id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, String>(4)?)))?
            .map(|r| {
                let (id, vendor, name, at, lines) = r?;
                Ok(Purchase { id, vendor, name, time: clock_ms(at), lines: named(&serde_json::from_str(&lines).unwrap_or_default()) })
            })
            .collect::<Result<Vec<_>>>()?;
        // Low, bought rather than made, and not ordered yet. Enough to be back at twice the warning level.
        let low: Vec<_> = ings
            .iter()
            .filter(|i| i.low > 0 && i.stock <= i.low && i.makes == 0 && !open.iter().any(|p| p.lines.iter().any(|l| l.ing == i.id)))
            .map(|i| {
                let want = i.low * 2 - i.stock;
                (i, if i.unit == "pc" { (want + 999) / 1000 * 1000 } else { want })
            })
            .collect();
        let mut last = self.db.prepare("SELECT at, note, amount FROM dues WHERE vendor = ? ORDER BY id DESC LIMIT 30")?;
        let mut vendors = self
            .db
            .prepare("SELECT id, name, phone, COALESCE((SELECT SUM(amount) FROM dues WHERE vendor = vendors.id), 0) FROM vendors WHERE NOT gone ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| Ok(Vendor { id: r.get(0)?, name: r.get(1)?, phone: r.get(2)?, owed: r.get(3)?, ..Default::default() }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for v in &mut vendors {
            v.entries = last.query_map([v.id], |r| Ok((clock_ms(r.get(0)?), r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            v.low = named(&low.iter().filter(|(i, _)| i.vendor == v.id).map(|(i, q)| (i.id, *q)).collect());
            v.sells = named(&ings.iter().filter(|i| i.vendor == v.id).map(|i| (i.id, 0)).collect());
        }
        let no_vendor = low.iter().filter(|(i, _)| !vendors.iter().any(|v| v.id == i.vendor)).map(|(i, _)| i.name.clone()).collect();
        Ok(Buying { vendors, open, no_vendor })
    }

    /// Adds a vendor (id 0) or changes one.
    pub fn save_vendor(&mut self, id: i64, name: &str, phone: &str) -> Result<Outcome> {
        let (name, phone) = (name.trim(), phone.trim());
        if name.is_empty() {
            return say("Please enter the vendor's name");
        }
        if !phone.is_empty() && whatsapp(phone, "").is_none() {
            return say("The phone number needs at least 10 digits");
        }
        self.act(|tx| {
            if tx.query_row("SELECT 1 FROM vendors WHERE NOT gone AND id <> ? AND name = ? COLLATE NOCASE", params![id, name], |_| Ok(())).optional()?.is_some() {
                return say(format!("{name} is already in the list"));
            }
            if id == 0 {
                tx.execute("INSERT INTO vendors (name, phone) VALUES (?, ?)", [name, phone])?;
            } else {
                tx.execute("UPDATE vendors SET name = ?, phone = ? WHERE id = ?", params![name, phone, id])?;
            }
            Ok(Outcome { note: format!("{name} saved"), ..Default::default() })
        })
    }

    pub fn remove_vendor(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            if owed(tx, id)? != 0 {
                return say("Clear what is owed first");
            }
            if tx.query_row("SELECT 1 FROM purchases WHERE vendor = ? AND received_at IS NULL", [id], |_| Ok(())).optional()?.is_some() {
                return say("An order to this vendor is still open");
            }
            tx.execute("UPDATE vendors SET gone = 1 WHERE id = ?", [id])?;
            tx.execute("UPDATE ingredients SET vendor = 0 WHERE vendor = ?", [id])?;
            Ok(Outcome { note: "Vendor removed".into(), ..Default::default() })
        })
    }

    /// Notes what was ordered. Sending it is up to the person.
    pub fn order_stock(&mut self, vendor: i64, lines: &[(i64, i64)]) -> Result<Outcome> {
        self.act(|tx| {
            let lines: Vec<_> = lines.iter().filter(|l| l.1 != 0).collect();
            if lines.is_empty() || lines.iter().any(|l| l.1 < 0) {
                return say("Type how much to order for at least one ingredient");
            }
            let name = vendor_name(tx, vendor)?;
            tx.execute("INSERT INTO purchases (vendor, at, lines) VALUES (?, ?, ?)", params![vendor, Local::now().timestamp_millis(), serde_json::to_string(&lines).unwrap()])?;
            Ok(Outcome { note: format!("Order {} to {name} saved. Now send it", tx.last_insert_rowid()), ..Default::default() })
        })
    }

    /// The order as a message, and the vendor's phone.
    pub fn order_text(&self, id: i64) -> Result<(String, String)> {
        let Some(p) = self.buying()?.open.into_iter().find(|p| p.id == id) else { return say("That order is no longer open") };
        let phone = self.db.query_row("SELECT phone FROM vendors WHERE id = ?", [p.vendor], |r| r.get(0))?;
        let lines: Vec<String> = p.lines.iter().map(|l| format!("{}: {} {}", l.name, plain(l.qty, 3), l.unit)).collect();
        Ok((phone, format!("{}\nOrder {id}\n{}", settings(&self.db)?.name, lines.join("\n"))))
    }

    pub fn cancel_order(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            if tx.execute("DELETE FROM purchases WHERE id = ? AND received_at IS NULL", [id])? == 0 {
                return say("That order is no longer open");
            }
            Ok(Outcome { note: format!("Order {id} cancelled"), ..Default::default() })
        })
    }

    /// Puts what really came into stock. What is not paid now is owed.
    pub fn receive_order(&mut self, id: i64, came: &[Came], paid: Paise, mode: PayMode) -> Result<Outcome> {
        self.act(|tx| {
            let Some(vendor) = tx.query_row("SELECT vendor FROM purchases WHERE id = ? AND received_at IS NULL", [id], |r| r.get::<_, i64>(0)).optional()? else {
                return say("That order is no longer open");
            };
            let mut total = 0;
            for c in came.iter().filter(|c| c.qty != 0) {
                stock::receive(tx, c.ing, c.qty, c.price, &c.expires)?;
                total += c.price;
            }
            if !came.iter().any(|c| c.qty > 0) {
                return say("Type how much came in, or cancel the order");
            }
            if paid > total {
                return say(format!("The bill is only {}", rupees(total)));
            }
            tx.execute("UPDATE purchases SET received_at = ? WHERE id = ?", params![Local::now().timestamp_millis(), id])?;
            if total > 0 {
                due(tx, vendor, total, &format!("Order {id}"))?;
            }
            let name = vendor_name(tx, vendor)?;
            if paid != 0 {
                pay(tx, vendor, &name, paid, mode)?;
            }
            let mut note = format!("Order {id} is in stock");
            if total > paid {
                note += &format!(". {name} is owed {}", rupees(owed(tx, vendor)?));
            }
            Ok(Outcome { note, ..Default::default() })
        })
    }

    /// Puts a supplier's bill in stock that nobody ordered here, after a person checked it. What is not paid now is owed.
    /// `said` is what was told by voice before, if anything, and `photo` the bill as JPEG in base64.
    pub fn receive_bill(&mut self, bill: &SupplierBill, paid: Paise, mode: PayMode, said: &str, staff: i64, photo: &str) -> Result<Outcome> {
        self.act(|tx| {
            if bill.lines.is_empty() {
                return say("There is nothing on this bill to put in stock");
            }
            if bill.total < 0 || paid < 0 || paid > bill.total {
                return say(format!("The bill is only {}", rupees(bill.total.max(0))));
            }
            let typed = bill.vendor_name.trim();
            let vendor = match bill.vendor {
                0 if typed.is_empty() => return say("Who is this bill from?"),
                0 => match tx.query_row("SELECT id FROM vendors WHERE NOT gone AND name = ? COLLATE NOCASE", [typed], |r| r.get(0)).optional()? {
                    Some(id) => id,
                    None => {
                        tx.execute("INSERT INTO vendors (name, phone) VALUES (?, '')", [typed])?;
                        tx.last_insert_rowid()
                    }
                },
                id => id,
            };
            let name = vendor_name(tx, vendor)?;
            let no = bill.no.trim();
            if !no.is_empty() && tx.query_row("SELECT 1 FROM purchases WHERE vendor = ? AND bill_no = ? COLLATE NOCASE", params![vendor, no], |_| Ok(())).optional()?.is_some() {
                return say(format!("Bill {no} from {name} is already in stock"));
            }
            let mut lines: Lines = Vec::new();
            for l in &bill.lines {
                let ing = match l.ing {
                    0 => {
                        let ing = stock::put(tx, &Ingredient { name: l.name.clone(), unit: l.unit.clone(), ..Default::default() })?;
                        tx.execute("UPDATE ingredients SET vendor = ? WHERE id = ?", [vendor, ing])?;
                        ing
                    }
                    ing => ing,
                };
                if l.qty <= 0 {
                    return say(format!("How much {} came?", stock::one(tx, ing)?.name));
                }
                stock::receive(tx, ing, l.qty, l.price, &l.expires)?;
                lines.push((ing, l.qty));
            }
            let now = Local::now().timestamp_millis();
            tx.execute("INSERT INTO purchases (vendor, at, lines, received_at, bill_no) VALUES (?1, ?2, ?3, ?2, ?4)", params![vendor, now, serde_json::to_string(&lines).unwrap(), no])?;
            if bill.total > 0 {
                due(tx, vendor, bill.total, &if no.is_empty() { "Bill".to_owned() } else { format!("Bill {no}") })?;
            }
            if paid > 0 {
                pay(tx, vendor, &name, paid, mode)?;
            }
            if !said.is_empty() {
                note::somebody(tx, staff)?;
            }
            note::log(tx, if said.is_empty() { "Photo of a bill" } else { said }, &format!("{} items from {name}", lines.len()), 0, staff, photo)?;
            let mut note = format!("{} items from {name} are in stock", lines.len());
            if bill.total > paid {
                note += &format!(". {name} is owed {}", rupees(owed(tx, vendor)?));
            }
            Ok(Outcome { note, ..Default::default() })
        })
    }

    pub fn pay_vendor(&mut self, id: i64, amount: Paise, mode: PayMode) -> Result<Outcome> {
        self.act(|tx| {
            let name = vendor_name(tx, id)?;
            let owes = owed(tx, id)?;
            if amount > owes {
                return say(format!("{name} is owed only {}", rupees(owes.max(0))));
            }
            pay(tx, id, &name, amount, mode)?;
            Ok(Outcome { note: format!("{name} paid {}, {} left", rupees(amount), rupees(owes - amount)), ..Default::default() })
        })
    }
}

fn vendor_name(db: &Connection, id: i64) -> Result<String> {
    match db.query_row("SELECT name FROM vendors WHERE id = ? AND NOT gone", [id], |r| r.get(0)).optional()? {
        Some(name) => Ok(name),
        None => say("That vendor was not found"),
    }
}

fn owed(db: &Connection, vendor: i64) -> Result<Paise> {
    Ok(db.query_row("SELECT COALESCE(SUM(amount), 0) FROM dues WHERE vendor = ?", [vendor], |r| r.get(0))?)
}

fn due(db: &Connection, vendor: i64, amount: Paise, note: &str) -> Result<()> {
    db.execute("INSERT INTO dues (vendor, amount, note, at) VALUES (?, ?, ?, ?)", params![vendor, amount, note, Local::now().timestamp_millis()])?;
    Ok(())
}

/// Money to a vendor is also an expense of the day, so the drawer and the report agree.
fn pay(db: &Connection, vendor: i64, name: &str, amount: Paise, mode: PayMode) -> Result<()> {
    let expense = report::expense(db, &format!("Paid to {name}"), amount, mode)?;
    db.execute("UPDATE expenses SET fixed = 1 WHERE id = ?", [expense])?;
    due(db, vendor, -amount, &format!("Paid, {}", mode.label()))
}
