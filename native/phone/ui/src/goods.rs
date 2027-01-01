//! The staff page for goods that came in: what, how much, and a photo.
use super::{staff::act, *};
use wasm_bindgen_futures::JsFuture;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap};

#[derive(Serialize)]
struct Text {
    text: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Goods {
    text: String,
    moves: Vec<StockSaid>,
    paid: Paise,
    photo: String,
    no_bill: bool,
}

/// The photo as a JPEG data address. Large enough to read a bill, and quick to send.
pub async fn small(file: web_sys::File) -> Option<String> {
    let map: ImageBitmap = JsFuture::from(window().create_image_bitmap_with_blob(&file).ok()?).await.ok()?.dyn_into().ok()?;
    let (w, h) = (map.width() as f64, map.height() as f64);
    let by = (1400.0 / w.max(h)).min(1.0);
    let canvas: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width((w * by) as u32);
    canvas.set_height((h * by) as u32);
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    ctx.draw_image_with_image_bitmap_and_dw_and_dh(&map, 0.0, 0.0, w * by, h * by).ok()?;
    canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &0.7.into()).ok()
}

pub fn goods(day: RwSignal<Option<MyDay>>, lost: RwSignal<String>, note: Note, busy: RwSignal<bool>) -> impl IntoView {
    let (text, told) = (RwSignal::new(String::new()), RwSignal::new(Vec::<String>::new()));
    // Each line with the amount as it is typed.
    let lines = RwSignal::new(Vec::<(StockSaid, RwSignal<String>)>::new());
    let (photo, no_bill, paid) = (RwSignal::new(None::<String>), RwSignal::new(false), RwSignal::new(String::new()));
    let sent = Memo::new(move |_| day.with(|d| d.as_ref().map(|d| d.goods.clone()).unwrap_or_default()));
    let read = move |e: SubmitEvent| {
        e.prevent_default();
        let said = text.get().trim().to_owned();
        if said.is_empty() {
            return note.set(("क्या आया? जैसे: दस किलो प्याज".into(), true));
        }
        busy.set(true);
        spawn_local(async move {
            match shop::<Vec<StockSaid>>("my_goods_read", Text { text: said.clone() }).await {
                Ok(found) => {
                    note.set(Default::default());
                    lines.try_update(|l| {
                        for m in found {
                            // Said again: the new amount counts.
                            l.retain(|(old, _)| old.ing != m.ing);
                            let qty = RwSignal::new(plain(m.qty, 3));
                            l.push((m, qty));
                        }
                    });
                    told.try_update(|t| t.push(said));
                    text.try_set(String::new());
                }
                Err(e) => note.set((e, true)),
            }
            busy.set(false);
        });
    };
    let choose = move |e: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&e);
        let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
        // So that the same photo can be chosen again.
        input.set_value("");
        spawn_local(async move {
            match small(file).await {
                Some(p) => {
                    note.set(Default::default());
                    photo.try_set(Some(p));
                }
                None => note.set(("यह फोटो नहीं खुली। फिर से लें".into(), true)),
            }
        });
    };
    let send = move |_| {
        let mut moves = Vec::new();
        for (m, qty) in lines.get() {
            match fixed(&qty.get(), 3).filter(|q| *q > 0) {
                Some(qty) => moves.push(StockSaid { qty, ..m }),
                None => return note.set((format!("{} कितना आया?", m.name), true)),
            }
        }
        let cash = paid.get();
        let Some(cash) = (if cash.trim().is_empty() { Some(0) } else { fixed(&cash, 2) }).filter(|c| *c >= 0) else { return note.set(("कितना कैश दिया? सिर्फ़ नंबर लिखें".into(), true)) };
        let Some(jpeg) = photo.get().and_then(|p| p.split_once(',').map(|p| p.1.to_owned())) else {
            return note.set((if no_bill.get() { "सामान की फोटो लगाएँ" } else { "बिल की फोटो लगाएँ" }.into(), true));
        };
        busy.set(true);
        let goods = Goods { text: told.get().join(", "), moves, paid: cash, photo: jpeg, no_bill: no_bill.get() };
        spawn_local(async move {
            if act("my_goods", goods, day, lost, note).await {
                lines.try_set(Vec::new());
                told.try_set(Vec::new());
                photo.try_set(None);
                paid.try_set(String::new());
                no_bill.try_set(false);
            }
            busy.set(false);
        });
    };
    view! {
        <header><h1 class="small">"नया सामान आया?"</h1></header>
        <main>
            <form class="card stack" on:submit=read>
                <label for="came">"क्या आया और कितना"<input id="came" autocomplete="off" placeholder="दस किलो प्याज, पाँच लीटर दूध" bind:value=text /></label>
                <p class="mute">"बोलकर लिखने के लिए कीबोर्ड का माइक दबाएँ।"</p>
                <button class="main" disabled=busy>{move || if lines.with(Vec::is_empty) { "आगे" } else { "और जोड़ें" }}</button>
            </form>
            <Show when=move || !lines.with(Vec::is_empty)>
                <section class="card stack">
                    <div><h2>"सही है?"</h2>
                        <For each=move || lines.get() key=|l| (l.0.ing, l.1) let:l>{
                            let (m, qty) = l;
                            let ing = m.ing;
                            view! { <div class="got"><b>{m.name.clone()}</b><input inputmode="decimal" autocomplete="off" aria-label=format!("{} कितना", m.name) bind:value=qty /><span>{m.unit.clone()}</span><button aria-label=format!("{} हटाएँ", m.name) on:click=move |_| lines.update(|l| l.retain(|x| x.0.ing != ing))>"×"</button></div> }
                        }</For>
                    </div>
                    <label class="tick"><input type="checkbox" bind:checked=no_bill />"बिल नहीं है"</label>
                    <Show when=move || no_bill.get()><p class="mute">"सामान की फोटो लगाएँ। मालिक के हाँ कहने पर स्टॉक में जुड़ेगा।"</p></Show>
                    {move || photo.get().map(|p| view! { <img src=p alt="आपकी फोटो" /> })}
                    <div class="act">
                        <label class="file" class:pale=move || photo.with(|p| p.is_some())>{move || if photo.with(|p| p.is_some()) { "दूसरी फोटो" } else if no_bill.get() { "सामान की फोटो" } else { "बिल की फोटो" }}<input type="file" accept="image/*" capture="environment" on:change=choose /></label>
                        <label class="file pale">"गैलरी से"<input type="file" accept="image/*" on:change=choose /></label>
                    </div>
                    <label for="cash">"गल्ले से कैश दिया? ₹ (नहीं तो खाली छोड़ें)"<input id="cash" inputmode="decimal" autocomplete="off" bind:value=paid /></label>
                    <button class="main" disabled=busy on:click=send>{move || if busy.get() { "भेज रहे हैं…" } else { "सही है, भेजिए" }}</button>
                </section>
            </Show>
            {move || (!sent.with(Vec::is_empty)).then(|| view! { <section class="card rows"><h2>"पहले भेजा"</h2>{sent.get().into_iter().map(|t| {
                let (word, class) = match t.state.as_str() { "owner" => ("मालिक देखेंगे", "mute"), "dropped" => ("नहीं जोड़ा", "bad"), _ => ("जुड़ गया", "good") };
                view! { <div><span>{if t.text.is_empty() { t.what } else { t.text }}<br/><span class="mute">{t.time}</span></span><b class=class>{word}</b></div> }
            }).collect_view()}</section> })}
        </main>
    }
}
