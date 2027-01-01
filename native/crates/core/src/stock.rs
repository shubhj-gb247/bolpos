//! Counting stock by hand. Bills take it out by recipe on their own.
use crate::{clock_ms, people, say, Result, Shop};
use bolpos_types::*;
use chrono::{Local, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension};

impl Shop {
    pub fn stock(&self) -> Result<Vec<Ingredient>> {
        all(&self.db)
    }

    /// What happened to one ingredient, the newest first, and who did it. 0 is all of them, without what the bills used.
    pub fn stock_log(&self, id: i64) -> Result<Vec<Moved>> {
        Ok(self
            .db
            .prepare(&format!("SELECT s.at, i.name, s.why, s.qty, i.unit, {} FROM stock_moves s JOIN ingredients i ON i.id = s.ing WHERE CASE ?1 WHEN 0 THEN s.why NOT LIKE 'Bill %' ELSE s.ing = ?1 END ORDER BY s.id DESC LIMIT 100", people::name("s.doer")))?
            .query_map([id], |r| Ok(Moved { time: clock_ms(r.get(0)?), name: r.get(1)?, why: r.get(2)?, qty: r.get(3)?, unit: r.get(4)?, who: r.get(5)? }))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn move_stock(&mut self, id: i64, kind: StockMove, qty: i64) -> Result<Outcome> {
        self.move_dated(id, kind, qty, 0, "")
    }

    /// `price` is for all of it and only counts when it came in. `expires` is YYYY-MM-DD or empty, also for a batch made here.
    pub fn move_dated(&mut self, id: i64, kind: StockMove, qty: i64, price: Paise, expires: &str) -> Result<Outcome> {
        self.act(|tx| {
            let i = one(tx, id)?;
            if qty < 0 || (qty == 0 && kind != StockMove::Counted) {
                return say("The amount must be more than 0");
            }
            match kind {
                StockMove::Received => receive(tx, id, qty, price, expires)?,
                StockMove::Wasted | StockMove::Used => change(tx, id, -qty, kind.label())?,
                StockMove::Counted => change(tx, id, qty - i.stock, kind.label())?,
                StockMove::Made => make(tx, &i, qty, expires)?,
            }
            Ok(Outcome { note: format!("{}: now {} {}", i.name, plain(one(tx, id)?.stock, 3), i.unit), ..Default::default() })
        })
    }

    /// The whole shelf at once: (ingredient, what is really there).
    pub fn count_stock(&mut self, counted: &[(i64, i64)]) -> Result<Outcome> {
        self.act(|tx| {
            if counted.is_empty() {
                return say("Type at least one count");
            }
            let mut wrong = 0;
            for (id, qty) in counted {
                let by = qty - one(tx, *id)?.stock;
                if *qty < 0 {
                    return say("A count cannot be below 0");
                }
                change(tx, *id, by, StockMove::Counted.label())?;
                wrong += (by != 0) as i64;
            }
            let note = if wrong == 0 { format!("{} counted, all as expected", counted.len()) } else { format!("{} counted, {wrong} different. See Report", counted.len()) };
            Ok(Outcome { note, ..Default::default() })
        })
    }

    /// Throws away what is left of one batch.
    pub fn waste_batch(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            let Some((ing, left)) = tx.query_row("SELECT ing, left FROM batches WHERE id = ?", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).optional()? else {
                return say("That batch is already used up");
            };
            tx.execute("DELETE FROM batches WHERE id = ?", [id])?;
            shift(tx, ing, -left, StockMove::Wasted.label())?;
            let i = one(tx, ing)?;
            Ok(Outcome { note: format!("{} {} of {} noted as wasted", plain(left, 3), i.unit, i.name), ..Default::default() })
        })
    }

    /// Adds an ingredient (id 0) with its first stock, or changes everything but the unit and the stock of one.
    pub fn save_ingredient(&mut self, i: Ingredient) -> Result<Outcome> {
        self.act(|tx| {
            let id = put(tx, &i)?;
            if i.cost < 0 || i.makes < 0 {
                return say("An amount cannot be below 0");
            }
            if i.makes > 0 && i.parts.is_empty() {
                return say("Add what it is made from");
            }
            tx.execute("UPDATE ingredients SET cost = ?, vendor = ?, makes = ?, aliases = ? WHERE id = ?", params![i.cost, i.vendor, i.makes, i.aliases.trim(), id])?;
            tx.execute("DELETE FROM prep WHERE made = ?", [id])?;
            if i.makes > 0 {
                for (ing, qty) in &i.parts {
                    if *qty <= 0 {
                        return say("Every ingredient needs an amount above 0");
                    }
                    tx.execute("INSERT INTO prep VALUES (?1, ?2, ?3) ON CONFLICT (made, ing) DO UPDATE SET qty = qty + ?3", [id, *ing, *qty])?;
                }
                let circle = "WITH RECURSIVE inside(ing) AS (SELECT ing FROM prep WHERE made = ?1 UNION SELECT p.ing FROM prep p JOIN inside ON p.made = inside.ing) SELECT 1 FROM inside WHERE ing = ?1";
                if tx.query_row(circle, [id], |_| Ok(())).optional()?.is_some() {
                    return say(format!("{} cannot be made from itself", i.name.trim()));
                }
            }
            if i.id == 0 && i.stock != 0 {
                change(tx, id, i.stock, "First stock")?;
            }
            Ok(Outcome { note: format!("{} saved", i.name.trim()), ..Default::default() })
        })
    }

    pub fn remove_ingredient(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            if let Some(dish) = tx.query_row("SELECT m.name FROM recipe r JOIN menu m ON m.id = r.item WHERE r.ing = ? AND NOT m.gone", [id], |r| r.get::<_, String>(0)).optional()? {
                return say(format!("{dish} uses this. Take it out of that recipe first"));
            }
            if let Some(made) = tx.query_row("SELECT i.name FROM prep p JOIN ingredients i ON i.id = p.made WHERE p.ing = ? AND NOT i.gone", [id], |r| r.get::<_, String>(0)).optional()? {
                return say(format!("{made} is made from this. Change that first"));
            }
            remove(tx, id)?;
            Ok(Outcome { note: "Ingredient removed".into(), ..Default::default() })
        })
    }
}

pub(crate) fn all(db: &Connection) -> Result<Vec<Ingredient>> {
    let mut all = db
        .prepare("SELECT id, name, unit, stock, low, cost, vendor, makes, aliases FROM ingredients WHERE NOT gone ORDER BY name COLLATE NOCASE")?
        .query_map([], |r| {
            Ok(Ingredient { id: r.get(0)?, name: r.get(1)?, unit: r.get(2)?, stock: r.get(3)?, low: r.get(4)?, cost: r.get(5)?, vendor: r.get(6)?, makes: r.get(7)?, aliases: r.get(8)?, ..Default::default() })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let today = Local::now().date_naive();
    let mut batches = db.prepare("SELECT id, left, expires FROM batches WHERE ing = ? ORDER BY expires, id")?;
    let mut parts = db.prepare("SELECT ing, qty FROM prep WHERE made = ? ORDER BY rowid")?;
    for i in &mut all {
        i.batches = batches
            .query_map([i.id], |r| {
                let day = r.get::<_, String>(2)?.parse::<NaiveDate>().unwrap_or(today);
                Ok(Batch { id: r.get(0)?, left: r.get(1)?, expires: day.format("%-d %b").to_string(), days: (day - today).num_days() })
            })?
            .collect::<rusqlite::Result<_>>()?;
        i.parts = parts.query_map([i.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    }
    Ok(all)
}

pub(crate) fn one(db: &Connection, id: i64) -> Result<Ingredient> {
    match all(db)?.into_iter().find(|i| i.id == id) {
        Some(i) => Ok(i),
        None => say("That ingredient was not found"),
    }
}

/// `cost` is for a whole unit and `qty` in thousandths.
pub(crate) fn value(qty: i64, cost: Paise) -> Paise {
    (qty as i128 * cost as i128 / 1000) as Paise
}

/// Stock that came in. The price sets what the ingredient costs from now on.
pub(crate) fn receive(db: &Connection, id: i64, qty: i64, price: Paise, expires: &str) -> Result<()> {
    one(db, id)?;
    if qty <= 0 || price < 0 {
        return say("The amount must be more than 0");
    }
    change(db, id, qty, StockMove::Received.label())?;
    if price > 0 {
        db.execute("UPDATE ingredients SET cost = ? WHERE id = ?", [(price as i128 * 1000 / qty as i128) as i64, id])?;
    }
    date(db, id, qty, expires)
}

/// Makes a prep item: its parts go out of stock and it comes in.
fn make(db: &Connection, i: &Ingredient, qty: i64, expires: &str) -> Result<()> {
    if i.makes <= 0 {
        return say(format!("{} has no recipe yet. Add it with Edit", i.name));
    }
    let (mut cost, mut known) = (0, true);
    for (ing, part) in &i.parts {
        let p = one(db, *ing)?;
        let need = (*part as i128 * qty as i128 / i.makes as i128) as i64;
        if need > p.stock {
            return say(format!("Not enough {}: this needs {} {}, and {} is there", p.name, plain(need, 3), p.unit, plain(p.stock.max(0), 3)));
        }
        change(db, *ing, -need, &format!("Used for {}", i.name))?;
        cost += value(need, p.cost);
        known &= p.cost > 0;
    }
    change(db, i.id, qty, StockMove::Made.label())?;
    if known {
        db.execute("UPDATE ingredients SET cost = ? WHERE id = ?", [(cost as i128 * 1000 / qty as i128) as i64, i.id])?;
    }
    date(db, i.id, qty, expires)
}

fn date(db: &Connection, ing: i64, qty: i64, expires: &str) -> Result<()> {
    if expires.is_empty() {
        return Ok(());
    }
    let Ok(day) = expires.parse::<NaiveDate>() else { return say("That expiry date is not a date") };
    db.execute("INSERT INTO batches (ing, left, expires) VALUES (?, ?, ?)", params![ing, qty, day.to_string()])?;
    fit(db, ing)
}

/// Takes from the batch that expires first.
fn take(db: &Connection, ing: i64, mut qty: i64) -> Result<()> {
    let batches = db.prepare_cached("SELECT id, left FROM batches WHERE ing = ? ORDER BY expires, id")?.query_map([ing], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(i64, i64)>>>()?;
    for (id, left) in batches {
        if qty <= 0 {
            break;
        }
        if left <= qty {
            db.execute("DELETE FROM batches WHERE id = ?", [id])?;
        } else {
            db.execute("UPDATE batches SET left = left - ? WHERE id = ?", [qty, id])?;
        }
        qty -= left;
    }
    Ok(())
}

/// Batches can never hold more than the stock, such as after stock had gone below 0.
fn fit(db: &Connection, ing: i64) -> Result<()> {
    let over: i64 = db.query_row("SELECT COALESCE((SELECT SUM(left) FROM batches WHERE ing = ?1), 0) - MAX(stock, 0) FROM ingredients WHERE id = ?1", [ing], |r| r.get(0))?;
    take(db, ing, over)
}

/// What is left of each ingredient after the plates on open bills: (id, name, left).
/// One that nobody has ever counted is left out, so a new recipe does not stop its dish.
pub(crate) fn left(db: &Connection) -> Result<Vec<(i64, String, i64)>> {
    Ok(db
        .prepare_cached(
            "SELECT i.id, i.name, i.stock - COALESCE((SELECT SUM(r.qty * l.qty) FROM recipe r JOIN lines l ON l.item = r.item JOIN orders o ON o.id = l.order_id WHERE r.ing = i.id AND o.bill_no IS NULL), 0)
             FROM ingredients i WHERE i.low > 0 OR i.stock > 0 OR EXISTS (SELECT 1 FROM stock_moves s WHERE s.ing = i.id AND s.why NOT LIKE 'Bill %')",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Saves name, unit (only for a new one) and warning level. 0 means no warning.
pub(crate) fn put(db: &Connection, i: &Ingredient) -> Result<i64> {
    let name = i.name.trim();
    if name.is_empty() {
        return say("Please enter the ingredient's name");
    }
    if !["kg", "L", "pc"].contains(&i.unit.as_str()) {
        return say("An ingredient is counted in kg, L or pc");
    }
    if i.low < 0 {
        return say("The warning level cannot be below 0");
    }
    if let Some(other) = all(db)?.iter().find(|o| o.id != i.id && o.name.to_lowercase() == name.to_lowercase()) {
        return say(format!("{} is already in the list", other.name));
    }
    if i.id == 0 {
        db.execute("INSERT INTO ingredients (name, unit, stock, low) VALUES (?, ?, 0, ?)", params![name, i.unit, i.low])?;
        return Ok(db.last_insert_rowid());
    }
    db.execute("UPDATE ingredients SET name = ?, low = ? WHERE id = ?", params![name, i.low, i.id])?;
    Ok(i.id)
}

pub(crate) fn change(db: &Connection, id: i64, by: i64, why: &str) -> Result<()> {
    shift(db, id, by, why)?;
    take(db, id, -by)
}

fn shift(db: &Connection, id: i64, by: i64, why: &str) -> Result<()> {
    db.execute("UPDATE ingredients SET stock = stock + ? WHERE id = ?", [by, id])?;
    db.execute("INSERT INTO stock_moves (ing, qty, why, at) VALUES (?, ?, ?, ?)", params![id, by, why, Local::now().timestamp_millis()])?;
    Ok(())
}

pub(crate) fn remove(db: &Connection, id: i64) -> Result<()> {
    db.execute("UPDATE ingredients SET gone = 1, name = name || ' (removed ' || id || ')' WHERE id = ? AND NOT gone", [id])?;
    Ok(())
}
