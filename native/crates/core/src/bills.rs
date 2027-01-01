//! Discount on an open bill, and paid bills: list, reprint, refund.
use crate::{people, bill_rows, bill_slip, lines, settings, shop_head, khata, clock, label, order_id, say, state, Result, Shop};
use bolpos_types::*;
use chrono::{DateTime, Days, Local, NaiveTime};
use rusqlite::{params, Connection, OptionalExtension};

impl Shop {
    pub fn set_discount(&mut self, key: &str, discount: Discount) -> Result<Outcome> {
        match discount {
            Discount::Percent(p) if !(1..=10_000).contains(&p) => return say("The discount must be between 0 and 100%"),
            Discount::Amount(a) if a <= 0 => return say("The discount must be more than ₹0"),
            _ => {}
        }
        self.act(|tx| {
            let Some(id) = order_id(tx, key)? else { return say("Add items before the discount") };
            tx.execute("UPDATE orders SET discount = ?, billed = 0 WHERE id = ?", params![serde_json::to_string(&discount).unwrap(), id])?;
            let sub = state(tx)?.orders.into_iter().find(|o| o.key == key).map_or(0, |o| o.totals.sub);
            if matches!(discount, Discount::Amount(a) if a > sub) {
                return say(format!("The bill is only {}", rupees(sub)));
            }
            let note = if discount == Discount::None { "Discount removed" } else { "Discount added" };
            Ok(Outcome { note: note.into(), open: Some(key.into()), ..Default::default() })
        })
    }

    /// The bill to look at before paying. It gets its number when it is paid.
    pub fn print_bill(&mut self, key: &str) -> Result<Outcome> {
        self.act(|tx| {
            let Some(id) = order_id(tx, key)? else { return say(format!("{} has nothing to pay", label(key))) };
            let s = settings(tx)?;
            let (lines, t) = lines(tx, id, &s)?;
            if lines.is_empty() {
                return say(format!("{} has nothing to pay", label(key)));
            }
            tx.execute("UPDATE orders SET billed = 1 WHERE id = ?", [id])?;
            let mut head = shop_head(&s);
            head.extend([label(key), clock(Local::now())]);
            let (rows, sums) = bill_rows(lines, &t);
            Ok(Outcome { note: format!("The bill for {} is ready", label(key)), open: Some(key.into()), slips: vec![Slip { title: s.name, head, rows, sums, foot: "Not paid yet".into() }], ..Default::default() })
        })
    }

    /// Paid bills of one day, newest first. `back` 0 is today, 1 is yesterday.
    pub fn past_bills(&self, back: u64) -> Result<PastBills> {
        let d = day(back);
        let rows = self
            .db
            .prepare("SELECT id FROM orders WHERE bill_no IS NOT NULL AND paid_at >= ? AND paid_at < ? ORDER BY bill_no DESC")?
            .query_map([d.from, d.to], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        let bills = rows.into_iter().map(|id| paid(&self.db, id)).collect::<Result<_>>()?;
        Ok(PastBills { day: d.name, today: today(), bills })
    }

    pub fn reprint(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            let b = paid(tx, id)?;
            Ok(Outcome { note: format!("Copy of bill {}", b.no), slips: vec![bill_slip(tx, id, true)?], ..Default::default() })
        })
    }

    /// Gives money back. Stock stays as it is, because the food was already made.
    pub fn refund(&mut self, id: i64, amount: Paise, mode: PayMode, why: &str) -> Result<Outcome> {
        self.act(|tx| {
            let b = paid(tx, id)?;
            let left = b.total - b.refunded;
            if left == 0 {
                return say("This bill is already fully refunded");
            }
            if !(1..=left).contains(&amount) {
                return say(format!("The refund must be between ₹0 and {}", rupees(left)));
            }
            let (now, why) = (Local::now(), why.trim());
            tx.execute("INSERT INTO payments (order_id, mode, amount, note, at) VALUES (?, ?, ?, ?, ?)", params![id, mode.label(), -amount, why, now.timestamp_millis()])?;
            if mode == PayMode::Khata {
                let on: Option<i64> = tx.query_row("SELECT customer FROM khata WHERE order_id = ? AND amount > 0", [id], |r| r.get(0)).optional()?;
                let Some(customer) = on else { return say("This bill was not on a khata") };
                khata::note(tx, customer, -amount, Some(id), "", &format!("Refund of bill {}", b.no))?;
            }
            let slip = Slip {
                title: "Refund".into(),
                head: vec![crate::settings(tx)?.name, format!("Bill {}, {}", b.no, b.label), clock(now)],
                rows: if why.is_empty() { vec![] } else { vec![(why.into(), String::new())] },
                sums: vec![("Refunded".into(), rupees(amount))],
                foot: if mode == PayMode::Khata { "Taken off the khata".into() } else { format!("Paid back by {}", mode.label()) },
            };
            Ok(Outcome { note: format!("{} refunded on bill {}", rupees(amount), b.no), slips: vec![slip], ..Default::default() })
        })
    }
}

pub(crate) struct Day {
    pub name: String,
    pub from: i64,
    /// The first moment of the next day.
    pub to: i64,
}

pub(crate) fn today() -> String {
    Local::now().date_naive().to_string()
}

/// `back` 0 is today, 1 is yesterday.
pub(crate) fn day(back: u64) -> Day {
    let day = Local::now().date_naive().checked_sub_days(Days::new(back)).unwrap_or_default();
    let start = |d: chrono::NaiveDate| d.and_time(NaiveTime::MIN).and_local_timezone(Local).earliest().map_or(0, |t| t.timestamp_millis());
    Day { name: day.format("%a, %d %b %Y").to_string(), from: start(day), to: start(day + Days::new(1)) }
}

fn paid(db: &Connection, id: i64) -> Result<PaidBill> {
    let found = db
        .query_row(
            &format!("SELECT bill_no, key, paid_at, total, (SELECT COALESCE(-SUM(amount), 0) FROM payments WHERE order_id = orders.id AND amount < 0),
             (SELECT GROUP_CONCAT(qty || ' × ' || name, ', ') FROM lines WHERE order_id = orders.id AND qty > 0),
             (SELECT c.name FROM khata k JOIN customers c ON c.id = k.customer WHERE k.order_id = orders.id AND k.amount > 0),
             COALESCE((SELECT {0} FROM payments WHERE order_id = orders.id AND amount > 0 ORDER BY id LIMIT 1), ''),
             COALESCE((SELECT {0} FROM payments WHERE order_id = orders.id AND amount < 0 ORDER BY id DESC LIMIT 1), '')
             FROM orders WHERE id = ? AND bill_no IS NOT NULL", people::name("payments.doer")),
            [id],
            |r| {
                let at = DateTime::from_timestamp_millis(r.get(2)?).unwrap_or_default().with_timezone(&Local);
                Ok(PaidBill {
                    id,
                    no: r.get(0)?,
                    label: label(&r.get::<_, String>(1)?),
                    time: at.format("%-I:%M %P").to_string(),
                    total: r.get(3)?,
                    refunded: r.get(4)?,
                    items: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    khata: r.get(6)?,
                    who: r.get(7)?,
                    refunded_by: r.get(8)?,
                    paid_by: String::new(),
                })
            },
        )
        .optional()?;
    let Some(mut b) = found else { return say("That bill was not found") };
    b.paid_by = paid_by(db, id)?;
    Ok(b)
}

/// "Cash", or "Cash ₹100, UPI ₹289" when it was split.
pub(crate) fn paid_by(db: &Connection, id: i64) -> Result<String> {
    let parts = db
        .prepare("SELECT mode, amount FROM payments WHERE order_id = ? AND amount > 0 ORDER BY id")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, Paise)>>>()?;
    Ok(match &parts[..] {
        [(mode, _)] => mode.clone(),
        _ => parts.iter().map(|(m, a)| format!("{m} {}", rupees(*a))).collect::<Vec<_>>().join(", "),
    })
}
