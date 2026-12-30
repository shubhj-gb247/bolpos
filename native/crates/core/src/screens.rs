//! The token display on a second screen.
use crate::{Result, Shop};
use bolpos_types::*;
use chrono::Local;

const MINUTE: i64 = 60_000;

impl Shop {
    /// Takeaways the kitchen is working on, and those made in the last 15 minutes, the newest of them first.
    pub fn tokens(&self) -> Result<Tokens> {
        let now = Local::now().timestamp_millis();
        // Numbers start again at P1 every day, so only the last hours count.
        let tickets = self
            .db
            .prepare_cached("SELECT key, lines, ready_at FROM kots WHERE key LIKE 'P%' AND at > ? ORDER BY no")?
            .query_map([now - 6 * 60 * MINUTE], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<Vec<(String, String, Option<i64>)>>>()?;
        // (token, plates, when the last ticket was ready)
        let mut all: Vec<(String, i64, Option<i64>)> = Vec::new();
        for (key, lines, ready) in tickets {
            let plates: i64 = serde_json::from_str::<Vec<(String, i64)>>(&lines).unwrap_or_default().iter().map(|l| l.1).sum();
            match all.iter_mut().find(|t| t.0 == key) {
                Some(t) => {
                    t.1 += plates;
                    t.2 = t.2.zip(ready).map(|(a, b)| a.max(b));
                }
                None => all.push((key, plates, ready)),
            }
        }
        all.retain(|t| t.1 > 0); // the others were cancelled
        let mut ready: Vec<_> = all.iter().filter_map(|t| t.2.filter(|at| *at > now - 15 * MINUTE).map(|at| (at, t.0.clone()))).collect();
        ready.sort_by(|a, b| b.cmp(a));
        Ok(Tokens { preparing: all.into_iter().filter(|t| t.2.is_none()).map(|t| t.0).collect(), ready: ready.into_iter().map(|r| r.1).collect() })
    }
}
