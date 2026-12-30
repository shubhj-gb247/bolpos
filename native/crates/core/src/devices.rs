//! The other computers of the restaurant that work through this one, and the key for the online AI.
use crate::{say, Error, Result, Shop};
use bolpos_types::*;
use rusqlite::{params, OptionalExtension};

/// What a device may ask for. Everything else is refused, whatever its screen shows.
pub fn may(role: Role, cmd: &str) -> bool {
    match role {
        // Replacing the whole menu from a file stays at the billing computer.
        Role::Till => cmd != "import_web",
        Role::Kitchen => matches!(cmd, "state" | "version" | "kitchen" | "kot_ready"),
        // `print` is the slip with the order.
        Role::Partner | Role::Kiosk => {
            matches!(cmd, "state" | "version" | "print" | "tokens" | "partner_hear" | "partner_price" | "partner_order" | "partner_customer" | "partner_orders" | "partner_cancel" | "knows_voices" | "ask_counter" | "settle_told")
        }
        Role::Tokens => matches!(cmd, "state" | "version" | "tokens"),
    }
}

const AI: &str = "ai_key";

impl Shop {
    /// (id, name, role, secret)
    pub fn devices(&self) -> Result<Vec<(String, String, Role, String)>> {
        let rows = self
            .db
            .prepare_cached("SELECT id, name, role, secret FROM devices ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(id, name, role, secret)| Ok((id, name, serde_json::from_str(&role).map_err(|_| Error::Say("A saved device could not be read".into()))?, secret)))
            .collect()
    }

    pub fn device(&self, id: &str) -> Result<Option<(Role, String)>> {
        Ok(self.devices()?.into_iter().find(|d| d.0 == id).map(|d| (d.2, d.3)))
    }

    pub fn add_device(&mut self, id: &str, name: &str, role: Role, secret: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return say("Please type a name, such as Kitchen");
        }
        if self.devices()?.iter().any(|d| d.1.to_lowercase() == name.to_lowercase()) {
            return say(format!("{name} is already in the list"));
        }
        self.db.execute("INSERT INTO devices (id, name, role, secret) VALUES (?, ?, ?, ?)", params![id, name, serde_json::to_string(&role).unwrap(), secret])?;
        Ok(())
    }

    pub fn remove_device(&mut self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM devices WHERE id = ?", [id])?;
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
