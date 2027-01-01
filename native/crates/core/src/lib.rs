//! BolPOS core: the shop's rules and its SQLite database. No screen code lives here.
mod asked;
mod barcode;
mod bills;
mod buy;
mod command;
mod devices;
mod dishes;
mod dispatch;
mod duty;
mod guest;
mod import;
mod khata;
mod kitchen;
mod menu;
mod money;
mod moved;
mod note;
mod partner;
mod people;
mod screens;
mod report;
mod seed;
mod spent;
mod staff;
mod shift;
mod spoken;
mod stock;

pub use devices::{may, Known};
pub use guest::{guest_sorry, Page};
pub use spoken::after_partner;

use bolpos_types::*;
use chrono::{DateTime, Local, TimeZone};
use command::{Place, Spoken};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::{fmt, path::Path};

#[derive(Debug)]
pub enum Error {
    /// Something the person can fix. Safe to show as it is.
    Say(String),
    Db(rusqlite::Error),
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Say(s) => f.write_str(s),
            Error::Db(e) => write!(f, "Could not save: {e}"),
        }
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;
fn say<T>(s: impl Into<String>) -> Result<T> {
    Err(Error::Say(s.into()))
}

pub struct Shop {
    db: Connection,
    /// Who is working now, see people.rs.
    who: i64,
    wrong: people::Wrong,
}

impl Shop {
    pub fn open(path: &Path) -> Result<Shop> {
        Self::ready(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Shop> {
        Self::ready(Connection::open_in_memory()?)
    }

    fn ready(mut db: Connection) -> Result<Shop> {
        // FULL: a paid bill survives a power cut.
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 3000;")?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 15 {
            return say("This data was saved by a newer BolPOS. Please update the app.");
        }
        let tx = db.transaction()?;
        match version {
            0 => {
                tx.execute_batch(include_str!("schema.sql"))?;
                write_settings(
                    &tx,
                    &Settings { name: "Chai & Bites Cafe".into(), address: "Shop 4, Main Road".into(), tables: 6, ..Default::default() },
                )?;
                seed::fill(&tx)?;
            }
            // Names people say, for shops made before voice orders.
            1 => tx.execute_batch(
                "UPDATE menu SET aliases = aliases || ', चा' WHERE name = 'Masala Chai';
                 UPDATE menu SET aliases = aliases || ', ठंडा' WHERE name = 'Cold Drink';",
            )?,
            _ => {}
        }
        if version < 3 {
            tx.execute_batch(include_str!("v3.sql"))?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("v4.sql"))?;
        }
        if version < 5 {
            tx.execute_batch(include_str!("v5.sql"))?;
            tx.execute_batch("PRAGMA user_version = 5")?;
        }
        if version < 6 {
            tx.execute_batch(include_str!("v6.sql"))?;
            tx.execute_batch("PRAGMA user_version = 6")?;
        }
        if version < 7 {
            tx.execute_batch(include_str!("v7.sql"))?;
            tx.execute_batch("PRAGMA user_version = 7")?;
        }
        if version < 8 {
            tx.execute_batch(include_str!("v8.sql"))?;
            tx.execute_batch("PRAGMA user_version = 8")?;
        }
        if version < 9 {
            tx.execute_batch(include_str!("v9.sql"))?;
            tx.execute_batch("PRAGMA user_version = 9")?;
        }
        if version < 10 {
            tx.execute_batch(include_str!("v10.sql"))?;
            tx.execute_batch("PRAGMA user_version = 10")?;
        }
        if version < 11 {
            tx.execute_batch(include_str!("v11.sql"))?;
            tx.execute_batch("PRAGMA user_version = 11")?;
        }
        if version < 12 {
            tx.execute_batch(include_str!("v12.sql"))?;
            tx.execute_batch("PRAGMA user_version = 12")?;
        }
        if version < 13 {
            tx.execute_batch(include_str!("v13.sql"))?;
            tx.execute_batch("PRAGMA user_version = 13")?;
        }
        if version < 14 {
            tx.execute_batch(include_str!("v14.sql"))?;
            tx.execute_batch("PRAGMA user_version = 14")?;
        }
        if version < 15 {
            tx.execute_batch(include_str!("v15.sql"))?;
            tx.execute_batch("PRAGMA user_version = 15")?;
        }
        tx.commit()?;
        people::watch(&db)?;
        Ok(Shop { db, who: 0, wrong: None })
    }

    pub fn state(&self) -> Result<State> {
        state(&self.db)
    }

    /// Grows with every saved change, so a screen can see that something changed.
    pub fn changes(&self) -> u64 {
        self.db.total_changes()
    }

    /// Adds or takes away `by` plates of an item.
    pub fn change(&mut self, key: &str, item: i64, by: i64) -> Result<Outcome> {
        self.act(|tx| {
            change(tx, key, item, by)?;
            Ok(Outcome { open: Some(key.into()), ..Default::default() })
        })
    }

    pub fn new_takeaway(&mut self) -> Result<Outcome> {
        self.act(|tx| {
            let key = new_takeaway(tx)?;
            Ok(Outcome { note: format!("{} opened", label(&key)), open: Some(key), ..Default::default() })
        })
    }

    /// Tells the kitchen what changed since the last ticket, cancelled plates included.
    pub fn send_kot(&mut self, key: &str) -> Result<Outcome> {
        self.act(|tx| match send_kot(tx, key)? {
            Some((no, slip)) => Ok(Outcome { note: format!("KOT {no} sent for {}", label(key)), open: open_or_first(tx, key)?, slips: vec![slip], ..Default::default() }),
            None => say("Nothing new for the kitchen"),
        })
    }

    /// `who` is needed when a part goes on the khata.
    /// Closes the bill with one or more payments that add up to it. `expected` is the total the person saw, so a bill that changed meanwhile is not taken.
    pub fn pay(&mut self, key: &str, parts: &[(PayMode, Paise)], expected: Paise, who: Option<&Who>) -> Result<Outcome> {
        self.act(|tx| {
            let Some(id) = order_id(tx, key)? else { return say(format!("{} has nothing to pay", label(key))) };
            let settings = settings(tx)?;
            let (lines, totals) = lines(tx, id, &settings)?;
            if lines.is_empty() {
                return say(format!("{} has nothing to pay", label(key)));
            }
            if totals.total != expected {
                return say(format!("The bill is now {}. Please check it again", rupees(totals.total)));
            }
            let paid: Paise = parts.iter().map(|p| p.1).sum();
            if paid != totals.total || parts.iter().any(|p| p.1 < 0) {
                return say(format!("The payments add up to {}, but the bill is {}", rupees(paid), rupees(totals.total)));
            }
            let parts: Vec<_> = parts.iter().filter(|p| p.1 > 0).collect(); // nothing is due after a 100% discount
            let mode = match parts[..] {
                [] => "None",
                [(mode, _)] => mode.label(),
                _ => "Split",
            };
            let mut slips: Vec<Slip> = send_kot(tx, key)?.into_iter().map(|(_, s)| s).collect();
            let now = Local::now();
            let bill: i64 = tx.query_row("SELECT COALESCE(MAX(bill_no), 0) + 1 FROM orders", [], |r| r.get(0))?;
            tx.execute(
                "UPDATE orders SET bill_no = ?, paid_at = ?, mode = ?, total = ?, totals = ? WHERE id = ?",
                params![bill, now.timestamp_millis(), mode, totals.total, serde_json::to_string(&totals).unwrap(), id],
            )?;
            for (mode, amount) in parts {
                if *mode == PayMode::Khata {
                    let Some(who) = who else { return say("Whose khata is it?") };
                    let customer = khata::find_or_add(tx, who)?.0;
                    khata::note(tx, customer, *amount, Some(id), "", &format!("Bill {bill}"))?;
                }
                tx.execute("INSERT INTO payments (order_id, mode, amount, at) VALUES (?, ?, ?, ?)", params![id, mode.label(), amount, now.timestamp_millis()])?;
            }
            let low = use_stock(tx, id, bill)?;
            slips.push(bill_slip(tx, id, false)?);
            let mut note = match who {
                Some(who) if mode == PayMode::Khata.label() => format!("{}: {} on the khata of {}", label(key), rupees(totals.total), who.name.trim()),
                _ => format!("{} paid {}", label(key), rupees(totals.total)),
            };
            if !low.is_empty() {
                note += &format!(". Running low: {}", low.join(", "));
            }
            Ok(Outcome { note, open: open_or_first(tx, key)?, slips, ..Default::default() })
        })
    }

    /// Runs a typed order. `current` is used when no table is named.
    pub fn run(&mut self, text: &str, current: &str) -> Result<Outcome> {
        self.act(|tx| {
            let code = text.trim();
            if barcode::is_code(code) {
                let Some((id, name)) = barcode::dish(tx, code)? else { return say(format!("No dish has the barcode {code}. Add it on the Menu page, with Edit")) };
                let cmd = command::Command { items: vec![(id, 1)], ..Default::default() };
                return carry_out(tx, &cmd, current, |place| format!("1 × {name} added to {place}"));
            }
            let cmd = command::parse(text, &menu_names(tx)?).map_err(Error::Say)?;
            let plates: i64 = cmd.items.iter().map(|(_, q)| q).sum();
            carry_out(tx, &cmd, current, |place| if plates > 0 { format!("{plates} added to {place}") } else { place.into() })
        })
    }

    /// Runs what the speech engine heard. The note names every dish, so a wrong one is seen at once.
    pub fn hear(&mut self, text: &str, current: &str) -> Result<Outcome> {
        self.act(|tx| {
            let menu = menu_names(tx)?;
            let heard = spoken::understand(text, &menu).map_err(Error::Say)?;
            let dishes: Vec<String> = heard
                .command
                .items
                .iter()
                .map(|(id, n)| format!("{n} × {}", menu.iter().find(|m| m.id == *id).map_or("", |m| m.names[0].as_str())))
                .collect();
            let mut out = carry_out(tx, &heard.command, current, |place| if dishes.is_empty() { place.into() } else { format!("{place}: {}", dishes.join(", ")) })?;
            if !heard.skipped.is_empty() {
                out.note += &format!(". Did not understand “{}”", heard.skipped.join(" "));
            }
            Ok(out)
        })
    }

    pub fn save_settings(&mut self, mut s: Settings) -> Result<Outcome> {
        for f in [&mut s.name, &mut s.address, &mut s.gstin, &mut s.upi] {
            *f = f.trim().to_owned();
        }
        if s.name.is_empty() {
            return say("Please enter the restaurant's name");
        }
        if !(1..=60).contains(&s.tables) {
            return say("Tables must be between 1 and 60");
        }
        if !s.upi.is_empty() && !is_upi_id(&s.upi) {
            return say("That UPI ID does not look right. It should look like name@bank");
        }
        self.act(|tx| {
            write_settings(tx, &s)?;
            Ok(Outcome { note: "Settings saved".into(), ..Default::default() })
        })
    }

    /// The payment QR for an order, or for the UPI part of a split. None until the shop has a UPI ID.
    pub fn upi_qr(&self, key: &str, amount: Paise) -> Result<Option<Qr>> {
        let s = settings(&self.db)?;
        let Some(id) = order_id(&self.db, key)? else { return Ok(None) };
        if s.upi.is_empty() || !(1..=lines(&self.db, id, &s)?.1.total).contains(&amount) {
            return Ok(None);
        }
        let link = format!("upi://pay?pa={}&pn={}&am={}.{:02}&cu=INR&tn={}", encode(&s.upi), encode(&s.name), amount / 100, amount % 100, encode(&label(key)));
        qr(&link).map(Some)
    }

    /// Everything in one action is saved together or not at all.
    fn act(&mut self, f: impl FnOnce(&Transaction) -> Result<Outcome>) -> Result<Outcome> {
        let tx = self.db.transaction()?;
        tx.execute("UPDATE now_working SET id = ?1 WHERE id <> ?1", [self.who])?;
        let mut out = f(&tx)?;
        out.state = state(&tx)?;
        tx.commit()?;
        Ok(out)
    }
}

/// Any text as a QR code.
pub fn qr(text: &str) -> Result<Qr> {
    let code = qrcode::QrCode::new(text).map_err(|e| Error::Say(format!("Could not make the QR: {e}")))?;
    let size = code.width();
    let mut path = String::new();
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            path += &format!("M{} {}h1v1h-1z", i % size, i / size);
        }
    }
    Ok(Qr { path, size })
}

pub fn label(key: &str) -> String {
    if key.starts_with('P') { format!("Takeaway {key}") } else { key.to_owned() }
}

fn is_upi_id(s: &str) -> bool {
    let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    s.split_once('@').is_some_and(|(a, b)| ok(a) && ok(b))
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~@".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn settings(db: &Connection) -> Result<Settings> {
    let json: String = db.query_row("SELECT json FROM settings", [], |r| r.get(0))?;
    serde_json::from_str(&json).map_err(|e| Error::Say(format!("The saved settings could not be read: {e}")))
}

fn write_settings(db: &Connection, s: &Settings) -> Result<()> {
    db.execute("INSERT OR REPLACE INTO settings VALUES (1, ?)", [serde_json::to_string(s).unwrap()])?;
    Ok(())
}

fn order_id(db: &Connection, key: &str) -> Result<Option<i64>> {
    Ok(db.query_row("SELECT id FROM orders WHERE key = ? AND bill_no IS NULL", [key], |r| r.get(0)).optional()?)
}

fn lines(db: &Connection, order: i64, s: &Settings) -> Result<(Vec<Line>, Totals)> {
    let rows = db
        .prepare_cached("SELECT item, name, qty, price, gst, sent FROM lines WHERE order_id = ? AND qty > 0 ORDER BY rowid")?
        .query_map([order], |r| Ok((Line { item: r.get(0)?, name: r.get(1)?, qty: r.get(2)?, amount: 0, sent: r.get(5)?, ready: 0 }, r.get(3)?, r.get(4)?)))?
        .collect::<rusqlite::Result<Vec<(Line, i64, i64)>>>()?;
    let discount = discount(db, order)?;
    let totals = money::totals(rows.iter().map(|(l, price, gst)| (*price, l.qty, *gst)), discount, s.prices_include_gst);
    Ok((rows.into_iter().map(|(l, price, _)| Line { amount: price * l.qty, ..l }).collect(), totals))
}

fn discount(db: &Connection, order: i64) -> Result<Discount> {
    let json: String = db.query_row("SELECT discount FROM orders WHERE id = ?", [order], |r| r.get(0))?;
    serde_json::from_str(&json).map_err(|e| Error::Say(format!("The saved discount could not be read: {e}")))
}

fn state(db: &Connection) -> Result<State> {
    let settings = settings(db)?;
    let short = if settings.sell_without_stock { vec![] } else { short(db)? };
    let menu = db
        .prepare_cached("SELECT id, name, cat, price, off FROM menu WHERE NOT gone ORDER BY id")?
        .query_map([], |r| Ok(MenuItem { id: r.get(0)?, name: r.get(1)?, cat: r.get(2)?, price: r.get(3)?, off: r.get(4)?, out: short.contains(&r.get(0)?) }))?
        .collect::<rusqlite::Result<_>>()?;
    let mut open = db
        .prepare_cached("SELECT id, key, EXISTS (SELECT 1 FROM lines WHERE order_id = orders.id AND qty <> sent) FROM orders WHERE bill_no IS NULL ORDER BY id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<Vec<(i64, String, bool)>>>()?;
    let mut orders = Vec::new();
    let mut push = |key: String, found: Option<(i64, bool)>| -> Result<()> {
        let discount = found.map_or(Ok(Discount::None), |f| discount(db, f.0))?;
        let (mut lines, totals) = match found {
            Some((id, _)) => lines(db, id, &settings)?,
            None => Default::default(),
        };
        let (mut cancelled, mut opened, mut waiting, mut billed) = (vec![], 0, 0, false);
        if let Some((id, _)) = found {
            (opened, billed) = db.query_row("SELECT opened_at, billed FROM orders WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            cancelled = db
                .prepare_cached("SELECT item, name, sent - qty FROM lines WHERE order_id = ? AND qty < sent ORDER BY rowid")?
                .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            waiting = cooking(db, &key, opened, &mut lines)?;
        }
        orders.push(Order { label: label(&key), key, lines, totals, discount, unsent: found.is_some_and(|f| f.1), cancelled, opened, waiting, billed });
        Ok(())
    };
    for n in 1..=settings.tables {
        let key = format!("T{n}");
        let found = open.iter().position(|o| o.1 == key).map(|i| open.remove(i));
        push(key, found.map(|(id, _, u)| (id, u)))?;
    }
    // Takeaways, and any table still open after the table count was lowered.
    for (id, key, unsent) in open {
        push(key, Some((id, unsent)))?;
    }
    Ok(State { settings, menu, orders, now: Local::now().timestamp_millis() })
}

/// Fills in what the kitchen has marked ready, and returns when the oldest unfinished ticket was sent. Tickets name their dishes, as they are kept after the order is gone.
fn cooking(db: &Connection, key: &str, opened: i64, lines: &mut [Line]) -> Result<i64> {
    let tickets = db
        .prepare_cached("SELECT at, ready_at IS NOT NULL, lines FROM kots WHERE key = ? AND at >= ? ORDER BY no")?
        .query_map(params![key, opened], |r| Ok((r.get(0)?, r.get(1)?, serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default())))?
        .collect::<rusqlite::Result<Vec<(i64, bool, Vec<(String, i64)>)>>>()?;
    for l in lines.iter_mut() {
        l.ready = tickets.iter().filter(|t| t.1).flat_map(|t| &t.2).filter(|(name, _)| *name == l.name).map(|(_, n)| n).sum();
    }
    if lines.iter().all(|l| l.places().1 == 0) {
        return Ok(0);
    }
    Ok(tickets.iter().find(|t| !t.1 && t.2.iter().any(|(_, n)| *n > 0)).map_or(0, |t| t.0))
}

/// Dishes that the stock is not enough for, one more plate each.
fn short(db: &Connection) -> Result<Vec<i64>> {
    let left = stock::left(db)?;
    let recipes = db.prepare_cached("SELECT item, ing, qty FROM recipe")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<(i64, i64, i64)>>>()?;
    Ok(recipes.into_iter().filter(|(_, ing, qty)| left.iter().any(|l| l.0 == *ing && l.2 < *qty)).map(|r| r.0).collect())
}

/// Every dish with all the names staff use for it.
fn menu_names(db: &Connection) -> Result<Vec<Spoken>> {
    Ok(db
        .prepare("SELECT id, name, aliases FROM menu WHERE NOT gone")?
        .query_map([], |r| {
            let mut names = vec![r.get::<_, String>(1)?];
            names.extend(r.get::<_, String>(2)?.split(',').map(|s| s.trim().to_owned()));
            Ok(Spoken { id: r.get(0)?, names })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

fn carry_out(tx: &Transaction, cmd: &command::Command, current: &str, note: impl FnOnce(&str) -> String) -> Result<Outcome> {
    let key = match cmd.place {
        Some(Place::Table(n)) => format!("T{n}"),
        Some(Place::Takeaway) => new_takeaway(tx)?,
        None => current.to_owned(),
    };
    check_key(tx, &key)?;
    for (item, qty) in &cmd.items {
        change(tx, &key, *item, *qty)?;
    }
    let mut out = Outcome { note: note(&label(&key)), open: Some(key.clone()), ..Default::default() };
    if cmd.kot {
        let Some((no, slip)) = send_kot(tx, &key)? else { return say("Nothing new for the kitchen") };
        out.note += &format!(", KOT {no} sent");
        out.slips.push(slip);
        out.open = open_or_first(tx, &key)?;
    }
    Ok(out)
}

fn check_key(db: &Connection, key: &str) -> Result<()> {
    if order_id(db, key)?.is_some() {
        return Ok(());
    }
    match key.strip_prefix('T').and_then(|n| n.parse::<i64>().ok()) {
        Some(n) if (1..=settings(db)?.tables).contains(&n) => Ok(()),
        _ => say(format!("There is no {}", label(key))),
    }
}

fn open_order(db: &Connection, key: &str) -> Result<i64> {
    let now = Local::now();
    db.execute("INSERT INTO orders (key, opened_at, day) VALUES (?, ?, ?)", params![key, now.timestamp_millis(), now.format("%Y-%m-%d").to_string()])?;
    Ok(db.last_insert_rowid())
}

/// Takeaway numbers start again at P1 each day, skipping any still open from yesterday.
/// A number opened but never used is handed out first, so empty ones do not pile up.
fn new_takeaway(db: &Connection) -> Result<String> {
    let unused = "SELECT key FROM orders WHERE key LIKE 'P%' AND bill_no IS NULL AND NOT EXISTS (SELECT 1 FROM lines WHERE order_id = orders.id) ORDER BY id";
    if let Some(key) = db.query_row(unused, [], |r| r.get(0)).optional()? {
        return Ok(key);
    }
    let day = Local::now().format("%Y-%m-%d").to_string();
    let mut n: i64 = db.query_row("SELECT COALESCE(MAX(CAST(SUBSTR(key, 2) AS INTEGER)), 0) + 1 FROM orders WHERE key LIKE 'P%' AND day = ?", [day], |r| r.get(0))?;
    while order_id(db, &format!("P{n}"))?.is_some() {
        n += 1;
    }
    let key = format!("P{n}");
    open_order(db, &key)?;
    Ok(key)
}

fn change(db: &Connection, key: &str, item: i64, by: i64) -> Result<()> {
    check_key(db, key)?;
    let found = order_id(db, key)?;
    let has: i64 = match found {
        Some(id) => db.query_row("SELECT qty FROM lines WHERE order_id = ? AND item = ?", [id, item], |r| r.get(0)).optional()?.unwrap_or(0),
        None => 0,
    };
    let want = has + by;
    if want < 0 {
        return Ok(()); // a second tap on − after the item is gone
    }
    if want > 999 {
        return say("That is more than 999 plates");
    }
    let id = match found {
        Some(id) => id,
        None if want == 0 => return Ok(()),
        None => open_order(db, key)?,
    };
    if by < 0 {
        db.execute("UPDATE lines SET qty = ? WHERE order_id = ? AND item = ?", [want, id, item])?;
        return tidy(db, id); // works for a dish that has since left the menu
    }
    match db.query_row("SELECT name, off FROM menu WHERE id = ? AND NOT gone", [item], |r| Ok((r.get::<_, String>(0)?, r.get(1)?))).optional()? {
        None => return say("That item is no longer on the menu"),
        Some((name, true)) => return say(format!("{name} is switched off in Menu")),
        Some((name, false)) if !settings(db)?.sell_without_stock => {
            for (ing, what, left) in stock::left(db)? {
                let one: i64 = db.query_row("SELECT qty FROM recipe WHERE item = ? AND ing = ?", [item, ing], |r| r.get(0)).optional()?.unwrap_or(0);
                if one > 0 && one * by > left {
                    return say(match (left / one).max(0) {
                        0 => format!("{name} is out of stock: no {what} left"),
                        n => format!("Only {n} more {name} can be made: {what} is running out"),
                    });
                }
            }
        }
        _ => {}
    }
    db.execute(
        "INSERT INTO lines (order_id, item, name, price, gst, qty) SELECT ?1, id, name, price, gst, ?3 FROM menu WHERE id = ?2
         ON CONFLICT (order_id, item) DO UPDATE SET qty = ?3",
        [id, item, want],
    )?;
    tidy(db, id)
}

/// Drops lines the kitchen never heard of, and frees a table that has nothing left.
/// An empty takeaway stays, so its number is not lost while the person is still choosing.
fn tidy(db: &Connection, id: i64) -> Result<()> {
    db.execute("UPDATE orders SET billed = 0 WHERE id = ?", [id])?; // the printed bill is no longer right
    db.execute("DELETE FROM lines WHERE order_id = ? AND qty = 0 AND sent = 0", [id])?;
    db.execute("DELETE FROM orders WHERE id = ?1 AND key LIKE 'T%' AND NOT EXISTS (SELECT 1 FROM lines WHERE order_id = ?1)", [id])?;
    Ok(())
}

fn send_kot(db: &Connection, key: &str) -> Result<Option<(i64, Slip)>> {
    let Some(id) = order_id(db, key)? else { return Ok(None) };
    let changes = db
        .prepare("SELECT name, qty - sent FROM lines WHERE order_id = ? AND qty <> sent ORDER BY rowid")?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, i64)>>>()?;
    if changes.is_empty() {
        return Ok(None);
    }
    let now = Local::now();
    db.execute("INSERT INTO kots (key, at, lines) VALUES (?, ?, ?)", params![key, now.timestamp_millis(), serde_json::to_string(&changes).unwrap()])?;
    let no = db.last_insert_rowid();
    db.execute("UPDATE lines SET sent = qty WHERE order_id = ?", [id])?;
    tidy(db, id)?;
    // A takeaway whose whole order was cancelled is over too.
    db.execute("DELETE FROM orders WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM lines WHERE order_id = ?1)", [id])?;
    let rows = changes.into_iter().map(|(name, n)| if n > 0 { (format!("{n} × {name}"), String::new()) } else { (format!("CANCEL {} × {name}", -n), String::new()) }).collect();
    Ok(Some((no, Slip { title: label(key), head: vec![format!("KOT {no}"), clock(now)], rows, sums: vec![], foot: String::new() })))
}

/// Takes the recipes of a paid bill out of stock. Returns what is now low.
fn use_stock(db: &Connection, order: i64, bill: i64) -> Result<Vec<String>> {
    let used = db
        .prepare("SELECT r.ing, SUM(r.qty * l.qty) FROM lines l JOIN recipe r ON r.item = l.item WHERE l.order_id = ? GROUP BY r.ing")?
        .query_map([order], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(i64, i64)>>>()?;
    let mut low = Vec::new();
    for (ing, qty) in used {
        stock::change(db, ing, -qty, &format!("Bill {bill}"))?;
        low.extend(db.query_row("SELECT name FROM ingredients WHERE id = ? AND low > 0 AND stock <= low", [ing], |r| r.get::<_, String>(0)).optional()?);
    }
    Ok(low)
}

/// The restaurant's address and GSTIN, on top of every bill.
fn shop_head(s: &Settings) -> Vec<String> {
    [s.address.clone(), if s.gstin.is_empty() { String::new() } else { format!("GSTIN {}", s.gstin) }].into_iter().filter(|x| !x.is_empty()).collect()
}

type Rows = Vec<(String, String)>;

/// The dishes and the sums of a bill.
fn bill_rows(lines: Vec<Line>, t: &Totals) -> (Rows, Rows) {
    let amount = |p: Paise| format!("{}{}.{:02}", if p < 0 { "-" } else { "" }, p.abs() / 100, p.abs() % 100);
    // The GST setting may have changed since, so the saved numbers say which kind of prices these were.
    let plain = lines.iter().map(|l| l.amount).sum::<Paise>() == t.sub;
    let rows = lines.into_iter().map(|l| (format!("{} × {}", l.qty, l.name), amount(l.amount))).collect();
    let mut sums = vec![(if plain { "Subtotal" } else { "Before GST" }.to_owned(), amount(t.sub))];
    if t.discount != 0 {
        sums.push(("Discount".into(), amount(-t.discount)));
    }
    sums.extend([("CGST".into(), amount(t.cgst)), ("SGST".into(), amount(t.sgst))]);
    if t.round != 0 {
        sums.push(("Round off".into(), amount(t.round)));
    }
    sums.push(("Total".into(), rupees(t.total)));
    (rows, sums)
}

/// The bill as it was paid. A copy says so, and shows any refund.
fn bill_slip(db: &Connection, order: i64, copy: bool) -> Result<Slip> {
    let s = settings(db)?;
    let (bill, key, at, totals): (i64, String, i64, String) =
        db.query_row("SELECT bill_no, key, paid_at, totals FROM orders WHERE id = ?", [order], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let t: Totals = serde_json::from_str(&totals).map_err(|e| Error::Say(format!("The saved bill could not be read: {e}")))?;
    let mut head = shop_head(&s);
    head.push(format!("Bill {bill}, {}{}", label(&key), if copy { " (copy)" } else { "" }));
    head.push(clock_ms(at));
    let (rows, sums) = bill_rows(lines(db, order, &s)?.0, &t);
    let refunded: Paise = db.query_row("SELECT COALESCE(-SUM(amount), 0) FROM payments WHERE order_id = ? AND amount < 0", [order], |r| r.get(0))?;
    let khata: Option<String> = db.query_row("SELECT c.name FROM khata k JOIN customers c ON c.id = k.customer WHERE k.order_id = ? AND k.amount > 0", [order], |r| r.get(0)).optional()?;
    head.extend(partner::token(db, order)?);
    let mut foot = if t.total == 0 { "Nothing to pay. Thank you!".to_owned() } else { format!("Paid by {}. Thank you!", bills::paid_by(db, order)?) };
    if let Some(name) = khata {
        foot = foot.replace("Paid by Khata", &format!("On the khata of {name}"));
    }
    if refunded > 0 {
        foot += &format!(" Refunded {}.", rupees(refunded));
    }
    Ok(Slip { title: s.name, head, rows, sums, foot })
}

/// A saved time as people read it.
fn clock_ms(ms: i64) -> String {
    clock(DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local))
}

fn clock<T: TimeZone>(t: DateTime<T>) -> String
where
    T::Offset: fmt::Display,
{
    t.format("%d %b %Y, %-I:%M %P").to_string()
}

/// After a takeaway ends the screen goes back to the first table; a table stays selected.
fn open_or_first(db: &Connection, key: &str) -> Result<Option<String>> {
    Ok(Some(if check_key(db, key).is_ok() { key.to_owned() } else { "T1".to_owned() }))
}
