//! Signing in: who is at the counter, which pages they have, and their name on everything they save.
use crate::{note, say, staff, Error, Result, Shop};
use bolpos_types::*;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

/// Wrong PINs in a row before a break, and how long it lasts.
const TRIES: u32 = 5;
const BREAK: Duration = Duration::from_secs(30);

/// Wrong PINs since the last right one, and when the last was typed.
pub(crate) type Wrong = Option<(u32, Instant)>;

/// Every new row in these tables gets the person who is signed in, so no action can forget it.
/// Triggers of this connection only: they read a table that lives in memory.
pub(crate) fn watch(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TEMP TABLE now_working (id INTEGER NOT NULL); INSERT INTO now_working VALUES (0);")?;
    for t in ["stock_moves", "khata", "payments", "expenses", "said", "shifts"] {
        db.execute_batch(&format!("CREATE TEMP TRIGGER doer_{t} AFTER INSERT ON main.{t} BEGIN UPDATE {t} SET doer = (SELECT id FROM now_working) WHERE id = NEW.id; END;"))?;
    }
    db.execute_batch("CREATE TEMP TRIGGER closer AFTER UPDATE OF closed_at ON main.shifts BEGIN UPDATE shifts SET closer = (SELECT id FROM now_working) WHERE id = NEW.id; END;")?;
    Ok(())
}

/// SQL for the name behind a `doer`. Empty when nobody was signed in.
pub(crate) fn name(column: &str) -> String {
    format!("(CASE {column} WHEN {OWNER} THEN 'Owner' WHEN {MANAGER} THEN 'Manager''s phone' ELSE COALESCE((SELECT name FROM staff WHERE id = {column}), '') END)")
}

fn hash(salt: &str, pin: &str) -> String {
    let mut out = Sha256::digest(format!("{salt}{pin}"));
    for _ in 0..20_000 {
        out = Sha256::digest(out);
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}

fn fits(saved: &str, pin: &str) -> bool {
    saved.split_once(':').is_some_and(|(salt, h)| hash(salt, pin) == h)
}

fn keep_pin(db: &Connection, id: i64, pin: &str) -> Result<()> {
    if pin.len() != 4 || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return say("A PIN has 4 digits");
    }
    let salt: String = db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
    db.execute("UPDATE staff SET pin = ? WHERE id = ?", params![format!("{salt}:{}", hash(&salt, pin)), id])?;
    Ok(())
}

/// Which pages an action belongs to: one of them is enough.
enum Needs {
    /// Works without signing in: what customers see, and what the screen asks by itself.
    Nobody,
    Page(&'static [&'static str]),
    Owner,
}

fn needs(cmd: &str, args: &Value) -> Needs {
    use Needs::*;
    match cmd {
        "state" | "version" | "tokens" | "upi_qr" | "print" | "waiting_slips" | "knows_voices" | "has_ai_key" | "has_owner_pin" => Nobody,
        c if c.starts_with("partner_") => Nobody,
        "change" | "new_takeaway" | "send_kot" | "print_bill" | "pay" | "run" | "hear" | "set_discount" | "guest_waiting" | "guest_settle" | "told" | "settle_told" => Page(&["Billing"]),
        "past_bills" | "reprint" | "refund" => Page(&["Past bills"]),
        "khata" => Page(&["Khata", "Billing"]),
        "khata_receive" => Page(&["Khata"]),
        "kitchen" | "kot_ready" => Page(&["Kitchen"]),
        "stock" | "goods_waiting" | "settle_goods" | "said_photo" => Page(&["Stock", "Buy", "Report"]),
        "stock_log" | "move_stock" | "count_stock" | "waste_batch" | "pack" | "link_pack" | "scan_pack" => Page(&["Stock"]),
        // The bill that comes with goods.
        "buying" | "read_bill" | "receive_bill" => Page(&["Stock", "Buy"]),
        "save_ingredient" | "remove_ingredient" | "save_vendor" | "remove_vendor" | "order_stock" | "order_text" | "cancel_order" | "receive_order" | "pay_vendor" => Page(&["Buy"]),
        "menu_book" | "save_dish" | "remove_dish" | "add_ingredient" | "paste_menu" | "set_price" => Page(&["Menu"]),
        "shifts" | "open_shift" | "close_shift" => Page(&["Shift"]),
        "report" | "print_report" | "add_expense" | "remove_expense" => Page(&["Report"]),
        "save_noted" if args["noted"]["moves"].as_array().is_some_and(|m| !m.is_empty()) => Page(&["Stock"]),
        // Anybody may ask by voice, and tell what they spent. `speak` looks at the rest itself.
        "speak" | "save_noted" | "staff" | "change_pin" | "printers" => Page(PAGES),
        _ => Owner,
    }
}

impl Shop {
    /// Everything from here on is done by this person.
    pub fn work_as(&mut self, who: i64) {
        self.who = who;
    }

    /// People sign in as soon as one of them has a PIN.
    pub fn sign_in_on(&self) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS (SELECT 1 FROM staff WHERE pin IS NOT NULL AND NOT gone)", [], |r| r.get(0))?)
    }

    /// Who `who` is now. Somebody who was removed or lost their PIN is nobody.
    pub fn me(&self, who: i64) -> Result<Me> {
        if !self.sign_in_on()? {
            return Ok(Me::default());
        }
        let staff = staff::list(&self.db)?.into_iter().filter(|s| s.pin).collect::<Vec<_>>();
        let mut me = Me { on: true, people: staff.iter().map(|s| (s.id, s.name.clone())).collect(), ..Default::default() };
        me.people.push((OWNER, "Owner".into()));
        if let Some((id, name)) = me.people.iter().find(|p| p.0 == who) {
            (me.id, me.name) = (*id, name.clone());
            match staff.into_iter().find(|s| s.id == who) {
                Some(s) => (me.job, me.pages) = (s.job, s.pages),
                None => me.job = Job::Owner,
            }
        }
        Ok(me)
    }

    /// An owner is signed in, so nobody has to ask for the owner's PIN.
    pub(crate) fn is_owner(&self) -> Result<bool> {
        let me = self.me(self.who)?;
        Ok(me.on && me.boss())
    }

    pub fn sign_in(&mut self, id: i64, pin: &str) -> Result<()> {
        if let Some((n, at)) = self.wrong {
            if n >= TRIES && at.elapsed() < BREAK {
                return say("Too many wrong PINs. Please wait half a minute");
            }
        }
        let right = if id == OWNER {
            note::owner_pin(&self.db)?.is_some_and(|p| p == pin.trim())
        } else {
            let saved: Option<String> = self.db.query_row("SELECT pin FROM staff WHERE id = ? AND NOT gone AND pin IS NOT NULL", [id], |r| r.get(0)).optional()?;
            saved.is_some_and(|s| fits(&s, pin.trim()))
        };
        if !right {
            let before = self.wrong.filter(|w| w.0 < TRIES).map_or(0, |w| w.0);
            self.wrong = Some((before + 1, Instant::now()));
            return say("That PIN is not right");
        }
        self.wrong = None;
        Ok(())
    }

    /// Whether the person who is signed in may do this.
    pub fn allowed(&self, cmd: &str, args: &Value) -> Result<()> {
        let needs = needs(cmd, args);
        if matches!(needs, Needs::Nobody) {
            return Ok(());
        }
        let me = self.me(self.who)?;
        match needs {
            _ if !me.signed() => say("Please sign in first"),
            Needs::Page(pages) if pages.iter().any(|p| me.can(p)) => Ok(()),
            Needs::Owner if me.boss() => Ok(()),
            Needs::Page([page]) => say(format!("{} does not have the {page} page. The owner can add it on the Staff page", me.name)),
            _ => say("Only the owner can do this"),
        }
    }

    /// Takes out of an answer what this person's pages would not show either: costs, debts, and what others said.
    pub fn trim(&self, cmd: &str, out: &mut Value) -> Result<()> {
        if !matches!(cmd, "stock" | "buying" | "staff") {
            return Ok(());
        }
        let me = self.me(self.who)?;
        let each = |v: Option<&mut Value>, clean: &[(&str, Value)]| {
            for row in v.and_then(Value::as_array_mut).into_iter().flatten() {
                clean.iter().for_each(|(k, to)| row[*k] = to.clone());
            }
        };
        match cmd {
            "stock" if !me.can("Buy") => each(Some(out), &[("cost", json!(0)), ("vendor", json!(0))]),
            "buying" if !me.can("Buy") => {
                each(out.get_mut("vendors"), &[("owed", json!(0)), ("entries", json!([])), ("low", json!([]))]);
                (out["open"], out["no_vendor"]) = (json!([]), json!([]));
            }
            "staff" if !me.can("Staff") => {
                out["said"] = json!([]);
                each(out.get_mut("staff"), &[("week", json!(Week::default()))]);
            }
            _ => {}
        }
        Ok(())
    }

    /// Gives a person a PIN and pages. No `pin` keeps the one they have, and an empty one takes it away.
    /// Until people sign in, `owner` has to be the owner's PIN: this is what turns signing in on.
    /// A phone they already have follows their job.
    pub fn save_login(&mut self, id: i64, job: Job, pin: Option<&str>, pages: &[String], owner: &str) -> Result<Outcome> {
        if !self.is_owner()? {
            if !self.has_owner_pin()? {
                return say("Set the owner's PIN first. The owner signs in with it");
            }
            self.sign_in(OWNER, owner).map_err(|e| if matches!(&e, Error::Say(s) if s.starts_with("That")) { Error::Say("That is not the owner's PIN".into()) } else { e })?;
        }
        self.act(|tx| {
            let Some((name, has)) = tx.query_row("SELECT name, pin IS NOT NULL FROM staff WHERE id = ? AND NOT gone", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))).optional()? else { return say("This person is no longer on the list") };
            let note = match pin.map(str::trim) {
                Some("") => {
                    tx.execute("UPDATE staff SET pin = NULL WHERE id = ?", [id])?;
                    return Ok(Outcome { note: format!("{name} can no longer sign in"), ..Default::default() });
                }
                Some(pin) => {
                    keep_pin(tx, id, pin)?;
                    format!("{name} can sign in with the new PIN")
                }
                None if !has => return say("Type a PIN with 4 digits"),
                None => format!("{name} saved"),
            };
            let pages: Vec<&String> = pages.iter().filter(|p| STAFF_MAY.contains(&p.as_str())).collect();
            if pages.is_empty() {
                return say("Choose at least one page");
            }
            tx.execute("UPDATE staff SET pages = ?, job = ? WHERE id = ?", params![serde_json::to_string(&pages).unwrap_or_default(), job.label(), id])?;
            tx.execute("UPDATE devices SET role = ? WHERE staff = ?", params![serde_json::to_string(&job.phone()).unwrap_or_default(), id])?;
            Ok(Outcome { note, ..Default::default() })
        })
    }

    /// People choose their own PIN, so that nobody else knows it.
    pub fn change_pin(&mut self, old: &str, new: &str) -> Result<Outcome> {
        let who = self.who;
        if who <= 0 {
            return say("The owner's PIN is changed on the Staff page");
        }
        self.sign_in(who, old)?;
        self.act(|tx| {
            keep_pin(tx, who, new.trim())?;
            Ok(Outcome { note: "Your new PIN is saved".into(), ..Default::default() })
        })
    }
}
