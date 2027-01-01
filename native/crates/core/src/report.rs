//! The daily report and cash expenses.
use crate::{bills::{self, day}, people, say, stock, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection};

impl Shop {
    pub fn report(&self, back: u64) -> Result<Report> {
        let d = day(back);
        let span = [d.from, d.to];
        let one = |sql: &str| self.db.query_row(sql, span, |r| r.get::<_, i64>(0));
        let pairs = |sql: &str| -> Result<Vec<(String, i64)>> { Ok(self.db.prepare(sql)?.query_map(span, |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?) };

        let totals = self
            .db
            .prepare("SELECT totals FROM orders WHERE bill_no IS NOT NULL AND paid_at >= ? AND paid_at < ?")?
            .query_map(span, |r| r.get::<_, String>(0))?
            .map(|t| Ok(serde_json::from_str::<Totals>(&t?).unwrap_or_default()))
            .collect::<Result<Vec<_>>>()?;
        let sales: Paise = totals.iter().map(|t| t.total).sum();
        let refunds = -one("SELECT COALESCE(SUM(amount), 0) FROM payments WHERE amount < 0 AND at >= ? AND at < ?")?;
        let spent = self
            .db
            .prepare(&format!("SELECT e.id, e.what, e.amount, e.mode, e.fixed, COALESCE(f.name, {}) FROM expenses e LEFT JOIN staff f ON f.id = e.staff WHERE e.at >= ? AND e.at < ? ORDER BY e.id", people::name("e.doer")))?
            .query_map(span, |r| Ok(Expense { id: r.get(0)?, what: r.get(1)?, amount: r.get(2)?, mode: r.get(3)?, fixed: r.get(4)?, who: r.get(5)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // How much of each ingredient, and what it cost when that is known.
        let moved = |kind: StockMove, sign: i64| -> Result<Vec<(String, String)>> {
            Ok(self
                .db
                .prepare("SELECT i.name, SUM(s.qty) AS qty, i.unit, i.cost FROM stock_moves s JOIN ingredients i ON i.id = s.ing WHERE s.why = ? AND s.at >= ? AND s.at < ? GROUP BY i.id HAVING qty <> 0 ORDER BY i.name")?
                .query_map(params![kind.label(), d.from, d.to], |r| {
                    let (qty, cost) = (r.get::<_, i64>(1)? * sign, r.get::<_, i64>(3)?);
                    let mut text = format!("{} {}", plain(qty, 3), r.get::<_, String>(2)?);
                    if cost > 0 {
                        text += &format!(", {}", rupees(stock::value(qty, cost)));
                    }
                    Ok((r.get(0)?, text))
                })?
                .collect::<rusqlite::Result<_>>()?)
        };
        let expenses: Paise = spent.iter().map(|e| e.amount).sum();
        Ok(Report {
            day: d.name,
            today: bills::today(),
            bills: totals.len() as i64,
            sales,
            discounts: totals.iter().map(|t| t.discount).sum(),
            gst: totals.iter().map(|t| t.cgst + t.sgst).sum(),
            refunds,
            expenses,
            left: sales - refunds - expenses,
            modes: pairs("SELECT mode, SUM(amount) FROM payments WHERE amount > 0 AND at >= ? AND at < ? GROUP BY mode ORDER BY 2 DESC")?,
            khata_back: -one("SELECT COALESCE(SUM(amount), 0) FROM khata WHERE mode <> '' AND at >= ? AND at < ?")?,
            dishes: pairs("SELECT l.name, SUM(l.qty) FROM lines l JOIN orders o ON o.id = l.order_id WHERE o.bill_no IS NOT NULL AND l.qty > 0 AND o.paid_at >= ? AND o.paid_at < ? GROUP BY l.name ORDER BY 2 DESC, 1")?,
            wasted: moved(StockMove::Wasted, -1)?,
            differences: moved(StockMove::Counted, 1)?,
            spent,
        })
    }

    pub fn print_report(&mut self, back: u64) -> Result<Outcome> {
        let r = self.report(back)?;
        self.act(|tx| {
            let mut rows = vec![("Bills".to_owned(), r.bills.to_string()), ("Sales".into(), rupees(r.sales))];
            rows.extend(r.modes.iter().map(|(m, a)| (format!("  {m}"), rupees(*a))));
            rows.extend([("Discounts given".into(), rupees(r.discounts)), ("GST in sales".into(), rupees(r.gst)), ("Khata paid back".into(), rupees(r.khata_back)), ("Refunds".into(), rupees(r.refunds)), ("Expenses".into(), rupees(r.expenses))]);
            rows.extend(r.spent.iter().map(|e| (format!("  {}{}", e.what, if e.who.is_empty() { String::new() } else { format!(", {}", e.who) }), rupees(e.amount))));
            rows.extend(r.wasted.iter().map(|(n, q)| (format!("Wasted: {n}"), q.clone())));
            rows.extend(r.differences.iter().map(|(n, q)| (format!("Counted: {n}"), q.clone())));
            let slip = Slip { title: "Day report".into(), head: vec![crate::settings(tx)?.name, r.day], rows, sums: vec![("Sales less refunds, expenses".into(), rupees(r.left))], foot: String::new() };
            Ok(Outcome { note: "Day report".into(), slips: vec![slip], ..Default::default() })
        })
    }

    pub fn add_expense(&mut self, what: &str, amount: Paise, mode: PayMode) -> Result<Outcome> {
        self.act(|tx| {
            expense(tx, what, amount, mode)?;
            Ok(Outcome { note: format!("{}: {} saved", what.trim(), rupees(amount)), ..Default::default() })
        })
    }

    /// Only today's, so a day that is over keeps its numbers.
    pub fn remove_expense(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            if tx.execute("DELETE FROM expenses WHERE id = ? AND at >= ? AND NOT fixed", params![id, day(0).from])? == 0 {
                return say("Only today's expenses can be removed, and not payments to a vendor");
            }
            Ok(Outcome { note: "Expense removed".into(), ..Default::default() })
        })
    }
}

pub(crate) fn expense(db: &Connection, what: &str, amount: Paise, mode: PayMode) -> Result<i64> {
    if what.trim().is_empty() {
        return say("What was it for?");
    }
    if amount <= 0 {
        return say("The amount must be more than ₹0");
    }
    if mode == PayMode::Khata {
        return say("Choose cash, UPI or card");
    }
    db.execute("INSERT INTO expenses (what, amount, mode, at) VALUES (?, ?, ?, ?)", params![what.trim(), amount, mode.label(), Local::now().timestamp_millis()])?;
    Ok(db.last_insert_rowid())
}
