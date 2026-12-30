//! Partner: the customer speaks an order, pays, and gets a token. The kitchen hears of it only after payment.
use crate::{spent, change, clock_ms, label, lines, menu_names, new_takeaway, order_id, say, settings, spoken, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

const SELECT: &str = "SELECT o.id, o.key, p.how, p.name, p.phone, p.after_id, p.at, o.paid_at FROM partner p JOIN orders o ON o.id = p.order_id";
const HOUR: i64 = 3_600_000;

impl Shop {
    /// `called` is true when the button was pressed, so "Hey Partner" is not needed.
    /// `voice` is the print of the voice that said it.
    pub fn partner_hear(&mut self, text: &str, called: bool, asked: Asked, voice: Option<&[f32]>) -> Result<Heard> {
        let after = spoken::after_partner(text);
        let called = called || after.is_some();
        let text = after.unwrap_or_else(|| text.to_owned());
        if text.trim().is_empty() {
            return Ok(if called { Heard::Hello } else { Heard::NotMe });
        }
        let answer = match asked {
            Asked::Nothing => None,
            Asked::CashOrUpi => spoken::answer(&text),
            Asked::YesOrNo => spoken::yes_or_no(&text),
        };
        if let Some(a) = answer {
            return Ok(a);
        }
        if !called {
            return Ok(Heard::NotMe);
        }
        let heard = spoken::understand(&text, &menu_names(&self.db)?);
        let spent = spent::read_expense(&text);
        let is_order = heard.as_ref().is_ok_and(|h| !h.command.items.is_empty());
        if let Some(t) = self.note_said(&text, voice, spent, is_order)?.filter(|t| !t.what.is_empty()) {
            return Ok(Heard::Expense(t));
        }
        let Ok(heard) = heard else { return Ok(Heard::Unclear) };
        let menu = self.state()?.menu;
        let (mut items, mut out) = (Vec::new(), Vec::new());
        for (id, n) in heard.command.items {
            match menu.iter().find(|m| m.id == id) {
                Some(m) if m.off || m.out => out.push(m.name.clone()),
                Some(_) => items.push((id, n)),
                None => {}
            }
        }
        Ok(if items.is_empty() && out.is_empty() { Heard::Unclear } else { Heard::Order { items, out, skipped: heard.skipped.join(" ") } })
    }

    /// What the dishes cost together, with GST. Nothing is saved.
    pub fn partner_price(&self, items: &[(i64, i64)]) -> Result<Order> {
        let s = settings(&self.db)?;
        let mut rows = Vec::new();
        for (id, qty) in items {
            let found = self.db.query_row("SELECT name, price, gst FROM menu WHERE id = ? AND NOT gone", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))).optional()?;
            let Some((name, price, gst)) = found else { return say("That item is no longer on the menu") };
            rows.push((Line { item: *id, name, qty: *qty, amount: price * qty }, price, gst));
        }
        let totals = crate::money::totals(rows.iter().map(|(l, price, gst)| (*price, l.qty, *gst)), Discount::None, s.prices_include_gst);
        Ok(Order { lines: rows.into_iter().map(|r| r.0).collect(), totals, ..Default::default() })
    }

    /// Saves the order and makes the slip for the customer. `after` is an earlier order of the same customer.
    pub fn partner_order(&mut self, items: &[(i64, i64)], cash: bool, after: Option<i64>) -> Result<Outcome> {
        if items.is_empty() || items.iter().any(|i| !(1..=99).contains(&i.1)) {
            return say("Order at least one dish");
        }
        self.act(|tx| {
            let key = new_takeaway(tx)?;
            for (item, qty) in items {
                change(tx, &key, *item, *qty)?;
            }
            let id = order_id(tx, &key)?.unwrap_or_default();
            let after = match after {
                Some(a) => tx.query_row("SELECT key FROM orders WHERE id = ?", [a], |r| r.get::<_, String>(0)).optional()?.map(|k| (a, k)),
                None => None,
            };
            let how = if cash { PayMode::Cash } else { PayMode::Upi };
            let now = Local::now().timestamp_millis();
            tx.execute("INSERT OR REPLACE INTO partner (order_id, how, after_id, at) VALUES (?, ?, ?, ?)", params![id, how.label(), after.as_ref().map(|a| a.0), now])?;

            let s = settings(tx)?;
            let (lines, totals) = lines(tx, id, &s)?;
            let mut head = vec![s.name, clock_ms(now)];
            head.extend(after.map(|a| format!("Added to order {}", a.1)));
            let slip = Slip {
                title: format!("Order {key}"),
                head,
                rows: lines.into_iter().map(|l| (format!("{} × {}", l.qty, l.name), rupees(l.amount))).collect(),
                sums: vec![("Total with GST".into(), rupees(totals.total))],
                foot: format!("NOT PAID YET. {}", if cash { "Please pay at the counter." } else { "Please pay by UPI." }),
            };
            Ok(Outcome { note: format!("Order {key} from Partner"), open: Some(id.to_string()), slips: vec![slip], ..Default::default() })
        })
    }

    /// Who is paying. Saved before the UPI QR is shown.
    pub fn partner_customer(&mut self, id: i64, name: &str, phone: &str) -> Result<Option<Qr>> {
        let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
        let name = name.trim();
        if name.is_empty() {
            return say("Please enter your name");
        }
        if digits.len() != 10 || !digits.starts_with(['6', '7', '8', '9']) {
            return say("Please enter a 10 digit mobile number");
        }
        let Some(o) = one(&self.db, id)?.filter(|o| !o.paid) else { return say("This order is closed") };
        self.db.execute("UPDATE partner SET name = ?, phone = ?, how = ? WHERE order_id = ?", params![name, digits, PayMode::Upi.label(), id])?;
        self.upi_qr(&o.key, o.total)
    }

    /// Orders of the last hour or so, the oldest first. The counter shows the unpaid ones, Partner the tokens.
    pub fn partner_orders(&self) -> Result<Vec<PartnerOrder>> {
        let since = Local::now().timestamp_millis() - HOUR;
        let ids = self
            .db
            .prepare_cached("SELECT o.id FROM partner p JOIN orders o ON o.id = p.order_id WHERE o.paid_at IS NULL OR o.paid_at > ? ORDER BY o.id")?
            .query_map([since], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        ids.into_iter().filter_map(|id| one(&self.db, id).transpose()).collect()
    }

    /// Only before payment. A paid one is refunded in Past bills.
    pub fn partner_cancel(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            let Some(o) = one(tx, id)? else { return say("This order is closed") };
            if o.paid || tx.query_row("SELECT 1 FROM lines WHERE order_id = ? AND sent > 0", [id], |_| Ok(())).optional()?.is_some() {
                return say("This order is already in the kitchen");
            }
            tx.execute("DELETE FROM orders WHERE id = ?", [id])?;
            Ok(Outcome { note: format!("Order {} cancelled", o.key), ..Default::default() })
        })
    }
}

fn one(db: &Connection, id: i64) -> Result<Option<PartnerOrder>> {
    let found = db
        .prepare_cached(&format!("{SELECT} WHERE o.id = ?"))?
        .query_row([id], |r| {
            let (key, paid): (String, Option<i64>) = (r.get(1)?, r.get(7)?);
            let o = PartnerOrder { id: r.get(0)?, label: label(&key), key, how: r.get(2)?, name: r.get(3)?, phone: r.get(4)?, time: clock_ms(r.get(6)?), paid: paid.is_some(), ..Default::default() };
            Ok((o, r.get::<_, Option<i64>>(5)?, r.get::<_, i64>(6)?))
        })
        .optional()?;
    let Some((mut o, after, at)) = found else { return Ok(None) };
    if let Some(a) = after {
        o.after = db.query_row("SELECT key FROM orders WHERE id = ?", [a], |r| r.get(0)).optional()?;
    }
    let (lines, totals) = lines(db, id, &settings(db)?)?;
    o.total = totals.total;
    o.items = lines.iter().map(|l| format!("{} × {}", l.qty, l.name)).collect::<Vec<_>>().join(", ");
    // Ready once every ticket of this order is.
    let (tickets, waiting): (i64, i64) = db.query_row("SELECT COUNT(*), COUNT(*) - COUNT(ready_at) FROM kots WHERE key = ? AND at >= ?", params![o.key, at], |r| Ok((r.get(0)?, r.get(1)?)))?;
    o.ready = o.paid && tickets > 0 && waiting == 0;
    Ok(Some(o))
}

/// The token line of a bill, for an order that Partner took.
pub(crate) fn token(db: &Connection, order: i64) -> Result<Option<String>> {
    Ok(db.query_row("SELECT o.key FROM partner p JOIN orders o ON o.id = p.order_id WHERE o.id = ?", [order], |r| r.get::<_, String>(0)).optional()?.map(|k| format!("TOKEN {k}")))
}
