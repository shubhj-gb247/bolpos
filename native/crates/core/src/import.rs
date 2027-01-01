//! Reads the backup file of the BolPOS web app: settings, menu, recipes, stock and khata balances. Old bills stay there.
use crate::{khata, menu, say, spoken::same_sound, stock, Result, Shop};
use bolpos_types::*;
use rusqlite::params;
use serde_json::Value;
use std::collections::HashMap;

impl Shop {
    /// Replaces the menu. Customers who are already on the khata keep their balance, so a second import adds nothing twice.
    pub fn import_web(&mut self, text: &str) -> Result<Outcome> {
        let Ok(data) = serde_json::from_str::<Value>(text) else { return say("That file is not a BolPOS backup") };
        let (Some(dishes), Some(ings)) = (data["menu"].as_array(), data["ingredients"].as_array()) else { return say("That file is not a BolPOS backup") };
        if dishes.is_empty() {
            return say("There is no menu in that file");
        }
        let none = Vec::new();
        let customers = data["customers"].as_array().unwrap_or(&none);
        let s = |v: &Value| v.as_str().unwrap_or_default().trim().to_owned();
        let n = |v: &Value, times: f64| (v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.0) * times).round() as i64;
        self.act(|tx| {
            let mut set = crate::settings(tx)?;
            let web = &data["settings"];
            for (mine, theirs) in [(&mut set.name, s(&web["name"])), (&mut set.address, s(&web["address"])), (&mut set.gstin, s(&web["gstin"]))] {
                if !theirs.is_empty() {
                    *mine = theirs;
                }
            }
            if crate::is_upi_id(&s(&web["upi"])) {
                set.upi = s(&web["upi"]);
            }
            if (1..=60).contains(&n(&web["tables"], 1.0)) {
                set.tables = n(&web["tables"], 1.0);
            }
            set.prices_include_gst = web["incl"].as_bool().unwrap_or(set.prices_include_gst);
            crate::write_settings(tx, &set)?;

            // The web app's id -> (our id, thousandths of our unit in one of theirs)
            let mut ids: HashMap<String, (i64, f64)> = HashMap::new();
            for i in ings {
                let (unit, times) = match s(&i["unit"]).to_lowercase().as_str() {
                    "kg" => ("kg", 1000.0),
                    "g" | "gm" => ("kg", 1.0),
                    "l" | "litre" | "ltr" => ("L", 1000.0),
                    "ml" => ("L", 1.0),
                    _ => ("pc", 1000.0),
                };
                let mut mine = Ingredient { id: 0, name: s(&i["name"]), unit: unit.into(), stock: n(&i["stock"], times), low: n(&i["low"], times).max(0), ..Default::default() };
                if mine.name.is_empty() {
                    continue;
                }
                let had = stock::all(tx)?.into_iter().find(|o| o.name.to_lowercase() == mine.name.to_lowercase());
                let mut was = 0;
                if let Some(o) = had {
                    if o.unit == mine.unit {
                        (mine.id, was) = (o.id, o.stock);
                    } else {
                        stock::remove(tx, o.id)?; // the same name counted differently is another ingredient
                    }
                }
                let id = stock::put(tx, &mine)?;
                if mine.stock != was {
                    stock::change(tx, id, mine.stock - was, "From the web app")?;
                }
                ids.insert(s(&i["id"]), (id, times));
            }

            let mut kept = Vec::new();
            for d in dishes {
                let name = s(&d["name"]);
                let price = n(&d["price"], 100.0);
                let dish = Dish { id: menu::find(tx, &name)?.unwrap_or(0), cat: s(&d["cat"]), price, gst: n(&d["gst"], 1.0), name, ..Default::default() };
                let id = menu::put(tx, &dish).map_err(|e| crate::Error::Say(format!("“{}” in that file: {e}. Nothing was changed", dish.name)))?;
                tx.execute("UPDATE menu SET off = ? WHERE id = ?", params![d["off"].as_bool().unwrap_or(false), id])?;
                tx.execute("DELETE FROM recipe WHERE item = ?", [id])?;
                for r in d["recipe"].as_array().unwrap_or(&none) {
                    let Some((ing, times)) = ids.get(&s(&r["ing"])) else { continue };
                    let qty = n(&r["qty"], *times);
                    if qty > 0 {
                        tx.execute("INSERT INTO recipe VALUES (?1, ?2, ?3) ON CONFLICT (item, ing) DO UPDATE SET qty = qty + ?3", params![id, ing, qty])?;
                    }
                }
                kept.push((id, s(&d["aliases"])));
            }
            for (id, ..) in menu::others(tx, 0)? {
                if !kept.iter().any(|k| k.0 == id) {
                    menu::remove(tx, id)?;
                }
            }
            // Other names, after every dish has its own. One that would confuse two dishes is left out.
            for (id, aliases) in &kept {
                let taken = menu::others(tx, *id)?;
                let mine: String = tx.query_row("SELECT aliases FROM menu WHERE id = ?", [id], |r| r.get(0))?;
                let mut all: Vec<&str> = Vec::new();
                for a in mine.split(',').chain(aliases.split(',')).map(str::trim).filter(|a| !a.is_empty()) {
                    let clash = taken.iter().any(|(_, name, theirs)| same_sound(a, name) || theirs.split(',').any(|t| same_sound(a, t)));
                    if !clash && !all.contains(&a) {
                        all.push(a);
                    }
                }
                tx.execute("UPDATE menu SET aliases = ? WHERE id = ?", params![all.join(", "), id])?;
            }
            // Sample ingredients that nothing uses any more only clutter the stock list.
            let unused = "SELECT id FROM ingredients WHERE NOT gone AND NOT EXISTS (SELECT 1 FROM recipe r JOIN menu m ON m.id = r.item WHERE r.ing = ingredients.id AND NOT m.gone)";
            for id in tx.prepare(unused)?.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()? {
                if !ids.values().any(|i| i.0 == id) {
                    stock::remove(tx, id)?;
                }
            }

            let mut people = 0;
            for c in customers {
                let who = Who { name: s(&c["name"]), phone: s(&c["phone"]) };
                // A half-typed number in the web app must not stop the whole import.
                let phone = if who.phone.chars().filter(char::is_ascii_digit).count() >= 10 { who.phone } else { String::new() };
                if who.name.is_empty() {
                    continue;
                }
                let (id, new) = khata::find_or_add(tx, &Who { name: who.name, phone })?;
                let owes = n(&c["balance"], 100.0);
                if new {
                    people += 1;
                    if owes != 0 {
                        khata::note(tx, id, owes, None, "", "From the web app")?;
                    }
                }
            }
            Ok(Outcome { note: format!("Brought in {} dishes, {} ingredients and {people} khata customers", kept.len(), ids.len()), ..Default::default() })
        })
    }
}
