//! Changing the menu: dishes, recipes, ingredients and pasting a whole list.
use crate::{command::words, say, spoken::same_sound, Result, Shop};
use bolpos_types::*;
use rusqlite::{params, Connection, OptionalExtension};

impl Shop {
    pub fn menu_book(&self) -> Result<MenuBook> {
        let mut recipes = self.db.prepare("SELECT ing, qty FROM recipe WHERE item = ? ORDER BY rowid")?;
        let mut dishes = self
            .db
            .prepare("SELECT id, name, cat, price, gst, aliases, off FROM menu WHERE NOT gone ORDER BY id")?
            .query_map([], |r| {
                Ok(Dish { id: r.get(0)?, name: r.get(1)?, cat: r.get(2)?, price: r.get(3)?, gst: r.get(4)?, aliases: r.get(5)?, off: r.get(6)?, recipe: vec![] })
            })?
            .collect::<rusqlite::Result<Vec<Dish>>>()?;
        for d in &mut dishes {
            d.recipe = recipes.query_map([d.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        }
        let ingredients = self
            .db
            .prepare("SELECT id, name, unit FROM ingredients ORDER BY name")?
            .query_map([], |r| Ok(Ingredient { id: r.get(0)?, name: r.get(1)?, unit: r.get(2)? }))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(MenuBook { dishes, ingredients })
    }

    /// Adds a dish (id 0) or changes one. Open bills keep the name and price they already have.
    pub fn save_dish(&mut self, d: Dish) -> Result<Outcome> {
        self.act(|tx| {
            let id = put(tx, &d)?;
            let aliases: Vec<&str> = d.aliases.split(',').map(str::trim).filter(|a| !words(a).is_empty()).collect();
            for (_, name, theirs) in others(tx, id)? {
                for a in &aliases {
                    if same_sound(a, &name) || theirs.split(',').any(|t| same_sound(a, t)) {
                        return say(format!("“{a}” already means {name}"));
                    }
                }
            }
            tx.execute("UPDATE menu SET aliases = ?, off = ? WHERE id = ?", params![aliases.join(", "), d.off, id])?;
            tx.execute("DELETE FROM recipe WHERE item = ?", [id])?;
            for (ing, qty) in &d.recipe {
                if *qty <= 0 {
                    return say("Every ingredient needs an amount above 0");
                }
                tx.execute("INSERT INTO recipe VALUES (?1, ?2, ?3) ON CONFLICT (item, ing) DO UPDATE SET qty = qty + ?3", params![id, ing, qty])?;
            }
            Ok(Outcome { note: format!("{} saved", d.name.trim()), ..Default::default() })
        })
    }

    pub fn remove_dish(&mut self, id: i64) -> Result<Outcome> {
        self.act(|tx| {
            let Some(name) = tx.query_row("SELECT name FROM menu WHERE id = ? AND NOT gone", [id], |r| r.get::<_, String>(0)).optional()? else {
                return say("That item is no longer on the menu");
            };
            remove(tx, id)?;
            Ok(Outcome { note: format!("{name} removed from the menu"), ..Default::default() })
        })
    }

    pub fn add_ingredient(&mut self, name: &str, unit: &str) -> Result<Ingredient> {
        let name = name.trim();
        if name.is_empty() {
            return say("Please enter the ingredient's name");
        }
        if !["kg", "L", "pc"].contains(&unit) {
            return say("An ingredient is counted in kg, L or pc");
        }
        let all = self.menu_book()?.ingredients;
        if let Some(i) = all.iter().find(|i| i.name.to_lowercase() == name.to_lowercase()) {
            return say(format!("{} is already in the list", i.name));
        }
        // Low 0 means "do not warn", because nobody has counted this one yet.
        self.db.execute("INSERT INTO ingredients (name, unit, stock, low) VALUES (?, ?, 0, 0)", [name, unit])?;
        Ok(Ingredient { id: self.db.last_insert_rowid(), name: name.into(), unit: unit.into() })
    }

    /// One dish per line: name, price, category, GST %. Tabs work too, so a copy from Excel can be pasted.
    /// A dish with the same name is updated. With `replace`, dishes that are not in the list are removed.
    pub fn paste_menu(&mut self, text: &str, replace: bool) -> Result<Outcome> {
        self.act(|tx| {
            let (mut added, mut kept) = (0, Vec::new());
            for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
                let f: Vec<&str> = line.split(if line.contains('\t') { '\t' } else { ',' }).map(|s| s.trim().trim_matches('"')).collect();
                let cell = |i: usize| f.get(i).copied().filter(|s| !s.is_empty());
                let Some(price) = cell(1).and_then(|p| fixed(p, 2)) else {
                    if n == 0 && !line.contains(|c: char| c.is_numeric()) {
                        continue; // the headings
                    }
                    return say(format!("Line {}: “{}” needs a price after the name. Nothing was changed", n + 1, line.trim()));
                };
                let name = f[0];
                let old = find(tx, name)?;
                let mut d = match old {
                    Some(id) => tx.query_row("SELECT cat, gst FROM menu WHERE id = ?", [id], |r| Ok(Dish { id, cat: r.get(0)?, gst: r.get(1)?, ..Default::default() }))?,
                    None => Dish { cat: "Other".into(), gst: 5, ..Default::default() },
                };
                d.name = name.into();
                d.price = price;
                if let Some(c) = cell(2) {
                    d.cat = c.into();
                }
                if let Some(g) = cell(3) {
                    d.gst = match fixed(g.trim_end_matches('%'), 0) {
                        Some(g) => g,
                        None => return say(format!("Line {}: “{g}” is not a GST rate. Nothing was changed", n + 1)),
                    };
                }
                let id = put(tx, &d).map_err(|e| crate::Error::Say(format!("Line {}: {e}. Nothing was changed", n + 1)))?;
                added += old.is_none() as i64;
                kept.push(id);
            }
            if kept.is_empty() {
                return say("Paste one dish per line, such as: Masala Dosa, 90, South Indian, 5");
            }
            let mut note = format!("{added} new dishes, {} updated", kept.len() as i64 - added);
            if replace {
                let gone: Vec<i64> = others(tx, 0)?.into_iter().map(|o| o.0).filter(|id| !kept.contains(id)).collect();
                for id in &gone {
                    remove(tx, *id)?;
                }
                note += &format!(", {} removed", gone.len());
            }
            Ok(Outcome { note, ..Default::default() })
        })
    }
}

/// (id, name, aliases) of every dish on the menu but this one.
fn others(db: &Connection, id: i64) -> Result<Vec<(i64, String, String)>> {
    Ok(db
        .prepare("SELECT id, name, aliases FROM menu WHERE NOT gone AND id <> ? ORDER BY id")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

fn find(db: &Connection, name: &str) -> Result<Option<i64>> {
    Ok(others(db, 0)?.into_iter().find(|o| words(&o.1) == words(name)).map(|o| o.0))
}

/// Saves name, category, price and GST.
fn put(db: &Connection, d: &Dish) -> Result<i64> {
    let (name, cat) = (d.name.trim(), d.cat.trim());
    if words(name).is_empty() {
        return say("Please enter the dish's name");
    }
    if !(0..=10_000_000).contains(&d.price) {
        return say("The price must be between ₹0 and ₹1,00,000");
    }
    if !(0..=40).contains(&d.gst) {
        return say("GST must be between 0% and 40%");
    }
    if find(db, name)?.is_some_and(|id| id != d.id) {
        return say(format!("{name} is already on the menu"));
    }
    let cat = if cat.is_empty() { "Other" } else { cat };
    let id = if d.id == 0 {
        db.execute("INSERT INTO menu (name, cat, price, gst) VALUES (?, ?, ?, ?)", params![name, cat, d.price, d.gst])?;
        db.last_insert_rowid()
    } else {
        if db.execute("UPDATE menu SET name = ?, cat = ?, price = ?, gst = ? WHERE id = ? AND NOT gone", params![name, cat, d.price, d.gst, d.id])? == 0 {
            return say("That item is no longer on the menu");
        }
        d.id
    };
    // A dish's own name wins over another dish's short name: a new "Chai" takes "chai" from Masala Chai.
    for (other, _, aliases) in others(db, id)? {
        let left: Vec<&str> = aliases.split(',').map(str::trim).filter(|a| !same_sound(a, name)).collect();
        if left.len() < aliases.split(',').count() {
            db.execute("UPDATE menu SET aliases = ? WHERE id = ?", params![left.join(", "), other])?;
        }
    }
    Ok(id)
}

/// Old and open bills keep their own copy of the name. The row is renamed so the name can be used again.
fn remove(db: &Connection, id: i64) -> Result<()> {
    db.execute("UPDATE menu SET gone = 1, name = name || ' (removed ' || id || ')' WHERE id = ?", [id])?;
    Ok(())
}
