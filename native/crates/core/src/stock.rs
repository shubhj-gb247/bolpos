//! Counting stock by hand. Bills take it out by recipe on their own.
use crate::{say, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

impl Shop {
    pub fn stock(&self) -> Result<Vec<Ingredient>> {
        all(&self.db)
    }

    pub fn move_stock(&mut self, id: i64, kind: StockMove, qty: i64) -> Result<Outcome> {
        self.act(|tx| {
            let Some(i) = all(tx)?.into_iter().find(|i| i.id == id) else { return say("That ingredient was not found") };
            if qty < 0 || (qty == 0 && kind != StockMove::Counted) {
                return say("The amount must be more than 0");
            }
            let by = match kind {
                StockMove::Received => qty,
                StockMove::Wasted => -qty,
                StockMove::Counted => qty - i.stock,
            };
            change(tx, id, by, kind.label())?;
            Ok(Outcome { note: format!("{}: now {} {}", i.name, plain(i.stock + by, 3), i.unit), ..Default::default() })
        })
    }

    /// Adds an ingredient (id 0) with its first stock, or changes the name and the warning level of one.
    pub fn save_ingredient(&mut self, i: Ingredient) -> Result<Outcome> {
        self.act(|tx| {
            let id = put(tx, &i)?;
            if i.id == 0 && i.stock != 0 {
                change(tx, id, i.stock, StockMove::Counted.label())?;
            }
            Ok(Outcome { note: format!("{} saved", i.name.trim()), ..Default::default() })
        })
    }

    pub fn remove_ingredient(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            if let Some(dish) = tx.query_row("SELECT m.name FROM recipe r JOIN menu m ON m.id = r.item WHERE r.ing = ? AND NOT m.gone", [id], |r| r.get::<_, String>(0)).optional()? {
                return say(format!("{dish} uses this. Take it out of that recipe first"));
            }
            remove(tx, id)?;
            Ok(Outcome { note: "Ingredient removed".into(), ..Default::default() })
        })
    }
}

pub(crate) fn all(db: &Connection) -> Result<Vec<Ingredient>> {
    Ok(db
        .prepare("SELECT id, name, unit, stock, low FROM ingredients WHERE NOT gone ORDER BY name COLLATE NOCASE")?
        .query_map([], |r| Ok(Ingredient { id: r.get(0)?, name: r.get(1)?, unit: r.get(2)?, stock: r.get(3)?, low: r.get(4)? }))?
        .collect::<rusqlite::Result<_>>()?)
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
    db.execute("UPDATE ingredients SET stock = stock + ? WHERE id = ?", [by, id])?;
    db.execute("INSERT INTO stock_moves (ing, qty, why, at) VALUES (?, ?, ?, ?)", params![id, by, why, Local::now().timestamp_millis()])?;
    Ok(())
}

pub(crate) fn remove(db: &Connection, id: i64) -> Result<()> {
    db.execute("UPDATE ingredients SET gone = 1, name = name || ' (removed ' || id || ')' WHERE id = ? AND NOT gone", [id])?;
    Ok(())
}
