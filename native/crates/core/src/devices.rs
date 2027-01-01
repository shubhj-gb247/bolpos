//! The other computers of the restaurant that work through this one, and the key for the online AI.
use crate::{say, staff, Error, Result, Shop};
use bolpos_types::*;
use rusqlite::{params, OptionalExtension};

/// What a device may ask for. Everything else is refused, whatever its screen shows.
pub fn may(role: Role, cmd: &str) -> bool {
    let phone_only = cmd.starts_with("owner_") || cmd.starts_with("my_") || cmd.starts_with("manager_") || cmd == "save_place";
    match role {
        // Replacing the whole menu from a file stays at the billing computer.
        Role::Till => cmd != "import_web" && !phone_only,
        Role::Kitchen => matches!(cmd, "state" | "version" | "kitchen" | "kot_ready"),
        // `print` is the slip with the order.
        Role::Partner | Role::Kiosk => {
            matches!(cmd, "state" | "version" | "print" | "tokens" | "partner_hear" | "partner_price" | "partner_order" | "partner_customer" | "partner_orders" | "partner_cancel")
        }
        Role::Tokens => matches!(cmd, "state" | "version" | "tokens"),
        Role::Owner => matches!(cmd, "version" | "owner_home" | "owner_settle" | "save_duty" | "save_place" | "said_photo" | "owner_menu" | "owner_off" | "set_price" | "save_dish" | "past_bills" | "owner_refund" | "menu_book" | "owner_shop" | "owner_save_shop" | "owner_speak" | "owner_noted"),
        Role::Manager => matches!(cmd, "version" | "manager_home" | "manager_paid"),
        // Always about the person the phone belongs to, see `Known`.
        Role::Staff => matches!(cmd, "version" | "my_day" | "my_check" | "my_undo" | "my_expense" | "my_goods_read" | "my_goods"),
    }
}

/// A device as it is saved.
#[derive(Clone, Debug)]
pub struct Known {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub secret: String,
    /// Whose phone it is. 0 when it is no one person's.
    pub staff: i64,
    /// It has connected once.
    pub used: bool,
}

impl Known {
    /// Who gets the credit for what is done on it. None when people sign in on it themselves.
    pub fn doer(&self) -> Option<i64> {
        match self.role {
            Role::Till => None,
            _ if self.staff > 0 => Some(self.staff),
            Role::Owner => Some(OWNER),
            Role::Manager => Some(MANAGER),
            _ => Some(0),
        }
    }
}

const AI: &str = "ai_key";
const RELAY: &str = "relay";

impl Shop {
    pub fn devices(&self) -> Result<Vec<Known>> {
        let rows = self
            .db
            .prepare_cached("SELECT id, name, role, secret, staff, used FROM devices ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| Ok((r.get::<_, String>(2)?, Known { id: r.get(0)?, name: r.get(1)?, role: Role::Tokens, secret: r.get(3)?, staff: r.get(4)?, used: r.get(5)? })))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(role, k)| Ok(Known { role: serde_json::from_str(&role).map_err(|_| Error::Say("A saved device could not be read".into()))?, ..k }))
            .collect()
    }

    pub fn device(&self, id: &str) -> Result<Option<Known>> {
        Ok(self.devices()?.into_iter().find(|d| d.id == id))
    }

    /// `staff` is whose phone it is. An owner's phone needs the owner's PIN, when there is one.
    pub fn add_device(&mut self, id: &str, name: &str, role: Role, secret: &str, staff: i64, pin: &str) -> Result<()> {
        let mut name = name.trim().to_owned();
        // On a person's phone their job decides what it is for.
        let mut role = role;
        if role.is_phone() && staff > 0 {
            let person = staff::list(&self.db)?.into_iter().find(|p| p.id == staff);
            let person = person.ok_or(Error::Say("Choose whose phone it is. People are added on the Staff page".into()))?;
            role = person.job.phone();
            name = format!("{}'s phone", person.name);
        } else if role == Role::Staff {
            return say("Choose whose phone it is. People are added on the Staff page");
        }
        if role == Role::Owner {
            if !self.has_owner_pin()? {
                return say("Set the owner's PIN first, on the Staff page. Otherwise anybody here could add an owner's phone");
            }
            self.check_owner_pin(pin)?;
        }
        // It takes payments and shows when everybody came.
        if role == Role::Manager {
            self.check_owner_pin(pin)?;
        }
        if name.is_empty() {
            return say("Please type a name, such as Kitchen");
        }
        if self.devices()?.iter().any(|d| d.name.to_lowercase() == name.to_lowercase()) {
            return say(format!("{name} is already in the list"));
        }
        let staff = if role.is_phone() { staff } else { 0 };
        self.db.execute("INSERT INTO devices (id, name, role, secret, staff) VALUES (?, ?, ?, ?, ?)", params![id, name, serde_json::to_string(&role).unwrap(), secret, staff])?;
        Ok(())
    }

    pub fn device_used(&mut self, id: &str) -> Result<()> {
        self.db.execute("UPDATE devices SET used = 1 WHERE id = ? AND NOT used", [id])?;
        Ok(())
    }

    pub fn remove_device(&mut self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM devices WHERE id = ?", [id])?;
        Ok(())
    }

    /// (address, code, this computer's own secret), when the owner's phone may come in from outside.
    pub fn relay(&self) -> Result<Option<(String, String, String)>> {
        let saved: Option<String> = self.db.query_row("SELECT value FROM secrets WHERE name = ?", [RELAY], |r| r.get(0)).optional()?;
        Ok(saved.and_then(|s| serde_json::from_str(&s).ok()))
    }

    /// An empty address turns it off.
    pub fn save_relay(&mut self, address: &str, code: &str, own: &str) -> Result<()> {
        let address = address.trim();
        if address.is_empty() {
            self.db.execute("DELETE FROM secrets WHERE name = ?", [RELAY])?;
            return Ok(());
        }
        // The same room as before, so that phones which know it still find it.
        let own = self.relay()?.map_or(own.to_owned(), |r| r.2);
        self.db.execute("INSERT OR REPLACE INTO secrets VALUES (?, ?)", params![RELAY, serde_json::to_string(&(address, code.trim(), own)).unwrap()])?;
        Ok(())
    }

    pub fn ai_key(&self) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT value FROM secrets WHERE name = ?", [AI], |r| r.get(0)).optional()?)
    }

    /// An empty key removes it.
    pub fn save_ai_key(&mut self, key: &str) -> Result<()> {
        let key = key.trim();
        if key.is_empty() {
            self.db.execute("DELETE FROM secrets WHERE name = ?", [AI])?;
            return Ok(());
        }
        if !key.starts_with("sk-ant-") || key.contains(char::is_whitespace) {
            return say("That does not look like a Claude API key. It starts with sk-ant-");
        }
        self.db.execute("INSERT OR REPLACE INTO secrets VALUES (?, ?)", [AI, key])?;
        Ok(())
    }
}
