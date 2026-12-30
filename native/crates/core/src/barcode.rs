//! Barcodes: a scanner types the number and presses Enter.
use crate::{say, stock, Result, Shop};
use bolpos_types::*;
use rusqlite::{params, Connection, OptionalExtension};

/// Shop barcodes have 8 to 14 digits. No table or quantity is that long.
pub(crate) fn is_code(text: &str) -> bool {
    (8..=14).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// The dish with this barcode.
pub(crate) fn dish(db: &Connection, code: &str) -> Result<Option<(i64, String)>> {
    Ok(db
        .query_row("SELECT m.id, m.name FROM dish_codes c JOIN menu m ON m.id = c.item WHERE c.code = ? AND NOT m.gone", [code], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?)
}

/// Sets or clears the barcode of a dish.
pub(crate) fn set_dish(db: &Connection, item: i64, code: &str) -> Result<()> {
    let code = code.trim();
    db.execute("DELETE FROM dish_codes WHERE item = ?", [item])?;
    if code.is_empty() {
        return Ok(());
    }
    if !is_code(code) {
        return say("A barcode has 8 to 14 digits");
    }
    if let Some((_, name)) = dish(db, code)? {
        return say(format!("That barcode already belongs to {name}"));
    }
    db.execute("INSERT OR REPLACE INTO dish_codes VALUES (?, ?)", params![code, item])?;
    Ok(())
}

impl Shop {
    /// What a pack with this barcode adds to stock. None when it was never scanned before.
    pub fn pack(&self, code: &str) -> Result<Option<Pack>> {
        let found = self
            .db
            .query_row("SELECT i.id, i.name, i.unit, c.qty FROM pack_codes c JOIN ingredients i ON i.id = c.ing WHERE c.code = ? AND NOT i.gone", [code.trim()], |r| {
                Ok(Pack { ing: r.get(0)?, name: r.get(1)?, unit: r.get(2)?, qty: r.get(3)? })
            })
            .optional()?;
        Ok(found)
    }

    /// Remembers what is in a pack, and adds this one to stock.
    pub fn link_pack(&mut self, code: &str, ing: i64, qty: i64, expires: &str) -> Result<Outcome> {
        let code = code.trim().to_owned();
        if code.is_empty() || qty <= 0 {
            return say("Type how much is in one pack");
        }
        self.act(|tx| {
            tx.execute("INSERT OR REPLACE INTO pack_codes VALUES (?, ?, ?)", params![code, ing, qty])?;
            came(tx, ing, qty, expires)
        })
    }

    /// One more pack came in.
    pub fn scan_pack(&mut self, code: &str, expires: &str) -> Result<Outcome> {
        let Some(p) = self.pack(code)? else { return say("This barcode is new") };
        self.act(|tx| came(tx, p.ing, p.qty, expires))
    }
}

fn came(db: &Connection, ing: i64, qty: i64, expires: &str) -> Result<Outcome> {
    stock::receive(db, ing, qty, 0, expires)?;
    let i = stock::one(db, ing)?;
    Ok(Outcome { note: format!("Added {} {} of {}. Now {} {}", plain(qty, 3), i.unit, i.name, plain(i.stock, 3), i.unit), ..Default::default() })
}
