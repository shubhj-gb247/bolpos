//! The kitchen screen: tickets waiting, and what to prepare today.
use crate::{bills::day, clock_ms, label, say, stock, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeMap;

impl Shop {
    pub fn kitchen(&self) -> Result<Kitchen> {
        let now = Local::now().timestamp_millis();
        let tickets = |sql: &str| -> Result<Vec<Ticket>> {
            Ok(self
                .db
                .prepare(sql)?
                .query_map([], |r| {
                    let at: i64 = r.get(2)?;
                    let time = clock_ms(at);
                    Ok(Ticket {
                        no: r.get(0)?,
                        label: label(&r.get::<_, String>(1)?),
                        time: time.rsplit(", ").next().unwrap_or_default().to_owned(),
                        minutes: (now - at).max(0) / 60_000,
                        lines: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                    })
                })?
                .collect::<rusqlite::Result<_>>()?)
        };
        let waiting = tickets("SELECT no, key, at, lines FROM kots WHERE ready_at IS NULL ORDER BY no")?;
        let done = tickets("SELECT no, key, at, lines FROM kots WHERE ready_at > at ORDER BY ready_at DESC LIMIT 5")?;
        let (basis, expect) = self.expect()?;

        // What those plates need, against what is there.
        let mut need: BTreeMap<i64, i64> = BTreeMap::new();
        let mut recipe = self.db.prepare("SELECT ing, qty FROM recipe WHERE item = ?")?;
        for (item, _, plates) in &expect {
            for r in recipe.query_map([item], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
                let (ing, qty) = r?;
                *need.entry(ing).or_default() += qty * plates;
            }
        }
        let buy = stock::all(&self.db)?
            .into_iter()
            .filter_map(|i| {
                let short = need.get(&i.id)? - i.stock;
                (short > 0).then(|| (i.name, format!("{} {}", plain(short, 3), i.unit)))
            })
            .collect();
        Ok(Kitchen { waiting, done, basis, expect: expect.into_iter().map(|(_, n, q)| (n, q)).collect(), buy })
    }

    /// Plates to expect today: the average of the same weekday in the last 4 weeks, or else of the last 7 days.
    fn expect(&self) -> Result<(String, Vec<(i64, String, i64)>)> {
        let sold = |back: u64| -> Result<Vec<(i64, String, i64)>> {
            let d = day(back);
            Ok(self
                .db
                .prepare_cached(
                    "SELECT m.id, m.name, SUM(l.qty) FROM lines l JOIN orders o ON o.id = l.order_id JOIN menu m ON m.id = l.item
                     WHERE o.bill_no IS NOT NULL AND o.paid_at >= ? AND o.paid_at < ? AND NOT m.gone GROUP BY m.id",
                )?
                .query_map([d.from, d.to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?)
        };
        let filled = |backs: &[u64]| -> Result<Vec<Vec<(i64, String, i64)>>> { Ok(backs.iter().map(|b| sold(*b)).collect::<Result<Vec<_>>>()?.into_iter().filter(|d| !d.is_empty()).collect()) };
        let mut basis = "the same weekday in recent weeks";
        let mut days = filled(&[7, 14, 21, 28])?;
        if days.is_empty() {
            basis = "the last days";
            days = filled(&[1, 2, 3, 4, 5, 6])?;
        }
        if days.is_empty() {
            return Ok(Default::default());
        }
        let count = days.len() as i64;
        let mut sum: BTreeMap<i64, (String, i64)> = BTreeMap::new();
        for (id, name, q) in days.into_iter().flatten() {
            sum.entry(id).or_insert((name, 0)).1 += q;
        }
        let mut out: Vec<_> = sum.into_iter().map(|(id, (name, q))| (id, name, (q + count - 1) / count)).collect();
        out.sort_by_key(|x| -x.2);
        Ok((basis.into(), out))
    }

    /// `ready` false brings a ticket back that was marked too early.
    pub fn kot_ready(&mut self, no: i64, ready: bool) -> Result<Outcome> {
        self.act(|tx| {
            let Some((key, at)) = tx.query_row("SELECT key, at FROM kots WHERE no = ?", [no], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).optional()? else {
                return say("That ticket was not found");
            };
            let when = ready.then(|| Local::now().timestamp_millis().max(at + 1));
            tx.execute("UPDATE kots SET ready_at = ? WHERE no = ?", params![when, no])?;
            Ok(Outcome { note: format!("{} (KOT {no}) {}", label(&key), if ready { "is ready" } else { "is waiting again" }), ..Default::default() })
        })
    }
}
