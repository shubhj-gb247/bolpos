//! The microphone of the main app: one sentence, and what is to be done with it.
use crate::{asked, command, dishes, menu_names, moved, order_id, report, say, spent, spoken, staff::{said, whose}, stock, Error, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

/// What was said, and the photos with it, are kept this long.
const KEPT: i64 = 90 * 24 * 3_600_000;

const PIN: &str = "owner_pin";

const PAGES: &[(&str, &str)] = &[
    ("Billing", "बिलिंग billing"), ("Past bills", "पुराने पुराना past"), ("Khata", "खाता उधार khata"), ("Kitchen", "किचन रसोई kitchen"), ("Stock", "स्टॉक stock"), ("Buy", "खरीद खरीदारी वेंडर buy vendor"),
    ("Menu", "मेन्यू मेनू menu"), ("Shift", "शिफ्ट shift"), ("Report", "रिपोर्ट report"), ("Staff", "स्टाफ staff"),
];
const OPEN: &str = "खोलो खोल खोलिए खोलना खुला ओपन दिखाओ दिखा दिखाइए दिखाना kholo dikhao open show";
const AROUND: &str = "दो पेज को ए का की के बिल पेमेंट भुगतान करो कर है से में पर payment bill page the pay by";

/// The engine sometimes writes a vowel twice, once as a letter and once as a sign: "आाया", "रुपएे".
fn plain_vowels(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(c, 'ा'..='ौ') && out.chars().last().is_some_and(|l| matches!(l, 'अ'..='औ')) {
            continue;
        }
        out.push(c);
    }
    out
}

fn any(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| spoken::far(w, word) <= 0.2)
}

/// "रिपोर्ट दिखाओ"
fn page(words: &[String]) -> Option<String> {
    if !words.iter().any(|w| any(w, OPEN)) {
        return None;
    }
    let rest: Vec<&String> = words.iter().filter(|w| !any(w, OPEN)).collect();
    // With "open" beside it, a page may be misheard a little more than other words.
    let near = |w: &str, list: &str| any(w, list) || list.split_whitespace().any(|n| n.chars().count() > 3 && w.chars().count() > 3 && spoken::far(n, w) <= 1.05);
    let (name, names) = PAGES.iter().find(|p| rest.iter().any(|w| any(w, p.1))).or_else(|| PAGES.iter().find(|p| rest.iter().any(|w| near(w, p.1))))?;
    rest.iter().all(|w| near(w, names) || any(w, AROUND)).then(|| (*name).to_owned())
}

/// "टेबल चार कैश": the way of paying, and the words that are left.
fn paying(words: &[String]) -> Option<(PayMode, String)> {
    let text = format!(" {} ", words.join(" ")).replace(" यू पी आई ", " upi ").replace(" यूपी आई ", " upi ");
    let mut mode = None;
    let mut left = Vec::new();
    for w in text.split_whitespace() {
        match [(PayMode::Cash, "कैश नकद cash"), (PayMode::Upi, "यूपीआई upi ऑनलाइन online"), (PayMode::Card, "कार्ड card")].into_iter().find(|m| any(w, m.1)) {
            Some((m, _)) if mode.is_none_or(|old| old == m) => mode = Some(m),
            Some(_) => return None,
            None if any(w, "बिल पेमेंट भुगतान payment bill pay by का से") => {}
            None => left.push(w),
        }
    }
    Some((mode?, left.join(" ")))
}

pub(crate) fn owner_pin(db: &Connection) -> Result<Option<String>> {
    Ok(db.query_row("SELECT value FROM secrets WHERE name = ?", [PIN], |r| r.get(0)).optional()?)
}

fn describe(moves: &[StockSaid]) -> String {
    let one = |m: &StockSaid| {
        let much = format!("{} {}", plain(m.qty, 3), m.unit);
        match m.kind {
            StockMove::Counted if m.qty == 0 => format!("{} is finished", m.name),
            kind => format!("{} {much} {}", m.name, kind.label().to_lowercase()),
        }
    };
    moves.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// Writes down who said what, with the photo that proves it.
pub(crate) fn log(db: &Connection, text: &str, what: &str, amount: Paise, staff: i64, photo: &str) -> Result<()> {
    let now = Local::now().timestamp_millis();
    db.execute("DELETE FROM said WHERE at < ? AND state <> 'owner'", [now - KEPT])?;
    db.execute("INSERT INTO said (at, staff, text, what, amount, state) VALUES (?, ?, ?, ?, ?, 'saved')", params![now, (staff > 0).then_some(staff), text, what, amount])?;
    if !photo.is_empty() {
        db.execute("INSERT INTO photos VALUES (?, ?)", params![db.last_insert_rowid(), photo])?;
    }
    Ok(())
}

/// Somebody has to stand behind it, once there is a staff list.
pub(crate) fn somebody(db: &Connection, staff: i64) -> Result<()> {
    // The owner is not on the staff list.
    if db.query_row("SELECT id FROM now_working", [], |r| r.get::<_, i64>(0))? == OWNER {
        return Ok(());
    }
    if staff <= 0 && db.query_row("SELECT COUNT(*) FROM staff WHERE NOT gone", [], |r| r.get::<_, i64>(0))? > 0 {
        return say("Choose who said it");
    }
    Ok(())
}

impl Shop {
    /// `voice` is the print of the voice that said it. Nothing is saved here: stock and money are shown first.
    pub fn speak(&self, text: &str, current: &str, voice: Option<&[f32]>) -> Result<Spoken> {
        let tidy = plain_vowels(text);
        // Some will go on calling Partner here too.
        let tidy = spoken::after_partner(&tidy).unwrap_or(tidy);
        let text = tidy.as_str();
        let words = command::words(text);
        if let Some(page) = page(&words) {
            return Ok(Spoken::Page(page));
        }
        let check = |what: String, amount: Paise, moves: Vec<StockSaid>| -> Result<Spoken> {
            let staff = match voice {
                Some(v) => whose(&self.db, v)?.map_or(0, |w| w.0),
                None => 0,
            };
            // Or else it was probably the person who is signed in.
            let staff = if staff == 0 { self.who.max(0) } else { staff };
            Ok(Spoken::Check(Noted { text: text.trim().to_owned(), what, amount, moves, staff }, self.staff()?.staff))
        };
        let me = self.me(self.who)?;
        if let Some(back) = asked::sales(&words, Local::now().date_naive()) {
            if !me.can("Report") {
                return say("Only somebody with the Report page can see the sales");
            }
            let r = self.report(back)?;
            return Ok(Spoken::Answer(format!("{}: {} from {} {}", if back == 0 { "Today" } else { &r.day }, rupees(r.sales), r.bills, if r.bills == 1 { "bill" } else { "bills" })));
        }
        let menu: Vec<(i64, Vec<String>)> = menu_names(&self.db)?.into_iter().map(|m| (m.id, m.names)).collect();
        match dishes::read_dish(text, &menu) {
            Ok(None) => {}
            Ok(Some(_)) if !me.can("Menu") => return say("Only somebody with the Menu page can change dishes and prices"),
            Ok(Some(dishes::Dish::New(name, price))) => return Ok(Spoken::NewDish(name, price)),
            Ok(Some(dishes::Dish::Price(id, price))) => {
                let (name, old) = self.db.query_row("SELECT name, price FROM menu WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
                return Ok(Spoken::Price { id, name, old, new: price });
            }
            Err(why) => return say(why),
        }
        let stock = stock::all(&self.db)?;
        let moved = moved::read_stock(text, &stock);
        match moved {
            Ok(Some(_)) if !me.can("Stock") => return say("Only somebody with the Stock page can do this"),
            Ok(Some(moved::Said::Moved(moves, paid))) => return check(String::new(), paid, moves),
            Ok(Some(moved::Said::HowMuch(ids))) => {
                let left = ids.iter().filter_map(|id| stock.iter().find(|i| i.id == *id)).map(|i| format!("{}: {} {} in stock", i.name, plain(i.stock, 3), i.unit)).collect::<Vec<_>>();
                return Ok(Spoken::Answer(left.join(", ")));
            }
            _ => {}
        }
        if let Some((what, amount)) = spent::read_expense(text) {
            return check(what, amount, vec![]);
        }
        if let Some((mode, left)) = paying(&words) {
            let place = if left.is_empty() {
                Some(current.to_owned())
            } else {
                match spoken::understand(&left, &menu_names(&self.db)?) {
                    Ok(h) if h.command.items.is_empty() && !h.command.kot && h.skipped.is_empty() => match h.command.place {
                        Some(command::Place::Table(n)) => Some(format!("T{n}")),
                        _ => None,
                    },
                    _ => None,
                }
            };
            if let Some(key) = place {
                return if order_id(&self.db, &key)?.is_some() { Ok(Spoken::Pay(key, mode)) } else { say(format!("{} has no open bill", crate::label(&key))) };
            }
        }
        match moved {
            Err(why) => say(why),
            Ok(_) => Ok(Spoken::Order),
        }
    }

    /// Saves what a person has checked. Goods that came in need a photo of the bill, as JPEG in base64.
    /// Without a bill it is a photo of the goods, and they go in stock when the owner says yes.
    pub fn save_noted(&mut self, noted: &Noted, photo: &str, no_bill: bool) -> Result<Outcome> {
        self.act(|tx| {
            somebody(tx, noted.staff)?;
            let came: Vec<&StockSaid> = noted.moves.iter().filter(|m| m.kind == StockMove::Received).collect();
            if !came.is_empty() && photo.is_empty() {
                return say(if no_bill { "Add a photo of the goods" } else { "Add a photo of the bill" });
            }
            if noted.amount < 0 || (noted.moves.is_empty() && noted.amount == 0) {
                return say("The amount must be more than 0");
            }
            let waits = no_bill && !came.is_empty();
            for m in &noted.moves {
                let i = stock::one(tx, m.ing)?;
                if m.qty < 0 || (m.qty == 0 && m.kind != StockMove::Counted) {
                    return say(format!("Type how much {}", i.name));
                }
                match m.kind {
                    // One price for several things says nothing about each.
                    StockMove::Received if waits => {}
                    StockMove::Received => stock::receive(tx, m.ing, m.qty, if came.len() == 1 { noted.amount } else { 0 }, "")?,
                    StockMove::Wasted | StockMove::Used => stock::change(tx, m.ing, -m.qty, m.kind.label())?,
                    StockMove::Counted => stock::change(tx, m.ing, m.qty - i.stock, m.kind.label())?,
                    StockMove::Made => return say("Use the Stock page for things made here"),
                }
            }
            let moved = describe(&noted.moves);
            let what = if noted.moves.is_empty() { noted.what.trim().to_owned() } else { moved.clone() };
            if noted.amount > 0 {
                let what = if noted.moves.is_empty() { what.clone() } else { came.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ") };
                let row = report::expense(tx, &what, noted.amount, PayMode::Cash)?;
                tx.execute("UPDATE expenses SET staff = ? WHERE id = ?", params![(noted.staff > 0).then_some(noted.staff), row])?;
            }
            log(tx, &noted.text, &what, noted.amount, noted.staff, photo)?;
            if waits {
                let all = serde_json::to_string(noted).unwrap_or_default();
                tx.execute("UPDATE said SET state = 'owner', moves = ? WHERE id = (SELECT MAX(id) FROM said)", [all])?;
                return Ok(Outcome { note: format!("{what}, no bill. Waiting for the owner"), ..Default::default() });
            }
            let note = if noted.amount > 0 { format!("{what}: {} saved", rupees(noted.amount)) } else { format!("{what}. Saved") };
            Ok(Outcome { note, ..Default::default() })
        })
    }

    /// Goods without a bill that wait for the owner.
    pub fn goods_waiting(&self) -> Result<Vec<Told>> {
        said(&self.db, "s.state = 'owner' AND s.at > ?1", 0)
    }

    /// The owner's yes or no to goods without a bill.
    pub fn settle_goods(&mut self, id: i64, keep: bool, pin: &str) -> Result<Outcome> {
        let owner = self.is_owner()?;
        self.act(|tx| {
            if !owner && owner_pin(tx)?.is_some_and(|p| p != pin.trim()) {
                return say("That is not the owner's PIN");
            }
            settle(tx, id, keep)
        })
    }

    /// Nothing when the PIN is right, or when there is none.
    pub fn check_owner_pin(&self, pin: &str) -> Result<()> {
        if !self.is_owner()? && owner_pin(&self.db)?.is_some_and(|p| p != pin.trim()) { say("That is not the owner's PIN") } else { Ok(()) }
    }

    pub fn has_owner_pin(&self) -> Result<bool> {
        Ok(owner_pin(&self.db)?.is_some())
    }

    /// An empty new PIN removes it.
    pub fn save_owner_pin(&mut self, old: &str, new: &str) -> Result<Outcome> {
        self.act(|tx| {
            if owner_pin(tx)?.is_some_and(|p| p != old.trim()) {
                return say("The old PIN is not right");
            }
            let new = new.trim();
            tx.execute("DELETE FROM secrets WHERE name = ?", [PIN])?;
            if new.is_empty() {
                if tx.query_row("SELECT EXISTS (SELECT 1 FROM staff WHERE pin IS NOT NULL AND NOT gone)", [], |r| r.get(0))? {
                    return say("People sign in with PINs, so the owner needs one too");
                }
                return Ok(Outcome { note: "The owner's PIN is off".into(), ..Default::default() });
            }
            if !(4..=8).contains(&new.len()) || !new.chars().all(|c| c.is_ascii_digit()) {
                return say("A PIN has 4 to 8 digits");
            }
            tx.execute("INSERT INTO secrets VALUES (?, ?)", [PIN, new])?;
            Ok(Outcome { note: "The owner's PIN is saved".into(), ..Default::default() })
        })
    }

    /// A price said aloud and confirmed on the screen.
    pub fn set_price(&mut self, id: i64, price: Paise) -> Result<Outcome> {
        self.act(|tx| {
            if price <= 0 {
                return say("The price must be more than 0");
            }
            let Some(name) = tx.query_row("UPDATE menu SET price = ? WHERE id = ? AND NOT gone RETURNING name", [price, id], |r| r.get::<_, String>(0)).optional()? else { return say("That dish is not on the menu any more") };
            Ok(Outcome { note: format!("{name} now costs {}", rupees(price)), ..Default::default() })
        })
    }

    /// The photo kept with something that was said, as JPEG in base64.
    pub fn said_photo(&self, id: i64) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT jpeg FROM photos WHERE said = ?", [id], |r| r.get(0)).optional()?)
    }
}

/// Puts goods without a bill in stock, or not. Whoever calls this has made sure that the owner says so.
pub(crate) fn settle(tx: &rusqlite::Transaction, id: i64, keep: bool) -> Result<Outcome> {
    let Some(all) = tx.query_row("SELECT moves FROM said WHERE id = ? AND state = 'owner'", [id], |r| r.get::<_, String>(0)).optional()? else { return say("This is already settled") };
    tx.execute("UPDATE said SET state = ? WHERE id = ?", params![if keep { "saved" } else { "dropped" }, id])?;
    let noted: Noted = serde_json::from_str(&all).map_err(|_| Error::Say("This could not be read any more".into()))?;
    if !keep {
        let money = if noted.amount > 0 { format!(". {} stays in the expenses, see Report", rupees(noted.amount)) } else { String::new() };
        return Ok(Outcome { note: format!("Not put in stock{money}"), ..Default::default() });
    }
    let came: Vec<StockSaid> = noted.moves.into_iter().filter(|m| m.kind == StockMove::Received).collect();
    for m in &came {
        stock::receive(tx, m.ing, m.qty, if came.len() == 1 { noted.amount } else { 0 }, "")?;
    }
    Ok(Outcome { note: format!("{}. In stock now", describe(&came)), ..Default::default() })
}
