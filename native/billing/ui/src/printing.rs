//! Thermal printing. Each slip is drawn as a picture here, because the screen already has the Hindi fonts and
//! shapes the letters correctly. The app then sends the picture to the printer.
use super::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

#[derive(Serialize)]
struct PrintArgs {
    printer: String,
    dots: usize,
    slips: Vec<Vec<u8>>,
}

const FONT: &str = "\"Anek Latin\",\"Anek Devanagari\",sans-serif";

struct Pen {
    ctx: CanvasRenderingContext2d,
    wide: f64,
    y: f64,
}

impl Pen {
    fn font(&self, size: f64, weight: u32) {
        self.ctx.set_font(&format!("{weight} {size}px {FONT}"));
    }

    fn width(&self, text: &str) -> f64 {
        self.ctx.measure_text(text).map_or(0.0, |m| m.width())
    }

    fn wrap(&self, text: &str, room: f64) -> Vec<String> {
        let mut out = vec![String::new()];
        for word in text.split_whitespace() {
            let line = out.last_mut().unwrap();
            let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if line.is_empty() || self.width(&longer) <= room { *line = longer } else { out.push(word.to_owned()) }
        }
        out
    }

    fn center(&mut self, text: &str, size: f64, weight: u32) {
        self.font(size, weight);
        for line in self.wrap(text, self.wide) {
            self.y += size * 1.3;
            let _ = self.ctx.fill_text(&line, (self.wide - self.width(&line)) / 2.0, self.y - size * 0.35);
        }
    }

    fn row(&mut self, left: &str, right: &str, size: f64, weight: u32) {
        self.font(size, weight);
        let end = self.width(right);
        let mut lines = self.wrap(left, self.wide - if right.is_empty() { 0.0 } else { end + size * 0.6 }).into_iter();
        self.y += size * 1.35;
        let base = self.y - size * 0.35;
        let _ = self.ctx.fill_text(&lines.next().unwrap_or_default(), 0.0, base);
        let _ = self.ctx.fill_text(right, self.wide - end, base);
        for l in lines {
            self.y += size * 1.35;
            let _ = self.ctx.fill_text(&l, 0.0, self.y - size * 0.35);
        }
    }

    fn rule(&mut self) {
        let mut x = 0.0;
        while x < self.wide {
            self.ctx.fill_rect(x, self.y + 9.0, 8.0, 2.0);
            x += 14.0;
        }
        self.y += 20.0;
    }

    fn slip(&mut self, s: &Slip) {
        self.y = 0.0;
        let kitchen = s.sums.is_empty(); // read from a distance
        self.center(&s.title, if kitchen { 52.0 } else { 38.0 }, 700);
        for h in &s.head {
            self.center(h, 25.0, 500);
        }
        self.rule();
        for (a, b) in &s.rows {
            self.row(a, b, if kitchen { 36.0 } else { 27.0 }, 600);
        }
        self.rule();
        for (i, (a, b)) in s.sums.iter().enumerate() {
            if i + 1 == s.sums.len() { self.row(a, b, 36.0, 800) } else { self.row(a, b, 26.0, 500) }
        }
        if !s.foot.is_empty() {
            self.y += 8.0;
            self.center(&s.foot, 25.0, 500);
        }
        self.y += 10.0;
    }
}

/// Draws a slip and returns it as one bit for each dot.
fn draw(s: &Slip, dots: usize) -> Option<Vec<u8>> {
    let canvas: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(dots as u32);
    canvas.set_height(10);
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let mut pen = Pen { ctx, wide: dots as f64, y: 0.0 };
    pen.slip(s); // once to learn the height
    let high = pen.y.ceil() as u32;
    canvas.set_height(high); // this also clears the picture
    pen.ctx.set_fill_style_str("#fff");
    pen.ctx.fill_rect(0.0, 0.0, dots as f64, high as f64);
    pen.ctx.set_fill_style_str("#000");
    pen.slip(s);
    let px = pen.ctx.get_image_data(0.0, 0.0, dots as f64, high as f64).ok()?.data().0;
    let mut bits = vec![0u8; dots / 8 * high as usize];
    for (i, p) in px.as_chunks::<4>().0.iter().enumerate() {
        if p[0] < 150 {
            bits[i / 8] |= 0x80 >> (i % 8);
        }
    }
    Some(bits)
}

/// Prints on the thermal printer, or opens the system print window when none is chosen.
pub fn print(app: App, slips: Vec<Slip>) {
    let s = app.state.with_untracked(|s| s.settings.clone());
    if s.printer.is_empty() {
        let _ = window().print();
        return;
    }
    spawn_local(async move {
        // Fonts load on first use. Without this the first Hindi slip could come out in another font.
        for f in ["500 25px \"Anek Latin\"", "500 25px \"Anek Devanagari\""] {
            let _ = wasm_bindgen_futures::JsFuture::from(document().fonts().load_with_text(f, "a₹क")).await;
        }
        let dots = if s.narrow { 384 } else { 576 };
        let kept = slips.clone();
        let done = match slips.iter().map(|x| draw(x, dots)).collect::<Option<Vec<_>>>() {
            Some(slips) => call::<()>("print", PrintArgs { printer: s.printer, dots, slips }).await,
            None => Err("The slip could not be drawn".into()),
        };
        if let Err(e) = done {
            // Partner's own window and the printer test have no red bar.
            let bar = document().query_selector(".till").ok().flatten().is_some();
            let Some(first) = kept.first().filter(|s| bar && s.head != [TEST]) else { return app.note.set((e, true)) };
            // The kitchen's ticket matters most: without it nobody cooks.
            let kot = kept.iter().find(|s| s.head.iter().any(|h| h.starts_with("KOT ")));
            let text = match kot {
                Some(s) => format!("The KOT for {} did not print", till::named(&s.title)),
                None if first.title.starts_with("TOKEN") => "The token did not print".into(),
                None => "The bill did not print".into(),
            };
            let kitchen = kot.map(|s| s.title.clone());
            if matches!(app.sheet.get_untracked(), Some(Sheet::Slips(_))) {
                app.sheet.set(None);
            }
            app.trouble.update(|t| t.push(Failed { text, why: e, kitchen, slips: kept }));
        }
    });
}

const TEST: &str = "Printer test";

pub fn printer_sheet(app: App, s: Settings, names: Vec<String>) -> impl IntoView {
    app.note.set(Default::default());
    let (kind, address) = match s.printer.split_once(' ') {
        Some(("net", a)) => ("net".to_owned(), a.to_owned()),
        _ => (s.printer.clone(), String::new()),
    };
    let mut choices = vec![(String::new(), "None: use the system print window".to_owned())];
    choices.extend(names.into_iter().map(|n| (format!("name {n}"), n)));
    choices.push(("net".into(), "Network printer (Wi-Fi or LAN)".into()));
    if !choices.iter().any(|c| c.0 == kind) {
        choices.push((kind.clone(), format!("{} (not found now)", kind.trim_start_matches("name "))));
    }
    let start = kind.clone();
    let (kind, address, narrow, auto) = (RwSignal::new(kind), RwSignal::new(address), RwSignal::new(s.narrow), RwSignal::new(s.auto_print));
    let settings = move || {
        let printer = if kind.get() == "net" { format!("net {}", address.get().trim()) } else { kind.get() };
        Settings { printer, narrow: narrow.get(), auto_print: auto.get(), ..s.clone() }
    };
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        if kind.get() == "net" && address.get().trim().is_empty() {
            app.note.set(("Type the printer's address, such as 192.168.1.50".into(), true));
            return;
        }
        app.act("save_settings", Save { settings: settings() }, move |ok| {
            if ok && !kind.get_untracked().is_empty() {
                let row = |a: &str, b: &str| (a.to_owned(), b.to_owned());
                let test = Slip { title: "BolPOS".into(), head: vec![TEST.into()], rows: vec![row("2 × Masala Chai", "60.00"), row("1 × मसाला डोसा", "90.00")], sums: vec![row("Total", "₹150")], foot: "यह पर्ची साफ़ दिखे तो सब ठीक है".into() };
                print(app, vec![test]);
            }
        });
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Printer"</h2>
            <p>"For 58 mm and 80 mm thermal printers. Install a USB or Bluetooth printer on this computer first."</p>
            <label for="t_which">"Print on"<select id="t_which" on:change:target=move |e| kind.set(e.target().value())>
                {choices.into_iter().map(|(v, name)| view! { <option value=v.clone() selected={v == start}>{name}</option> }).collect_view()}
            </select></label>
            <Show when=move || kind.get() == "net">{field("Printer's address", "t_net", address)}</Show>
            <Show when=move || !kind.get().is_empty()>
                <label class="check" for="t_narrow"><input id="t_narrow" type="checkbox" bind:checked=narrow />"Narrow paper (58 mm)"</label>
                <label class="check" for="t_auto"><input id="t_auto" type="checkbox" bind:checked=auto />"Print tickets and bills by itself"</label>
            </Show>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>{move || if kind.get().is_empty() { "Save" } else { "Save and test" }}</button></div>
        </form>
    }
}
