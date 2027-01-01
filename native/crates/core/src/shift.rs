//! The cash drawer: what it should hold, and what was counted.
use crate::{clock, clock_ms, people, say, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

impl Shop {
    pub fn shifts(&self) -> Result<ShiftBook> {
        let past = self
            .db
            .prepare(&format!("SELECT opened_at, closed_at, opening, expected, counted, note, {}, {} FROM shifts WHERE closed_at IS NOT NULL ORDER BY id DESC LIMIT 60", people::name("doer"), people::name("closer")))?
            .query_map([], |r| Ok(PastShift { opened: clock_ms(r.get(0)?), closed: clock_ms(r.get(1)?), opening: r.get(2)?, expected: r.get(3)?, counted: r.get(4)?, note: r.get(5)?, opened_by: r.get(6)?, closed_by: r.get(7)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ShiftBook { open: open(&self.db)?.map(|o| o.1), past })
    }

    pub fn open_shift(&mut self, opening: Paise) -> Result<Outcome> {
        self.act(|tx| {
            if open(tx)?.is_some() {
                return say("A shift is already open");
            }
            tx.execute("INSERT INTO shifts (opened_at, opening) VALUES (?, ?)", params![Local::now().timestamp_millis(), opening])?;
            Ok(Outcome { note: format!("Shift opened with {}", rupees(opening)), ..Default::default() })
        })
    }

    pub fn close_shift(&mut self, counted: Paise, why: &str) -> Result<Outcome> {
        self.act(|tx| {
            let Some((id, s)) = open(tx)? else { return say("No shift is open") };
            let now = Local::now();
            tx.execute("UPDATE shifts SET closed_at = ?, expected = ?, counted = ?, note = ? WHERE id = ?", params![now.timestamp_millis(), s.expected, counted, why.trim(), id])?;
            let result = short_or_extra(counted - s.expected);
            let mut rows = vec![("Opening cash".to_owned(), rupees(s.opening)), ("Cash bills".into(), rupees(s.bills)), ("Cash from khata".into(), rupees(s.khata)), ("Cash refunds".into(), rupees(-s.refunds)), ("Cash expenses".into(), rupees(-s.expenses))];
            if !why.trim().is_empty() {
                rows.push((why.trim().into(), String::new()));
            }
            let slip = Slip {
                title: "Shift closed".into(),
                head: vec![crate::settings(tx)?.name, format!("From {}", s.since), format!("To {}", clock(now))],
                rows,
                sums: vec![("Should be".into(), rupees(s.expected)), ("Counted".into(), rupees(counted))],
                foot: result.clone(),
            };
            Ok(Outcome { note: format!("Shift closed. {result}"), slips: vec![slip], ..Default::default() })
        })
    }
}

fn open(db: &Connection) -> Result<Option<(i64, OpenShift)>> {
    let Some((id, at, opening, who)) = db.query_row(&format!("SELECT id, opened_at, opening, {} FROM shifts WHERE closed_at IS NULL", people::name("doer")), [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get(3)?))).optional()? else {
        return Ok(None);
    };
    let sum = |sql: &str| db.query_row(sql, [at], |r| r.get::<_, i64>(0));
    let bills = sum("SELECT COALESCE(SUM(amount), 0) FROM payments WHERE mode = 'Cash' AND amount > 0 AND at >= ?")?;
    let refunds = -sum("SELECT COALESCE(SUM(amount), 0) FROM payments WHERE mode = 'Cash' AND amount < 0 AND at >= ?")?;
    let khata = -sum("SELECT COALESCE(SUM(amount), 0) FROM khata WHERE mode = 'Cash' AND at >= ?")?;
    let expenses = sum("SELECT COALESCE(SUM(amount), 0) FROM expenses WHERE mode = 'Cash' AND at >= ?")?;
    Ok(Some((id, OpenShift { since: clock_ms(at), who, opening, bills, khata, refunds, expenses, expected: opening + bills + khata - refunds - expenses })))
}
