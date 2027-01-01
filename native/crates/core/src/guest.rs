//! QR scan and order: a customer opens the table's link on their own phone and sends an order. It waits until
//! somebody at the counter accepts it. The pages are plain HTML, so they open at once on any phone.
use crate::{change, clock_ms, label, menu_names, say, send_kot, settings, Result, Shop};
use bolpos_types::*;
use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};

/// More than this from one table must be answered first, so that nobody can bury the counter.
const MOST_WAITING: i64 = 3;
const HOUR: i64 = 3_600_000;

/// What a customer's phone gets back.
#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Html(u16, String),
    /// Go to this address, so that loading the page again does not order twice.
    Go(String),
}

fn safe(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// `body` is HTML already, the rest is not.
fn page(shop: &str, title: &str, refresh: u32, body: &str) -> String {
    let refresh = if refresh > 0 { format!("<meta http-equiv=\"refresh\" content=\"{refresh}\">") } else { String::new() };
    // Piece by piece, so that a dish named "{body}" stays a name.
    let mut out = String::new();
    let mut rest = include_str!("guest.html");
    for (mark, text) in [("{refresh}", refresh), ("{title}", safe(title)), ("{shop}", safe(shop)), ("{title}", safe(title)), ("{body}", body.to_owned())] {
        let (before, after) = rest.split_once(mark).unwrap_or((rest, ""));
        out += before;
        out += &text;
        rest = after;
    }
    out + rest
}

/// The page for a wrong link, or when the restaurant does not answer.
pub fn guest_sorry(text: &str) -> String {
    page("BolPOS", "Please order at the counter", 0, &format!("<section><p>{}</p></section>", safe(text)))
}

/// `item_4=2&once=ab`: only what this page sends, all of it plain letters and figures.
fn form(body: &str) -> impl Iterator<Item = (&str, &str)> {
    body.split('&').filter_map(|p| p.split_once('='))
}

const SCRIPT: &str = r#"<script>
var f=document.forms[0],b=f.querySelector('.big'),q=[].slice.call(f.querySelectorAll('input[type=number]'));
function sum(){var n=0,t=0;q.forEach(function(i){var v=Math.max(0,Math.min(20,parseInt(i.value)||0));n+=v;t+=v*i.dataset.p});
b.disabled=!n;b.textContent=n?'Send order: '+n+(n>1?' items, ₹':' item, ₹')+(t/100).toLocaleString('en-IN'):'Choose something first'}
q.forEach(function(i){[['−',-1,i],['+',1,i.nextSibling]].forEach(function(x){var k=document.createElement('button');k.type='button';k.textContent=x[0];
k.setAttribute('aria-label',(x[1]>0?'One more ':'One less ')+i.dataset.n);k.onclick=function(){i.value=Math.max(0,Math.min(20,(parseInt(i.value)||0)+x[1]))||'';sum()};i.parentNode.insertBefore(k,x[2])});i.oninput=sum});
f.onsubmit=function(){setTimeout(function(){b.disabled=true;b.textContent='Sending…'},0)};window.onpageshow=sum;sum()</script>"#;

impl Shop {
    pub fn guest_on(&self) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS (SELECT 1 FROM guest_tables)", [], |r| r.get(0))?)
    }

    /// Each table with the code in its link. Turns it on, or adds the tables that are new.
    pub fn guest_tables(&mut self) -> Result<Vec<(String, String)>> {
        let n = settings(&self.db)?.tables;
        let tx = self.db.transaction()?;
        for t in 1..=n {
            tx.execute("INSERT OR IGNORE INTO guest_tables VALUES (?, lower(hex(randomblob(8))))", [format!("T{t}")])?;
        }
        tx.commit()?;
        let mut all = Vec::new();
        for t in 1..=n {
            all.push(self.db.query_row("SELECT key, code FROM guest_tables WHERE key = ?", [format!("T{t}")], |r| Ok((r.get(0)?, r.get(1)?)))?);
        }
        Ok(all)
    }

    /// The printed QRs stop working for good. Turning it on again makes new ones.
    pub fn guest_stop(&mut self) -> Result<()> {
        self.db.execute_batch("DELETE FROM guest_tables; UPDATE guest_orders SET state = 2 WHERE state = 0;")?;
        Ok(())
    }

    /// Answers a customer's phone. `path` is `<table's code>` or `<table's code>/<order's code>`, and `base` comes before it.
    pub fn guest(&mut self, base: &str, path: &str, sent: Option<&str>) -> Page {
        match self.guest_page(base, path, sent) {
            Ok(p) => p,
            Err(e) => Page::Html(500, guest_sorry(&format!("Something went wrong. {e}"))),
        }
    }

    fn guest_page(&mut self, base: &str, path: &str, sent: Option<&str>) -> Result<Page> {
        let (code, order) = path.split_once('/').unwrap_or((path, ""));
        let table: Option<String> = self.db.query_row("SELECT key FROM guest_tables WHERE code = ?", [code], |r| r.get(0)).optional()?;
        let s = settings(&self.db)?;
        let known = table.filter(|t| t[1..].parse::<i64>().is_ok_and(|n| n <= s.tables));
        let Some(key) = known else { return Ok(Page::Html(404, guest_sorry("This QR code is not used any more."))) };
        if !order.is_empty() {
            return self.guest_status(&s, &key, base, code, order);
        }
        let Some(body) = sent else { return self.guest_menu(&s, &key, "", &[]) };
        let once = form(body).find(|p| p.0 == "once").map_or("", |p| p.1);
        let wanted: Vec<(i64, i64)> = form(body).filter_map(|(k, v)| Some((k.strip_prefix("item_")?.parse().ok()?, v.parse().ok()?))).filter(|i: &(i64, i64)| i.1 > 0).collect();
        match self.guest_order(&key, once, &wanted) {
            Ok(()) => Ok(Page::Go(format!("{base}{code}/{once}"))),
            // The choice stays on the page.
            Err(crate::Error::Say(e)) => self.guest_menu(&s, &key, &e, &wanted),
            Err(e) => Err(e),
        }
    }

    fn guest_order(&mut self, key: &str, once: &str, items: &[(i64, i64)]) -> Result<()> {
        if once.len() != 20 || !once.bytes().all(|b| b.is_ascii_hexdigit()) {
            return say("Please send the order again");
        }
        if self.db.query_row("SELECT 1 FROM guest_orders WHERE code = ?", [once], |_| Ok(())).optional()?.is_some() {
            return Ok(()); // sent twice
        }
        if items.is_empty() {
            return say("Choose something first");
        }
        if items.len() > 60 || items.iter().any(|i| i.1 > 20) {
            return say("For more than 20 of one dish please ask our staff");
        }
        let menu = self.state()?.menu;
        for (id, _) in items {
            match menu.iter().find(|m| m.id == *id) {
                Some(m) if m.off || m.out => return say(format!("Sorry, {} has just run out", m.name)),
                Some(_) => {}
                None => return say("Sorry, one of the dishes is no longer on the menu"),
            }
        }
        let waiting: i64 = self.db.query_row("SELECT COUNT(*) FROM guest_orders WHERE key = ? AND state = 0", [key], |r| r.get(0))?;
        if waiting >= MOST_WAITING {
            return say("Your earlier orders are still waiting at the counter. Please ask our staff");
        }
        let now = Local::now().timestamp_millis();
        self.db.execute("INSERT INTO guest_orders (code, key, items, at) VALUES (?, ?, ?, ?)", params![once, key, serde_json::to_string(items).unwrap(), now])?;
        Ok(())
    }

    fn guest_menu(&self, s: &Settings, key: &str, wrong: &str, chosen: &[(i64, i64)]) -> Result<Page> {
        let menu: Vec<MenuItem> = self.state()?.menu.into_iter().filter(|m| !m.off && !m.out).collect();
        let once: String = self.db.query_row("SELECT lower(hex(randomblob(10)))", [], |r| r.get(0))?;
        let mut cats: Vec<&str> = Vec::new();
        menu.iter().for_each(|m| if !cats.contains(&m.cat.as_str()) { cats.push(&m.cat) });
        let mut b = format!("<form method=\"post\"><input type=\"hidden\" name=\"once\" value=\"{once}\">");
        if !wrong.is_empty() {
            b += &format!("<section><p class=\"bad\" role=\"alert\">{}</p></section>", safe(wrong));
        }
        for c in &cats {
            b += &format!("<section><h2>{}</h2>", safe(c));
            for m in menu.iter().filter(|m| m.cat == *c) {
                let had = chosen.iter().find(|i| i.0 == m.id).map_or(String::new(), |i| i.1.to_string());
                let (id, name) = (m.id, safe(&m.name));
                b += &format!("<div class=\"d\"><label for=\"i{id}\">{name}<small>{}</small></label><input id=\"i{id}\" name=\"item_{id}\" type=\"number\" inputmode=\"numeric\" min=\"0\" max=\"20\" placeholder=\"0\" value=\"{had}\" data-p=\"{}\" data-n=\"{name}\"></div>", rupees(m.price), m.price);
            }
            b += "</section>";
        }
        if menu.is_empty() {
            b += "<section><p>Nothing is on sale right now.</p></section>";
        }
        b += &format!("<section><p>{}Our counter confirms every order first. You pay at the end, as usual.</p></section>", if s.prices_include_gst { "" } else { "GST is added to these prices. " });
        b += &format!("<div class=\"send\"><button class=\"big\">Send order</button></div></form>{SCRIPT}");
        Ok(Page::Html(200, page(&s.name, &format!("Table {}", &key[1..]), 0, &b)))
    }

    fn guest_status(&self, s: &Settings, key: &str, base: &str, code: &str, order: &str) -> Result<Page> {
        let found = self.db.query_row("SELECT items, state FROM guest_orders WHERE code = ? AND key = ?", [order, key], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).optional()?;
        let Some((items, state)) = found else { return Ok(Page::Html(404, guest_sorry("This order was not found."))) };
        let (title, text, again) = match state {
            0 => ("Order sent", "Waiting for the counter to confirm it. This page changes by itself.", 5),
            1 => ("Order confirmed", "The kitchen has it. You pay at the end, as usual.", 0),
            _ => ("Not confirmed", "Sorry, the counter could not take this order. Please ask our staff.", 0),
        };
        let items: Vec<(i64, i64)> = serde_json::from_str(&items).unwrap_or_default();
        let mut b = format!("<section><p>{text}</p>");
        if let Ok(o) = self.partner_price(&items) {
            o.lines.iter().for_each(|l| b += &format!("<div class=\"r\"><span>{} × {}</span><span>{}</span></div>", l.qty, safe(&l.name), rupees(l.amount)));
            b += &format!("<div class=\"r\"><b>Total with GST</b><b>{}</b></div>", rupees(o.totals.total));
        }
        b += &format!("</section><section><a class=\"big\" href=\"{base}{code}\">Order something more</a></section>");
        Ok(Page::Html(200, page(&format!("{}, table {}", s.name, &key[1..]), title, again, &b)))
    }

    /// What waits at the counter, the oldest first.
    pub fn guest_waiting(&self) -> Result<Vec<GuestOrder>> {
        let rows = self
            .db
            .prepare_cached("SELECT id, key, items, at FROM guest_orders WHERE state = 0 ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<Vec<(i64, String, String, i64)>>>()?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let names = menu_names(&self.db)?;
        rows.into_iter()
            .map(|(id, key, items, at)| {
                let items: Vec<(i64, i64)> = serde_json::from_str(&items).unwrap_or_default();
                let list = items.iter().map(|(i, n)| format!("{n} × {}", names.iter().find(|m| m.id == *i).and_then(|m| m.names.first()).map_or("a dish that is gone", String::as_str))).collect::<Vec<_>>().join(", ");
                Ok(GuestOrder { id, label: label(&key), items: list, total: self.partner_price(&items).map_or(0, |o| o.totals.total), time: clock_ms(at) })
            })
            .collect()
    }

    /// Accepting puts it on the table's bill and tells the kitchen.
    pub fn guest_settle(&mut self, id: i64, accept: bool) -> Result<Outcome> {
        self.act(|tx| {
            let Some((key, items)) = one(tx, id)? else { return say("This order was already answered") };
            tx.execute("UPDATE guest_orders SET state = ? WHERE id = ?", params![if accept { 1 } else { 2 }, id])?;
            // Old ones are of no use to anybody.
            tx.execute("DELETE FROM guest_orders WHERE state > 0 AND at < ?", [Local::now().timestamp_millis() - 24 * HOUR])?;
            if !accept {
                return Ok(Outcome { note: format!("The order from {} was refused", label(&key)), ..Default::default() });
            }
            for (item, n) in items {
                change(tx, &key, item, n)?;
            }
            let slips = send_kot(tx, &key)?.map(|k| k.1).into_iter().collect();
            Ok(Outcome { note: format!("The order from {} is in the kitchen", label(&key)), slips, ..Default::default() })
        })
    }
}

fn one(db: &Connection, id: i64) -> Result<Option<(String, Vec<(i64, i64)>)>> {
    let found = db.query_row("SELECT key, items FROM guest_orders WHERE id = ? AND state = 0", [id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?))).optional()?;
    Ok(found.map(|(key, items)| (key, serde_json::from_str(&items).unwrap_or_default())))
}
