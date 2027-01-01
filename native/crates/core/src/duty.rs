//! Duty times, attendance, and what the owner's and the staff's phones show.
use crate::{bills::day, moved, note, report, say, staff::said, stock, Error, Result, Shop};
use bolpos_types::*;
use chrono::{DateTime, Datelike, Local, Timelike};
use rusqlite::{params, Connection, OptionalExtension};

/// The restaurant's place, in `secrets`: only this computer reads it.
const PLACE: &str = "place";
/// Somebody who is still in after this long forgot to check out.
const FORGOT: i64 = 16 * 3_600_000;
/// A staff phone lists the goods of today and this many days before.
const GOODS_DAYS: u64 = 6;
/// The same photo again within this time is the same delivery: the phone did not hear the first answer.
const AGAIN: i64 = 3_600_000;
/// How long a check-out can be taken back.
const UNDO: i64 = 10 * 60_000;

fn now() -> i64 {
    Local::now().timestamp_millis()
}

/// Such as "9:05 am".
fn hour(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local).format("%-I:%M %P").to_string()
}

pub(crate) fn week(saved: &str) -> Week {
    serde_json::from_str(saved).unwrap_or_default()
}

/// Metres between two places.
fn apart(a: (f64, f64), b: (f64, f64)) -> i64 {
    let (la, lb) = (a.0.to_radians(), b.0.to_radians());
    let h = ((lb - la) / 2.0).sin().powi(2) + la.cos() * lb.cos() * ((b.1 - a.1).to_radians() / 2.0).sin().powi(2);
    (2.0 * 6_371_000.0 * h.sqrt().min(1.0).asin()).round() as i64
}

/// How far from the restaurant. None when the phone or the shop does not know its place.
fn far(db: &Connection, spot: Option<Spot>) -> Result<Option<i64>> {
    let place: Option<String> = db.query_row("SELECT value FROM secrets WHERE name = ?", [PLACE], |r| r.get(0)).optional()?;
    let place = place.and_then(|p| serde_json::from_str::<(f64, f64)>(&p).ok());
    Ok(spot.zip(place).map(|(s, p)| apart((s.lat, s.lon), p)))
}

fn name(db: &Connection, staff: i64) -> Result<String> {
    db.query_row("SELECT name FROM staff WHERE id = ? AND NOT gone", [staff], |r| r.get(0)).optional()?.ok_or(Error::Say("यह फ़ोन अब किसी स्टाफ़ का नहीं है".into()))
}

/// The visits that began on a day: (row, when they came, when they went, and what is shown).
fn visits(db: &Connection, staff: i64, from: i64, to: i64) -> Result<Vec<(i64, i64, Option<i64>, Visit)>> {
    Ok(db
        .prepare_cached("SELECT id, came, went, came_far, went_far FROM attendance WHERE staff = ? AND came >= ? AND came < ? ORDER BY came")?
        .query_map([staff, from, to], |r| {
            let (came, went): (i64, Option<i64>) = (r.get(1)?, r.get(2)?);
            let forgot = went.is_none() && now() - came > FORGOT;
            Ok((r.get(0)?, came, went, Visit { came: hour(came), went: went.map(hour), forgot, came_far: r.get(3)?, went_far: r.get(4)? }))
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// The visit that is still going on, also when it began before midnight.
fn inside(db: &Connection, staff: i64) -> Result<Option<i64>> {
    Ok(db.query_row("SELECT id FROM attendance WHERE staff = ? AND went IS NULL AND came > ? ORDER BY came DESC LIMIT 1", [staff, now() - FORGOT], |r| r.get(0)).optional()?)
}

impl Shop {
    /// Everybody's duty and attendance on one day.
    fn team(&self, back: u64) -> Result<Vec<Person>> {
        let d = day(back);
        let weekday = (Local::now().date_naive() - chrono::Days::new(back)).weekday().num_days_from_monday() as usize;
        let people = self
            .db
            .prepare_cached("SELECT id, name, duty FROM staff WHERE NOT gone ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?
            .collect::<rusqlite::Result<Vec<(i64, String, String)>>>()?;
        people
            .into_iter()
            .map(|(id, name, duty)| {
                let week = week(&duty);
                let today = week[weekday];
                let seen = visits(&self.db, id, d.from, d.to)?;
                // Minutes after midnight when they came, or now while they have not.
                let at = match seen.first() {
                    Some(v) => (v.1 - d.from) / 60_000,
                    None if back == 0 => i64::from(Local::now().hour() * 60 + Local::now().minute()),
                    None => 0,
                };
                let late = today.map_or(0, |(start, _)| (at - start).max(0));
                Ok(Person { id, name, week, today, late, now_in: back == 0 && inside(&self.db, id)?.is_some(), visits: seen.into_iter().map(|v| v.3).collect() })
            })
            .collect()
    }

    /// Everything on the owner's phone, for today or an earlier day.
    pub fn owner_home(&self, back: u64) -> Result<OwnerHome> {
        let d = day(back);
        let mut hours = [0; 24];
        let paid = self
            .db
            .prepare_cached("SELECT paid_at, total FROM orders WHERE bill_no IS NOT NULL AND paid_at >= ? AND paid_at < ?")?
            .query_map([d.from, d.to], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(i64, Paise)>>>()?;
        for (at, total) in paid {
            hours[((at - d.from) / 3_600_000).clamp(0, 23) as usize] += total;
        }
        let wasted = self
            .db
            .prepare_cached("SELECT -SUM(s.qty), i.cost FROM stock_moves s JOIN ingredients i ON i.id = s.ing WHERE s.why = ? AND s.at >= ? AND s.at < ? GROUP BY i.id")?
            .query_map(params![StockMove::Wasted.label(), d.from, d.to], |r| Ok(stock::value(r.get(0)?, r.get(1)?)))?
            .sum::<rusqlite::Result<Paise>>()?;
        let state = self.state()?;
        Ok(OwnerHome {
            shop: state.settings.name,
            time: hour(now()),
            report: self.report(back)?,
            hours: hours.to_vec(),
            wasted,
            open: state.orders.iter().filter(|o| !o.lines.is_empty()).map(|o| (o.label.clone(), o.totals.total)).collect(),
            team: self.team(back)?,
            waiting: self.goods_waiting()?,
            stock: self.stock()?,
            has_place: far(&self.db, Some(Spot::default()))?.is_some(),
        })
    }

    /// The owner's own phone needs no PIN: the billing computer asked for it when the phone was added.
    pub fn owner_settle(&mut self, id: i64, keep: bool) -> Result<Outcome> {
        self.act(|tx| note::settle(tx, id, keep))
    }

    pub fn save_duty(&mut self, id: i64, week: Week) -> Result<Outcome> {
        if week.iter().flatten().any(|(a, b)| !(0..1440).contains(a) || b <= a || *b > 1440) {
            return say("Duty must end after it starts, on the same day");
        }
        self.act(|tx| {
            let name = name(tx, id)?;
            tx.execute("UPDATE staff SET duty = ? WHERE id = ?", params![serde_json::to_string(&week).unwrap_or_default(), id])?;
            Ok(Outcome { note: format!("{name}'s duty is saved"), ..Default::default() })
        })
    }

    /// Where the restaurant is: where the owner stands now.
    pub fn save_place(&mut self, spot: Spot) -> Result<Outcome> {
        if spot.sure > 100.0 {
            return say(format!("The phone knows its place only to {} metres. Go near a window or outside, and try again", spot.sure.round()));
        }
        self.act(|tx| {
            tx.execute("INSERT OR REPLACE INTO secrets VALUES (?, ?)", params![PLACE, serde_json::to_string(&(spot.lat, spot.lon)).unwrap_or_default()])?;
            Ok(Outcome { note: "The restaurant's place is saved".into(), ..Default::default() })
        })
    }

    /// One staff member's own page.
    pub fn my_day(&self, staff: i64) -> Result<MyDay> {
        let d = day(0);
        let mut seen = visits(&self.db, staff, d.from, d.to)?;
        let open = inside(&self.db, staff)?;
        // A night shift that began yesterday.
        if let Some(id) = open.filter(|id| !seen.iter().any(|v| v.0 == *id)) {
            seen = visits(&self.db, staff, now() - FORGOT, d.to)?.into_iter().filter(|v| v.0 == id).chain(seen).collect();
        }
        Ok(MyDay {
            name: name(&self.db, staff)?,
            week: week(&self.db.query_row("SELECT duty FROM staff WHERE id = ?", [staff], |r| r.get::<_, String>(0))?),
            weekday: Local::now().weekday().num_days_from_monday() as usize,
            now_in: open.is_some(),
            minutes: seen.iter().filter(|v| !v.3.forgot).map(|v| (v.2.unwrap_or_else(now) - v.1) / 60_000).sum(),
            can_undo: open.is_none() && seen.last().and_then(|v| v.2).is_some_and(|at| now() - at < UNDO),
            visits: seen.into_iter().map(|v| v.3).collect(),
            spent: self
                .db
                .prepare_cached("SELECT id, what, amount, mode, fixed FROM expenses WHERE staff = ? AND at >= ? ORDER BY id DESC")?
                .query_map([staff, d.from], |r| Ok(Expense { id: r.get(0)?, what: r.get(1)?, amount: r.get(2)?, mode: r.get(3)?, fixed: r.get(4)?, who: String::new() }))?
                .collect::<rusqlite::Result<_>>()?,
            goods: said(&self.db, &format!("s.staff = ?1 AND s.at >= {} AND EXISTS (SELECT 1 FROM photos WHERE said = s.id)", day(GOODS_DAYS).from), staff)?,
        })
    }

    /// Check-in, or check-out for somebody who is in. `leave` is what the button said, so a second tap does nothing.
    pub fn my_check(&mut self, staff: i64, leave: bool, spot: Option<Spot>) -> Result<Outcome> {
        self.act(|tx| {
            name(tx, staff)?;
            let far = far(tx, spot)?;
            match (inside(tx, staff)?, leave) {
                (None, false) => tx.execute("INSERT INTO attendance (staff, came, came_far) VALUES (?, ?, ?)", params![staff, now(), far])?,
                (Some(id), true) => tx.execute("UPDATE attendance SET went = ?, went_far = ? WHERE id = ?", params![now(), far, id])?,
                _ => 0,
            };
            Ok(Outcome::default())
        })
    }

    /// Takes back a check-out that was just made.
    pub fn my_undo(&mut self, staff: i64) -> Result<Outcome> {
        self.act(|tx| {
            let done = tx.execute(
                "UPDATE attendance SET went = NULL, went_far = NULL WHERE id = (SELECT id FROM attendance WHERE staff = ?1 ORDER BY came DESC LIMIT 1) AND went > ?2",
                [staff, now() - UNDO],
            )?;
            if done == 0 {
                return say("अब इसे वापस नहीं ले सकते");
            }
            Ok(Outcome::default())
        })
    }

    /// "दस किलो प्याज": what came in, for the staff member to check. On this page the word "came" may be left out.
    pub fn my_goods_read(&self, text: &str) -> Result<Vec<StockSaid>> {
        let stock = stock::all(&self.db)?;
        let read = |t: &str| moved::read_stock(t, &stock);
        let found = match read(text) {
            Ok(Some(moved::Said::Moved(m, _))) => m,
            _ => match read(&format!("{text} आया")) {
                Ok(Some(moved::Said::Moved(m, _))) => m,
                _ => return say("समझ नहीं आया। ऐसे लिखें: दस किलो प्याज, पाँच लीटर दूध"),
            },
        };
        if found.iter().any(|m| m.kind != StockMove::Received) {
            return say("यहाँ सिर्फ़ आया हुआ सामान लिखें");
        }
        Ok(found)
    }

    /// Goods that came in, with a photo of the bill. Without a bill it is a photo of the goods, and the owner decides.
    /// What the owner told by voice and then checked. Goods without a bill need nobody else's yes.
    pub fn owner_noted(&mut self, noted: &Noted, photo: &str, no_bill: bool) -> Result<Outcome> {
        let done = self.save_noted(noted, photo, no_bill)?;
        if !no_bill || !noted.moves.iter().any(|m| m.kind == StockMove::Received) {
            return Ok(done);
        }
        let id = self.db.query_row("SELECT MAX(id) FROM said", [], |r| r.get(0))?;
        self.owner_settle(id, true)
    }

    pub fn my_goods(&mut self, staff: i64, text: &str, moves: Vec<StockSaid>, paid: Paise, photo: &str, no_bill: bool) -> Result<Outcome> {
        name(&self.db, staff)?;
        if moves.is_empty() || moves.iter().any(|m| m.kind != StockMove::Received || m.qty <= 0) {
            return say("क्या आया और कितना, यह लिखें");
        }
        if photo.is_empty() {
            return say(if no_bill { "सामान की फोटो लगाएँ" } else { "बिल की फोटो लगाएँ" });
        }
        let twice: bool = self.db.query_row("SELECT EXISTS (SELECT 1 FROM photos p JOIN said s ON s.id = p.said WHERE s.staff = ? AND s.at > ? AND p.jpeg = ?)", params![staff, now() - AGAIN, photo], |r| r.get(0))?;
        if twice {
            return Ok(Outcome { note: "यह सामान पहले ही पहुँच गया है".into(), ..Default::default() });
        }
        let done = self.save_noted(&Noted { text: text.trim().to_owned(), what: String::new(), amount: paid, moves, staff }, photo, no_bill)?;
        Ok(Outcome { note: if no_bill { "भेज दिया। मालिक के हाँ कहने पर स्टॉक में जुड़ेगा" } else { "स्टॉक में जुड़ गया" }.into(), ..done })
    }

    /// The team today, Partner's orders and the stock. No sales and no costs.
    pub fn manager_home(&self) -> Result<ManagerHome> {
        Ok(ManagerHome {
            shop: self.state()?.settings.name,
            time: hour(now()),
            team: self.team(0)?,
            orders: self.partner_orders()?.into_iter().filter(|o| !o.paid).collect(),
            stock: self.stock()?.into_iter().map(|i| Ingredient { cost: 0, ..i }).collect(),
        })
    }

    /// The manager has seen the money for an order from Partner. The kitchen gets it now.
    pub fn manager_paid(&mut self, id: i64, expected: Paise) -> Result<Outcome> {
        let Some(o) = self.partner_orders()?.into_iter().find(|o| o.id == id) else { return say("This order was cancelled") };
        if o.paid {
            return Ok(Outcome { note: format!("Order {} is already paid", o.key), ..Default::default() });
        }
        let mode = if o.how == PayMode::Upi.label() { PayMode::Upi } else { PayMode::Cash };
        self.pay(&o.key, &[(mode, expected)], expected, None)
    }

    /// The menu on the owner's phone, also what is switched off.
    pub fn owner_menu(&self) -> Result<Vec<MenuItem>> {
        Ok(self.state()?.menu)
    }

    pub fn owner_off(&mut self, id: i64, off: bool) -> Result<Outcome> {
        self.act(|tx| {
            let Some(name) = tx.query_row("UPDATE menu SET off = ? WHERE id = ? AND NOT gone RETURNING name", params![off, id], |r| r.get::<_, String>(0)).optional()? else { return say("That dish is not on the menu any more") };
            Ok(Outcome { note: format!("{name} is {}", if off { "switched off" } else { "on sale again" }), ..Default::default() })
        })
    }

    /// `refunded` is what the phone showed as given back so far, so that a repeated tap does not pay twice.
    pub fn owner_refund(&mut self, id: i64, amount: Paise, mode: PayMode, why: &str, refunded: Paise) -> Result<Outcome> {
        let now: Paise = self.db.query_row("SELECT COALESCE(-SUM(amount), 0) FROM payments WHERE order_id = ? AND amount < 0", [id], |r| r.get(0))?;
        if now != refunded {
            return say("This bill was already refunded a moment ago. Please look at it again");
        }
        self.refund(id, amount, mode, why)
    }

    pub fn owner_shop(&self) -> Result<Settings> {
        Ok(self.state()?.settings)
    }

    /// Where customers' money goes and the printer can only be changed at the billing computer.
    pub fn owner_save_shop(&mut self, new: Settings) -> Result<Outcome> {
        let old = self.state()?.settings;
        self.save_settings(Settings { upi: old.upi, printer: old.printer, narrow: old.narrow, auto_print: old.auto_print, ..new })
    }

    pub fn my_expense(&mut self, staff: i64, what: &str, amount: Paise) -> Result<Outcome> {
        self.act(|tx| {
            name(tx, staff)?;
            let row = report::expense(tx, what, amount, PayMode::Cash)?;
            tx.execute("UPDATE expenses SET staff = ? WHERE id = ?", [staff, row])?;
            Ok(Outcome { note: format!("{} का खर्चा लिख लिया", rupees(amount)), ..Default::default() })
        })
    }
}

#[test]
fn metres() {
    // One thousandth of a degree north is 111 metres everywhere.
    assert_eq!(apart((28.6, 77.2), (28.601, 77.2)), 111);
    assert_eq!(apart((28.6, 77.2), (28.6, 77.2)), 0);
}
