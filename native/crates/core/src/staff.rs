//! The people who work here, and telling them apart by voice.
use crate::{bills::day, clock_ms, duty, people, report, say, Result, Shop};
use bolpos_types::*;
use rusqlite::{params, Connection, OptionalExtension};

/// How alike two voices must be (1 is the same). Measured with 65 Hindi speakers, 6 of them as staff:
/// about 96 of 100 sentences get the right name, and 6 of 100 from strangers get a name. So the name is always shown.
const SAME: f32 = 0.52;
/// Recordings used to learn one voice.
const LESSONS: usize = 3;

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
pub(crate) fn whose(db: &Connection, voice: &[f32]) -> Result<Option<(i64, String)>> {
    let best = voices(db)?.into_iter().map(|(id, name, v)| (alike(&v, voice), id, name)).max_by(|a, b| a.0.total_cmp(&b.0));
    Ok(best.filter(|b| b.0 >= SAME).map(|b| (b.1, b.2)))
}

pub(crate) fn job(saved: &str) -> Job {
    Job::ALL.into_iter().find(|j| j.label() == saved).unwrap_or_default()
}

pub(crate) fn list(db: &Connection) -> Result<Vec<Staff>> {
    Ok(db
        .prepare_cached("SELECT id, name, voice IS NOT NULL, pin IS NOT NULL, pages, job, duty FROM staff WHERE NOT gone ORDER BY name COLLATE NOCASE")?
        .query_map([], |r| {
            let job = job(&r.get::<_, String>(5)?);
            let pages = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_else(|_| job.pages());
            Ok(Staff { id: r.get(0)?, name: r.get(1)?, known: r.get(2)?, pin: r.get(3)?, job, pages, week: duty::week(&r.get::<_, String>(6)?) })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

impl Shop {
    pub fn staff(&self) -> Result<StaffBook> {
        Ok(StaffBook { staff: list(&self.db)?, said: said(&self.db, "s.at >= ?1", day(0).from)? })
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

    /// The voice print is deleted, and their phone stops. What the person told Partner stays, with the name.
    pub fn remove_staff(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            tx.execute("UPDATE staff SET gone = 1, voice = NULL, pin = NULL WHERE id = ?", [id])?;
            tx.execute("DELETE FROM devices WHERE staff = ?", [id])?;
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
                Some((_, other)) => format!("BolPOS knows {name}, but {other} sounds much the same. Check the name it shows"),
                None => format!("BolPOS knows the voice of {name}"),
            };
            Ok(Outcome { note, ..Default::default() })
        })
    }

    /// False when there is nobody to recognise, so that no time is spent on it.
    pub fn knows_voices(&self) -> Result<bool> {
        Ok(!voices(&self.db)?.is_empty())
    }

    /// Expenses told to Partner before 0.11.0, which nobody has settled yet.
    pub fn told(&self) -> Result<Vec<Told>> {
        said(&self.db, "s.state IN ('asked', 'counter') AND s.at > ?1", 0)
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
pub(crate) fn said(db: &Connection, filter: &str, value: i64) -> Result<Vec<Told>> {
    Ok(db
        .prepare_cached(&format!("SELECT s.id, s.at, s.text, s.what, s.amount, s.state, COALESCE(f.name, {}), EXISTS (SELECT 1 FROM photos WHERE said = s.id) FROM said s LEFT JOIN staff f ON f.id = s.staff WHERE {filter} ORDER BY s.id DESC LIMIT 200", people::name("s.doer")))?
        .query_map([value], |r| {
            Ok(Told { id: r.get(0)?, time: clock_ms(r.get(1)?), text: r.get(2)?, what: r.get(3)?, amount: r.get(4)?, state: r.get(5)?, who: r.get::<_, Option<String>>(6)?.unwrap_or_default(), photo: r.get(7)? })
        })?
        .collect::<rusqlite::Result<_>>()?)
}
