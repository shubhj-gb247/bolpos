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
}

/// Large enough for small print, and quick to send.
const LONGEST: f64 = 2400.0;

/// The photo as a JPEG data address.
async fn shrink(file: &web_sys::File) -> Option<String> {
    let map: ImageBitmap = JsFuture::from(window().create_image_bitmap_with_blob(file).ok()?).await.ok()?.dyn_into().ok()?;
    let (w, h) = (map.width() as f64, map.height() as f64);
    let by = (LONGEST / w.max(h)).min(1.0);
    let canvas: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width((w * by) as u32);
    canvas.set_height((h * by) as u32);
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    ctx.draw_image_with_image_bitmap_and_dw_and_dh(&map, 0.0, 0.0, w * by, h * by).ok()?;
    canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &0.88.into()).ok()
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
    let file = NodeRef::<html::Input>::new();
    let busy = RwSignal::new(false);
    let read = move |e: SubmitEvent| {
        e.prevent_default();
        let Some(f) = file.get().and_then(|i| i.files()).and_then(|f| f.get(0)) else {
            app.note.set(("Choose the photo first".into(), true));
            return;
        };
        app.note.set(Default::default());
        busy.set(true);
        spawn_local(async move {
            let done = async {
                let picture = shrink(&f).await.ok_or("That file could not be opened as a photo. Use a JPG or PNG")?;
                let photo = picture.split_once(',').map(|p| p.1.to_owned()).unwrap_or_default();
                let bill = call::<SupplierBill>("read_bill", Photo { photo }).await?;
                let stock = call::<Vec<Ingredient>>("stock", Nothing {}).await?;
                let vendors = call::<Buying>("buying", Nothing {}).await?.vendors;
                Ok::<_, String>(Sheet::Check(bill, picture, stock, vendors))
            }.await;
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
            <label for="b_file">"Photo of the bill"<input id="b_file" type="file" accept="image/*" node_ref=file /></label>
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

pub fn check_sheet(app: App, bill: SupplierBill, picture: String, stock: Vec<Ingredient>, vendors: Vec<Vendor>) -> impl IntoView {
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
    let (paid, mode) = (RwSignal::new(String::new()), RwSignal::new(PayMode::Cash));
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
        app.act("receive_bill", BillArgs { bill, paid, mode: mode.get() }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Check the bill"</h2>
            <p>"The AI can misread. Compare every line with the photo."</p>
            <div class="check-bill">
                <div class="photo"><img src=picture alt="The supplier's bill" /></div>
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
