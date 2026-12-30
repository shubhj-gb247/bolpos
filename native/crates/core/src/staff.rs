//! The people who work here, telling them apart by voice, and expenses they tell Partner.
use crate::{bills::day, clock_ms, report, say, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

/// How alike two voices must be (1 is the same). Measured with 65 Hindi speakers, 6 of them as staff:
/// about 96 of 100 sentences get the right name, and 6 of 100 from strangers get a name. So the name is always shown.
const SAME: f32 = 0.52;
/// Recordings used to learn one voice.
const LESSONS: usize = 3;
/// How long Partner waits for a yes before the counter is asked instead.
const PATIENCE: i64 = 60_000;
const MONTHS: i64 = 90 * 24 * 3_600_000;

fn alike(a: &[f32], b: &[f32]) -> f32 {
    let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f32>();
    let size = (dot(a, a) * dot(b, b)).sqrt();
    if a.len() != b.len() || size <= 0.0 { 0.0 } else { dot(a, b) / size }
}

fn voices(db: &Connection) -> Result<Vec<(i64, String, Vec<f32>)>> {
    let rows = db
        .prepare_cached("SELECT id, name, voice FROM staff WHERE NOT gone AND voice IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(|(id, name, v)| (id, name, serde_json::from_str(&v).unwrap_or_default())).collect())
}

/// Whose voice this is, if it is one of the staff.
fn whose(db: &Connection, voice: &[f32]) -> Result<Option<(i64, String)>> {
    let best = voices(db)?.into_iter().map(|(id, name, v)| (alike(&v, voice), id, name)).max_by(|a, b| a.0.total_cmp(&b.0));
    Ok(best.filter(|b| b.0 >= SAME).map(|b| (b.1, b.2)))
}

impl Shop {
    pub fn staff(&self) -> Result<StaffBook> {
        let staff = self
            .db
            .prepare_cached("SELECT id, name, voice IS NOT NULL FROM staff WHERE NOT gone ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| Ok(Staff { id: r.get(0)?, name: r.get(1)?, known: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(StaffBook { staff, said: said(&self.db, "s.at >= ?1", day(0).from)? })
    }

    pub fn save_staff(&mut self, id: i64, name: &str) -> Result<Outcome> {
        let name = name.trim();
        if name.is_empty() {
            return say("Please type a name");
        }
        self.act(|tx| {
            let same = tx.prepare("SELECT name FROM staff WHERE NOT gone AND id <> ?")?.query_map([id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            if same.iter().any(|n| n.to_lowercase() == name.to_lowercase()) {
                return say(format!("{name} is already on the list. Add a surname or a letter"));
            }
            if id == 0 {
                tx.execute("INSERT INTO staff (name) VALUES (?)", [name])?;
            } else {
                tx.execute("UPDATE staff SET name = ? WHERE id = ?", params![name, id])?;
            }
            Ok(Outcome { note: format!("{name} saved"), ..Default::default() })
        })
    }

    /// The voice print is deleted. What the person told Partner stays, with the name.
    pub fn remove_staff(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            tx.execute("UPDATE staff SET gone = 1, voice = NULL WHERE id = ?", [id])?;
            Ok(Outcome { note: "Removed, and the voice is forgotten".into(), ..Default::default() })
        })
    }

    /// Learns a voice from a few recordings of the same person.
    pub fn learn_voice(&mut self, id: i64, prints: &[Vec<f32>]) -> Result<Outcome> {
        if prints.len() < LESSONS || prints.iter().any(|p| p.is_empty() || p.len() != prints[0].len()) {
            return say("Please say all three sentences");
        }
        if prints.iter().enumerate().any(|(i, a)| prints[..i].iter().any(|b| alike(a, b) < SAME - 0.1)) {
            return say("These did not sound like one person. Please try again with nobody else talking");
        }
        let size = |p: &[f32]| p.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        let voice: Vec<f32> = (0..prints[0].len()).map(|i| prints.iter().map(|p| p[i] / size(p)).sum::<f32>() / prints.len() as f32).collect();
        self.act(|tx| {
            let Some(name) = tx.query_row("SELECT name FROM staff WHERE id = ? AND NOT gone", [id], |r| r.get::<_, String>(0)).optional()? else { return say("This person is no longer on the list") };
            let twin = whose(tx, &voice)?.filter(|w| w.0 != id);
            tx.execute("UPDATE staff SET voice = ? WHERE id = ?", params![serde_json::to_string(&voice).unwrap_or_default(), id])?;
            let note = match twin {
                Some((_, other)) => format!("Partner knows {name}, but {other} sounds much the same. Check the name it shows"),
                None => format!("Partner knows the voice of {name}"),
            };
            Ok(Outcome { note, ..Default::default() })
        })
    }

    /// False when there is nobody to recognise, so that no time is spent on it.
    pub fn knows_voices(&self) -> Result<bool> {
        Ok(!voices(&self.db)?.is_empty())
    }

    /// Writes down what a member of staff said. An expense also waits for a yes: here from staff, at the counter from anybody else.
    pub(crate) fn note_said(&mut self, text: &str, voice: Option<&[f32]>, spent: Option<(String, Paise)>, is_order: bool) -> Result<Option<Told>> {
        let who = match voice {
            Some(v) => whose(&self.db, v)?,
            None => None,
        };
        // "पचास रुपये वाली चाय" from a customer is an order. From staff it is money, and they are asked.
        let spent = spent.filter(|_| !is_order || who.is_some());
        if who.is_none() && spent.is_none() {
            return Ok(None); // customers are not written down
        }
        let now = Local::now().timestamp_millis();
        let state = match (&spent, &who) {
            (None, _) => "",
            (_, Some(_)) => "asked",
            (_, None) => "counter",
        };
        let (what, amount) = spent.unwrap_or_default();
        // Said twice because the first time was not answered: still one expense.
        let again = "UPDATE said SET at = ?1, staff = ?2, text = ?3, state = ?4 WHERE id = (SELECT id FROM said WHERE what = ?5 AND amount = ?6 AND state IN ('asked', 'counter') AND at > ?1 - 120000 AND ?5 <> '') RETURNING id";
        let args = params![now, who.as_ref().map(|w| w.0), text, state, what, amount];
        if let Some(id) = self.db.query_row(again, args, |r| r.get(0)).optional()? {
            return Ok(Some(Told { id, what, amount, who: who.map(|w| w.1).unwrap_or_default(), ..Default::default() }));
        }
        self.db.execute("DELETE FROM said WHERE at < ?", [now - MONTHS])?;
        self.db.execute("INSERT INTO said (at, staff, text, what, amount, state) VALUES (?, ?, ?, ?, ?, ?)", params![now, who.as_ref().map(|w| w.0), text, what, amount, state])?;
        Ok(Some(Told { id: self.db.last_insert_rowid(), what, amount, who: who.map(|w| w.1).unwrap_or_default(), ..Default::default() }))
    }

    /// Expenses that the counter must look at: a voice Partner did not know, or nobody said yes.
    pub fn told(&self) -> Result<Vec<Told>> {
        said(&self.db, "(s.state = 'counter' OR (s.state = 'asked' AND s.at < ?1))", Local::now().timestamp_millis() - PATIENCE)
    }

    /// "That is not me", or no answer: the counter decides.
    pub fn ask_counter(&mut self, id: i64, wrong_name: bool) -> Result<Outcome> {
        self.act(|tx| {
            tx.execute("UPDATE said SET state = 'counter', staff = CASE WHEN ? THEN NULL ELSE staff END WHERE id = ? AND state = 'asked'", params![wrong_name, id])?;
            Ok(Outcome::default())
        })
    }

    /// Saves the expense that Partner heard, or drops it. `staff` is who the counter says it was.
    pub fn settle_told(&mut self, id: i64, keep: bool, staff: Option<i64>) -> Result<Outcome> {
        self.act(|tx| {
            let found = tx
                .query_row("SELECT what, amount, staff FROM said WHERE id = ? AND state IN ('asked', 'counter')", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Paise>(1)?, r.get::<_, Option<i64>>(2)?)))
                .optional()?;
            let Some((what, amount, heard)) = found else { return say("This expense is already settled") };
            let staff = staff.or(heard);
            tx.execute("UPDATE said SET state = ?, staff = ? WHERE id = ?", params![if keep { "saved" } else { "dropped" }, staff, id])?;
            if !keep {
                return Ok(Outcome { note: format!("{what} not saved"), ..Default::default() });
            }
            if staff.is_none() && tx.query_row("SELECT COUNT(*) FROM staff WHERE NOT gone", [], |r| r.get::<_, i64>(0))? > 0 {
                return say("Choose who spent it");
            }
            let row = report::expense(tx, &what, amount, PayMode::Cash)?;
            tx.execute("UPDATE expenses SET staff = ? WHERE id = ?", params![staff, row])?;
            Ok(Outcome { note: format!("{what}: {} saved", rupees(amount)), ..Default::default() })
        })
    }
}

/// `filter` uses ?1. The newest first.
fn said(db: &Connection, filter: &str, value: i64) -> Result<Vec<Told>> {
    Ok(db
        .prepare_cached(&format!("SELECT s.id, s.at, s.text, s.what, s.amount, s.state, f.name FROM said s LEFT JOIN staff f ON f.id = s.staff WHERE {filter} ORDER BY s.id DESC LIMIT 200"))?
        .query_map([value], |r| {
            Ok(Told { id: r.get(0)?, time: clock_ms(r.get(1)?), text: r.get(2)?, what: r.get(3)?, amount: r.get(4)?, state: r.get(5)?, who: r.get::<_, Option<String>>(6)?.unwrap_or_default() })
        })?
        .collect::<rusqlite::Result<_>>()?)
}
