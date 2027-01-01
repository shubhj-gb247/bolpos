//! Credit customers: who owes what, and money they pay back.
use crate::{clock_ms, people, say, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection};

impl Shop {
    /// Everyone on the khata, the largest balance first.
    pub fn khata(&self) -> Result<Vec<Customer>> {
        let mut all = self
            .db
            .prepare("SELECT c.id, c.name, c.phone, COALESCE(SUM(k.amount), 0) AS owes FROM customers c LEFT JOIN khata k ON k.customer = c.id GROUP BY c.id ORDER BY owes DESC, c.name")?
            .query_map([], |r| Ok(Customer { id: r.get(0)?, name: r.get(1)?, phone: r.get(2)?, owes: r.get(3)?, entries: vec![] }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut last = self.db.prepare(&format!("SELECT at, note, amount, {} FROM khata WHERE customer = ? ORDER BY id DESC LIMIT 30", people::name("doer")))?;
        for c in &mut all {
            c.entries = last.query_map([c.id], |r| Ok((clock_ms(r.get(0)?), r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
        }
        Ok(all)
    }

    pub fn khata_receive(&mut self, id: i64, amount: Paise, mode: PayMode) -> Result<Outcome> {
        if mode == PayMode::Khata {
            return say("Choose cash, UPI or card");
        }
        let Some(c) = self.khata()?.into_iter().find(|c| c.id == id) else { return say("That customer was not found") };
        if !(1..=c.owes).contains(&amount) {
            return say(format!("{} owes {}", c.name, rupees(c.owes.max(0))));
        }
        self.act(|tx| {
            note(tx, id, -amount, None, mode.label(), &format!("Paid by {}", mode.label()))?;
            let slip = Slip {
                title: "Khata payment".into(),
                head: vec![crate::settings(tx)?.name, c.name.clone(), crate::clock(Local::now())],
                rows: vec![(format!("Received by {}", mode.label()), rupees(amount))],
                sums: vec![("Still owes".into(), rupees(c.owes - amount))],
                foot: "Thank you!".into(),
            };
            Ok(Outcome { note: format!("{} received from {}", rupees(amount), c.name), slips: vec![slip], ..Default::default() })
        })
    }
}

pub(crate) fn note(db: &Connection, customer: i64, amount: Paise, order: Option<i64>, mode: &str, what: &str) -> Result<()> {
    db.execute(
        "INSERT INTO khata (customer, amount, order_id, mode, note, at) VALUES (?, ?, ?, ?, ?, ?)",
        params![customer, amount, order, mode, what, Local::now().timestamp_millis()],
    )?;
    Ok(())
}

/// The customer with this name or number, or a new one. Two people may share a name, so a different number is a different person.
/// Returns the id, and whether they are new.
pub(crate) fn find_or_add(db: &Connection, who: &Who) -> Result<(i64, bool)> {
    let name = who.name.trim();
    let digits: String = who.phone.chars().filter(char::is_ascii_digit).collect();
    let phone = if digits.len() > 10 { &digits[digits.len() - 10..] } else { &digits };
    if name.is_empty() {
        return say("Please enter the customer's name");
    }
    if !phone.is_empty() && phone.len() != 10 {
        return say("The phone number needs 10 digits");
    }
    let same: Vec<(i64, String)> = db
        .prepare("SELECT id, name, phone FROM customers")?
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<Vec<(i64, String, String)>>>()?
        .into_iter()
        .filter(|(_, n, p)| if phone.is_empty() || p.is_empty() { n.to_lowercase() == name.to_lowercase() } else { p == phone })
        .map(|(id, _, p)| (id, p))
        .collect();
    match &same[..] {
        [] => {
            db.execute("INSERT INTO customers (name, phone) VALUES (?, ?)", [name, phone])?;
            Ok((db.last_insert_rowid(), true))
        }
        [(id, had)] => {
            if had.is_empty() && !phone.is_empty() {
                db.execute("UPDATE customers SET phone = ? WHERE id = ?", params![phone, id])?;
            }
            Ok((*id, false))
        }
        _ => match same.iter().find(|(_, p)| !phone.is_empty() && p == phone) {
            Some((id, _)) => Ok((*id, false)),
            None => say(format!("There is more than one {name}. Please add the phone number")),
        },
    }
}
