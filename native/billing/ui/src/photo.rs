//! A supplier's bill from a photo: the online AI reads it, a person checks every line, and then it goes in stock.
use super::{bills::{choice, MODES}, stock::{amount, HOW}, *};
use wasm_bindgen_futures::JsFuture;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap};

#[derive(Serialize)]
struct Photo {
    photo: String,
}
#[derive(Serialize)]
struct BillArgs {
    bill: SupplierBill,
    paid: Paise,
    mode: PayMode,
    said: String,
    staff: i64,
    photo: String,
}

/// Large enough for small print, and quick to send.
const LONGEST: f64 = 2400.0;

/// As a JPEG data address, not longer than this.
fn jpeg(map: &ImageBitmap, longest: f64, quality: f64) -> Option<String> {
    let (w, h) = (map.width() as f64, map.height() as f64);
    let by = (longest / w.max(h)).min(1.0);
    let canvas: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width((w * by) as u32);
    canvas.set_height((h * by) as u32);
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    ctx.draw_image_with_image_bitmap_and_dw_and_dh(map, 0.0, 0.0, w * by, h * by).ok()?;
    canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &quality.into()).ok()
}

/// A photo twice, as JPEG data addresses: large to be read, and small to be kept.
#[derive(Clone, PartialEq)]
pub struct Shot {
    big: String,
    small: String,
}

impl Shot {
    pub fn base64_small(&self) -> String {
        self.small.split_once(',').map(|p| p.1.to_owned()).unwrap_or_default()
    }

    /// From a file or from the camera.
    async fn of(image: js_sys::Promise) -> Option<Shot> {
        let map: ImageBitmap = JsFuture::from(image).await.ok()?.dyn_into().ok()?;
        Some(Shot { big: jpeg(&map, LONGEST, 0.88)?, small: jpeg(&map, 1400.0, 0.7)? })
    }
}

/// Reads the bill, for the sheet where it is checked. `said` is what was told by voice before.
pub async fn read(shot: Shot, said: Option<(Noted, Vec<Staff>)>) -> Result<Sheet, String> {
    let photo = shot.big.split_once(',').map(|p| p.1.to_owned()).unwrap_or_default();
    let bill = call::<SupplierBill>("read_bill", Photo { photo }).await?;
    let stock = call::<Vec<Ingredient>>("stock", Nothing {}).await?;
    let vendors = call::<Buying>("buying", Nothing {}).await?.vendors;
    Ok(Sheet::Check(bill, shot, stock, vendors, said))
}

/// Choosing a photo, or taking one with the camera of this computer.
pub fn picture(app: App, shot: RwSignal<Option<Shot>>) -> impl IntoView {
    let video = NodeRef::<html::Video>::new();
    let live = RwSignal::new_local(None::<web_sys::MediaStream>);
    let stop = move || {
        if let Some(Some(s)) = live.try_update(|l| l.take()) {
            s.get_tracks().iter().for_each(|t| t.unchecked_into::<web_sys::MediaStreamTrack>().stop());
        }
    };
    on_cleanup(stop);
    Effect::new(move |_| {
        if let (Some(v), Some(s)) = (video.get(), live.get()) {
            v.set_src_object(Some(&s));
            let _ = v.play();
        }
    });
    let keep = move |image: Result<js_sys::Promise, JsValue>| {
        spawn_local(async move {
            let done = match image {
                Ok(p) => Shot::of(p).await,
                Err(_) => None,
            };
            stop();
            match done {
                Some(s) => {
                    app.note.set(Default::default());
                    shot.try_set(Some(s));
                }
                None => app.note.set(("That could not be opened as a photo. Use a JPG or PNG".into(), true)),
            }
        });
    };
    let choose = move |e: leptos::ev::Event| {
        if let Some(f) = event_target::<web_sys::HtmlInputElement>(&e).files().and_then(|f| f.get(0)) {
            keep(window().create_image_bitmap_with_blob(&f));
        }
    };
    let camera = move |_| {
        spawn_local(async move {
            let want = web_sys::MediaStreamConstraints::new();
            let size = js_sys::Object::new();
            for (side, n) in [("width", 1920), ("height", 1080)] {
                let ideal = js_sys::Object::new();
                let _ = (js_sys::Reflect::set(&ideal, &"ideal".into(), &n.into()), js_sys::Reflect::set(&size, &side.into(), &ideal));
            }
            want.set_video(&size);
            let stream = match window().navigator().media_devices().and_then(|m| m.get_user_media_with_constraints(&want)) {
                Ok(p) => JsFuture::from(p).await.ok().and_then(|s| s.dyn_into::<web_sys::MediaStream>().ok()),
                Err(_) => None,
            };
            match stream {
                // The sheet may be closed by now, and the camera must not stay on.
                Some(s) => if shot.is_disposed() { s.get_tracks().iter().for_each(|t| t.unchecked_into::<web_sys::MediaStreamTrack>().stop()) } else { live.set(Some(s)) },
                None => app.note.set(("The camera could not be opened. Choose a photo instead".into(), true)),
            }
        });
    };
    let snap = move |_| {
        if let Some(v) = video.get() {
            keep(window().create_image_bitmap_with_html_video_element(&v));
        }
    };
    view! {
        <div class="stack shoot">
            {move || if live.with(|l| l.is_some()) {
                view! { <video node_ref=video autoplay=true muted=true></video><button type="button" class="quiet" on:click=snap>"Take the photo"</button> }.into_any()
            } else if let Some(s) = shot.get() {
                view! { <div class="photo kept"><img src=s.small alt="The photo you added" /></div><button type="button" class="link" on:click=move |_| shot.set(None)>"Another photo"</button> }.into_any()
            } else {
                view! {
                    <div class="pair"><label for="b_file">"Photo"<input id="b_file" type="file" accept="image/*" on:change=choose /></label>
                    <button type="button" class="quiet" on:click=camera>"Use the camera"</button></div>
                }.into_any()
            }}
        </div>
    }
}

/// The button on the Buy page.
pub fn ask(app: App) {
    spawn_local(async move {
        match call::<bool>("has_ai_key", Nothing {}).await {
            Ok(true) => app.sheet.set(Some(Sheet::Photo)),
            Ok(false) if devices::role().is_none() => app.sheet.set(Some(Sheet::Ai(false))),
            Ok(false) => app.note.set(("Add your AI key on the billing computer first: Settings, Online AI".into(), true)),
            Err(e) => app.note.set((e, true)),
        }
    });
}

pub fn photo_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let shot = RwSignal::new(None::<Shot>);
    let busy = RwSignal::new(false);
    let read = move |e: SubmitEvent| {
        e.prevent_default();
        let Some(shot) = shot.get() else {
            app.note.set(("Add the photo first".into(), true));
            return;
        };
        app.note.set(Default::default());
        busy.set(true);
        spawn_local(async move {
            let done = self::read(shot, None).await;
            busy.try_set(false);
            // The person may have gone on to something else meanwhile.
            if app.sheet.get_untracked() == Some(Sheet::Photo) {
                match done {
                    Ok(sheet) => app.sheet.set(Some(sheet)),
                    Err(e) => app.note.set((e, true)),
                }
            }
        });
    };
    view! {
        <form class="stack" on:submit=read>
            <h2>"Bill photo"</h2>
            <p>"Take the photo from above, in good light, with the whole bill in it. Printed and handwritten bills both work, in Hindi or English."</p>
            <p>"The photo goes to the online AI. You check every line before the stock changes."</p>
            {picture(app, shot)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=busy>{move || if busy.get() { "Reading, up to a minute…" } else { "Read it" }}</button></div>
        </form>
    }
}

#[derive(Clone, Copy)]
struct Row {
    /// -1 is left out, 0 a new ingredient.
    ing: RwSignal<i64>,
    name: RwSignal<String>,
    unit: RwSignal<String>,
    qty: RwSignal<String>,
    price: RwSignal<String>,
    expires: RwSignal<String>,
}

pub fn check_sheet(app: App, bill: SupplierBill, shot: Shot, stock: Vec<Ingredient>, vendors: Vec<Vendor>, said: Option<(Noted, Vec<Staff>)>) -> impl IntoView {
    app.note.set(Default::default());
    // 0 stays empty, so that it is typed and not overlooked.
    let number = |n: i64, places| RwSignal::new(if n == 0 { String::new() } else { plain(n, places) });
    let rows: Vec<(BillLine, Row)> = bill
        .lines
        .into_iter()
        .map(|l| {
            let row = Row { ing: RwSignal::new(l.ing), name: RwSignal::new(l.name.clone()), unit: RwSignal::new(l.unit.clone()), qty: number(l.qty, 3), price: number(l.price, 2), expires: RwSignal::new(String::new()) };
            (l, row)
        })
        .collect();
    let forms: Vec<Row> = rows.iter().map(|r| r.1).collect();
    let (seller, vendor_name, no, total) = (RwSignal::new(bill.vendor.to_string()), RwSignal::new(bill.vendor_name), RwSignal::new(bill.no), number(bill.total, 2));
    let said = said.map(|s| s.0);
    let (paid, mode) = (RwSignal::new(said.as_ref().filter(|n| n.amount > 0).map(|n| plain(n.amount, 2)).unwrap_or_default()), RwSignal::new(PayMode::Cash));
    let (words, staff, small) = said.as_ref().map_or((String::new(), 0, shot.base64_small()), |n| (n.text.clone(), n.staff, shot.base64_small()));
    // What was said and what the bill shows must agree, and the person sees where they do not.
    let told: Vec<StockSaid> = said.map(|n| n.moves).unwrap_or_default().into_iter().filter(|m| m.kind == StockMove::Received).collect();
    let compared = !told.is_empty();
    let apart = { let forms = forms.clone(); Memo::new(move |_| told.iter().filter_map(|m| {
        let billed: i64 = forms.iter().filter(|r| r.ing.get() == m.ing).map(|r| amount(r.qty, 3).unwrap_or(0)).sum();
        let much = format!("{} {} {}", plain(m.qty, 3), m.unit, m.name);
        match billed {
            0 => Some(format!("You said {much}, but it is not on the bill.")),
            b if b != m.qty => Some(format!("You said {much}, but the bill says {} {}.", plain(b, 3), m.unit)),
            _ => None,
        }
    }).collect::<Vec<_>>()) };
    let stock = StoredValue::new(stock.into_iter().filter(|i| i.makes == 0).collect::<Vec<_>>());
    let sum = { let forms = forms.clone(); move || forms.iter().filter(|r| r.ing.get() >= 0).map(|r| amount(r.price, 2).unwrap_or(0)).sum::<Paise>() };
    let differs = { let sum = sum.clone(); move || amount(total, 2).map(|t| t - sum()).filter(|d| *d != 0) };
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let lines = forms.iter().filter(|r| r.ing.get() >= 0).map(|r| Some(BillLine {
            ing: r.ing.get(), name: r.name.get(), unit: r.unit.get(), qty: amount(r.qty, 3).filter(|q| *q > 0)?, price: amount(r.price, 2)?, expires: r.expires.get(), sure: true, text: String::new(),
        })).collect::<Option<Vec<_>>>();
        let (Some(lines), Some(total), Some(paid)) = (lines, amount(total, 2), amount(paid, 2)) else {
            app.note.set((format!("{HOW}. Every line needs an amount, or choose Leave out"), true));
            return;
        };
        let bill = SupplierBill { vendor: seller.get().parse().unwrap_or(0), vendor_name: vendor_name.get(), no: no.get(), lines, total };
        app.act("receive_bill", BillArgs { bill, paid, mode: mode.get(), said: words.clone(), staff, photo: small.clone() }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Check the bill"</h2>
            <p>"The AI can misread. Compare every line with the photo."</p>
            {compared.then(|| view! { <p class="note" class:bad=move || apart.with(|a| !a.is_empty())>{move || apart.with(|a| if a.is_empty() { "It matches what was said.".to_owned() } else { a.join(" ") })}</p> })}
            <div class="check-bill">
                <div class="photo"><img src=shot.big alt="The supplier's bill" /></div>
                <div class="amounts">{rows.into_iter().map(|(l, r)| {
                    let pick = move |v: String| {
                        let id = v.parse().unwrap_or(0);
                        r.ing.set(id);
                        // 10 kg must not become 10 L.
                        let unit = stock.with_value(|s| s.iter().find(|i| i.id == id).map(|i| i.unit.clone()));
                        if let Some(u) = unit.filter(|u| r.unit.with_untracked(|old| old != u)) {
                            r.unit.set(u);
                            r.qty.set(String::new());
                        }
                    };
                    let (first, chosen) = (l.ing, l.text.clone());
                    view! {
                        <div class="came" class:gone=move || r.ing.get() < 0>
                            <b class:bad={!l.sure}>{l.text.clone()}{(!l.sure).then_some(" (hard to read, please check)")}</b>
                            <label class="all">"Goes into"<select aria-label=format!("{chosen} goes into") on:change:target=move |e| pick(e.target().value())>
                                <option value="0" selected={first == 0}>"+ New ingredient"</option>
                                <option value="-1">"Leave out"</option>
                                {stock.with_value(|s| s.iter().map(|i| view! { <option value=i.id.to_string() selected={i.id == first}>{i.name.clone()}</option> }).collect_view())}
                            </select></label>
                            <Show when=move || r.ing.get() == 0>
                                <label class="most">"Its name"<input autocomplete="off" bind:value=r.name /></label>
                                <label>"Counted in"<select bind:value=r.unit><option>"kg"</option><option>"L"</option><option>"pc"</option></select></label>
                            </Show>
                            <Show when={move || r.ing.get() >= 0}>
                                <label>{r.unit}<input inputmode="decimal" autocomplete="off" aria-label=format!("{} amount", l.name) bind:value=r.qty /></label>
                                <label>"Price ₹"<input inputmode="decimal" autocomplete="off" aria-label=format!("Price of {}", l.name) bind:value=r.price /></label>
                                <label>"Use before"<input type="date" aria-label=format!("{} use before", l.name) bind:value=r.expires /></label>
                            </Show>
                        </div>
                    }
                }).collect_view()}</div>
            </div>
            <div class="two">
                <label for="k_vendor">"From"<select id="k_vendor" bind:value=seller>
                    <option value="0">"+ New vendor"</option>
                    {vendors.into_iter().map(|v| view! { <option value=v.id.to_string()>{v.name}</option> }).collect_view()}
                </select></label>
                <Show when=move || seller.get() == "0">{field("New vendor's name", "k_name", vendor_name)}</Show>
                {field("Bill number", "k_no", no)}
                {field("Bill total ₹, with tax", "k_total", total)}
                {field("Paid now ₹ (the rest is owed)", "k_paid", paid)}
            </div>
            {move || differs().map(|d| view! { <p class="note bad">{format!("The lines add up to {}, which is {} {} than the bill total. That can be tax or a discount, or a number that was read wrong.", rupees(sum()), rupees(d.abs()), if d > 0 { "less" } else { "more" })}</p> })}
            {choice(mode, MODES)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Put in stock"</button></div>
        </form>
    }
}
