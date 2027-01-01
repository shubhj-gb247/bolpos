//! The owner speaks: the phone records, the billing computer understands, and anything that changes is checked here first.
use super::{change, goods::small, owner::App, *};
use js_sys::{Array, Reflect};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AudioBuffer, AudioContext, Blob, BlobEvent, MediaRecorder, MediaStream, MediaStreamConstraints, MediaStreamTrack, OfflineAudioContext};

#[derive(Serialize)]
struct Ask {
    text: String,
    /// 16-bit samples, 16,000 a second, as base64.
    sound: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Save {
    noted: Noted,
    photo: String,
    no_bill: bool,
}

#[derive(Serialize)]
struct SetPrice {
    id: i64,
    price: Paise,
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Closed,
    Listening,
    Thinking,
    /// What was heard and the answer, or why not.
    Told,
    Check,
    Price,
    Dish,
}

#[derive(Clone, Copy)]
struct Talk {
    step: RwSignal<Step>,
    /// Every new recording has its own number, so that a cancelled one changes nothing.
    turn: RwSignal<u32>,
    done: RwSignal<bool>,
    level: RwSignal<f32>,
    heard: RwSignal<String>,
    answer: RwSignal<(String, bool)>,
    noted: RwSignal<Noted>,
    /// Dish, name, old and new.
    price: RwSignal<(i64, String, Paise, Paise)>,
    dish: RwSignal<Option<(Dish, Vec<Ingredient>)>>,
}

const MIC: &str = "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM6 11a6 6 0 0 0 12 0M12 17v4";
const KINDS: [(StockMove, &str); 4] = [(StockMove::Received, "came in"), (StockMove::Wasted, "wasted"), (StockMove::Used, "used"), (StockMove::Counted, "is left")];
const TICK: i32 = 50;

impl Talk {
    fn tell(self, text: impl Into<String>, bad: bool) {
        self.answer.try_set((text.into(), bad));
        self.step.try_set(Step::Told);
    }

    fn listen(self, app: App, page: RwSignal<usize>) {
        let turn = self.turn.get_untracked() + 1;
        self.turn.set(turn);
        self.done.set(false);
        self.level.set(0.0);
        self.heard.set(String::new());
        self.step.set(Step::Listening);
        let on = move || self.turn.try_get_untracked() == Some(turn) && self.step.try_get_untracked() == Some(Step::Listening);
        spawn_local(async move {
            let sound = record(on, self.done, self.level).await;
            if !on() {
                return;
            }
            match sound {
                Ok(sound) => self.ask(app, page, Ask { text: String::new(), sound }).await,
                Err(e) => self.tell(e, true),
            }
        });
    }

    async fn ask(self, app: App, page: RwSignal<usize>, ask: Ask) {
        let turn = self.turn.get_untracked();
        self.step.set(Step::Thinking);
        let got = shop::<(String, Result<Spoken, String>)>("owner_speak", ask).await;
        if self.turn.try_get_untracked() != Some(turn) || self.step.get_untracked() != Step::Thinking {
            return;
        }
        let (heard, asked) = match got {
            Ok(g) => g,
            Err(e) => return self.tell(e, true),
        };
        self.heard.set(heard);
        match asked {
            Err(e) => self.tell(e, true),
            Ok(Spoken::Answer(a)) => self.tell(a, false),
            Ok(Spoken::Check(noted, _)) => {
                app.note.set(Default::default());
                self.noted.set(noted);
                self.step.set(Step::Check);
            }
            Ok(Spoken::Price { id, name, old, new }) => {
                app.note.set(Default::default());
                self.price.set((id, name, old, new));
                self.step.set(Step::Price);
            }
            Ok(Spoken::NewDish(name, price)) => match shop::<MenuBook>("menu_book", Nothing {}).await {
                Ok(book) => {
                    app.note.set(Default::default());
                    let like = book.dishes.first().cloned().unwrap_or_default();
                    self.dish.set(Some((Dish { name, price, gst: like.gst, ..Default::default() }, book.ingredients)));
                    self.step.set(Step::Dish);
                }
                Err(e) => self.tell(e, true),
            },
            Ok(Spoken::Page(name)) => match name.as_str() {
                "Report" | "Past bills" | "Staff" | "Stock" | "Menu" => {
                    self.step.set(Step::Closed);
                    page.set(match name.as_str() { "Staff" => 1, "Stock" => 2, "Menu" => 3, _ => 0 });
                }
                _ => self.tell(format!("{name} is on the billing computer, not on the phone"), true),
            },
            Ok(Spoken::Order | Spoken::Pay(..)) => self.tell("This was not understood. Orders and payments are taken at the counter", true),
        }
    }
}

/// Records until the person has been quiet for a moment, or presses Done.
async fn record(on: impl Fn() -> bool, done: RwSignal<bool>, level: RwSignal<f32>) -> Result<String, String> {
    const BROKEN: &str = "The microphone could not be used on this phone";
    let broken = |_: JsValue| BROKEN.to_owned();
    // Made at once, while the tap still counts for the browser.
    let ctx = AudioContext::new().map_err(broken)?;
    let wants = MediaStreamConstraints::new();
    wants.set_audio(&JsValue::TRUE);
    let media = window().navigator().media_devices().map_err(broken)?;
    let asked = media.get_user_media_with_constraints(&wants).map_err(broken)?;
    let stream: MediaStream = match JsFuture::from(asked).await {
        Ok(s) => s.unchecked_into(),
        Err(_) => {
            let _ = ctx.close();
            return Err("BolPOS may not use the microphone. Allow it in the phone's settings for this app".into());
        }
    };
    let heard = capture(&ctx, &stream, on, done, level).await.map_err(broken);
    for track in stream.get_tracks() {
        track.unchecked_into::<MediaStreamTrack>().stop();
    }
    let _ = ctx.close();
    let sound = heard?;
    let bytes: String = sound.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).map(char::from).collect();
    window().btoa(&bytes).map_err(broken)
}

async fn capture(ctx: &AudioContext, stream: &MediaStream, on: impl Fn() -> bool, done: RwSignal<bool>, level: RwSignal<f32>) -> Result<Vec<f32>, JsValue> {
    let ear = ctx.create_analyser()?;
    ctx.create_media_stream_source(stream)?.connect_with_audio_node(&ear)?;
    let recorder = MediaRecorder::new_with_media_stream(stream)?;
    let parts = Array::new();
    let keep = {
        let parts = parts.clone();
        Closure::<dyn FnMut(BlobEvent)>::new(move |e: BlobEvent| if let Some(b) = e.data() { parts.push(&b); })
    };
    recorder.set_ondataavailable(Some(keep.as_ref().unchecked_ref()));
    let ended = js_sys::Promise::new(&mut |ok, _| recorder.set_onstop(Some(&ok)));
    recorder.start()?;

    let mut wave = vec![0f32; ear.fft_size() as usize];
    // The quietest moment so far is the noise of the room.
    let (mut floor, mut loud, mut quiet, mut started) = (1.0f32, 0, 0, false);
    for tick in 0..(20_000 / TICK) {
        pause(TICK).await;
        if !on() || done.try_get_untracked() != Some(false) {
            break;
        }
        ear.get_float_time_domain_data(&mut wave);
        let now = (wave.iter().map(|s| s * s).sum::<f32>() / wave.len() as f32).sqrt();
        if now > 0.0 {
            floor = floor.min(now);
        }
        level.try_set((now * 12.0).min(1.0));
        if now > (floor * 3.0).clamp(0.01, 0.06) {
            (loud, quiet) = (loud + 1, 0);
        } else {
            (loud, quiet) = (0, quiet + 1);
        }
        started |= loud >= 3;
        if quiet * TICK >= if started { 1300 } else { 8000 } && tick > 0 {
            break;
        }
    }
    recorder.stop()?;
    JsFuture::from(ended).await?;
    drop(keep);
    if !on() {
        return Ok(Vec::new());
    }
    let whole = Blob::new_with_blob_sequence(&parts)?;
    let data = JsFuture::from(whole.array_buffer()).await?;
    // Opening it in here also brings it to the rate that the billing computer listens at.
    let at_16k = OfflineAudioContext::new_with_number_of_channels_and_length_and_sample_rate(1, 1, 16_000.0)?;
    let sound: AudioBuffer = JsFuture::from(at_16k.decode_audio_data(data.unchecked_ref())?).await?.dyn_into()?;
    sound.get_channel_data(0)
}

/// Whether this phone can record at all.
fn can_record() -> bool {
    Reflect::get(&window().navigator(), &"mediaDevices".into()).is_ok_and(|m| m.is_object())
}

pub fn speak(app: App, page: RwSignal<usize>) -> impl IntoView {
    let talk = Talk {
        step: RwSignal::new(Step::Closed), turn: RwSignal::new(0), done: RwSignal::new(false), level: RwSignal::new(0.0), heard: RwSignal::new(String::new()),
        answer: RwSignal::default(), noted: RwSignal::new(Noted::default()), price: RwSignal::default(), dish: RwSignal::new(None),
    };
    let typed = RwSignal::new(String::new());
    let start = move |_| if can_record() { talk.listen(app, page) } else { talk.tell("This phone has no microphone for BolPOS. Type it instead", true) };
    let close = move |_| {
        talk.turn.update(|t| *t += 1);
        talk.step.set(Step::Closed);
    };
    let send = move |e: SubmitEvent| {
        e.prevent_default();
        let text = typed.get();
        if !text.trim().is_empty() {
            typed.set(String::new());
            talk.turn.update(|t| *t += 1);
            spawn_local(talk.ask(app, page, Ask { text, sound: String::new() }));
        }
    };
    // The form closes itself once the dish is saved, or with Back.
    Effect::new(move |_| {
        if talk.dish.with(|d| d.is_none()) && talk.step.get_untracked() == Step::Dish {
            talk.step.set(Step::Closed);
        }
    });
    view! {
        <button class="mic" aria-label="Speak" on:click=start>{icon(MIC)}</button>
        <Show when=move || talk.step.get() != Step::Closed>
            <div class="veil"><section class="sheet stack" role="dialog" aria-label="Speak">
                {move || match talk.step.get() {
                    Step::Closed => ().into_any(),
                    Step::Listening => view! {
                        <div class="ear" style:box-shadow=move || format!("0 0 0 {}px var(--pale)", (talk.level.get() * 26.0) as i32)>{icon(MIC)}</div>
                        <h2 class="mid" role="status">"Listening…"</h2>
                        <p class="mid mute">"“कल की बिक्री कितनी थी” “प्याज कितना है”"<br/>"“चाय का दाम पैंतीस रुपये करो” “दूध के दो सौ रुपये दिए”"</p>
                        <div class="act"><button class="calm" on:click=close>"Cancel"</button><button class="main" on:click=move |_| talk.done.set(true)>"Done"</button></div>
                    }.into_any(),
                    Step::Thinking => view! { <h2 class="mid" role="status">"One moment…"</h2><button class="calm" on:click=close>"Cancel"</button> }.into_any(),
                    Step::Told => view! {
                        <Show when=move || talk.heard.with(|h| !h.is_empty())><p class="mute">{move || format!("“{}”", talk.heard.get())}</p></Show>
                        <p class="told" class:bad=move || talk.answer.get().1 role="status">{move || talk.answer.get().0}</p>
                        <form class="ing" on:submit=send><input aria-label="Type it instead" placeholder="Or type it" autocomplete="off" bind:value=typed style="flex:1;width:auto;text-align:left" /><button class="send" aria-label="Send">"→"</button></form>
                        <div class="act"><button class="calm" on:click=close>"Close"</button><button class="main" on:click=start>"Speak again"</button></div>
                    }.into_any(),
                    Step::Check => check(app, talk).into_any(),
                    Step::Price => price(app, talk).into_any(),
                    Step::Dish => talk.dish.get_untracked().map(|(d, ings)| change::dish_form(app, d, ings, talk.dish)).into_any(),
                }}
                <Show when=move || matches!(talk.step.get(), Step::Check | Step::Price | Step::Dish) && app.note.with(|n| n.1)><p class="bad" role="alert">{move || app.note.get().0}</p></Show>
            </section></div>
        </Show>
    }
}

fn price(app: App, talk: Talk) -> impl IntoView {
    let (id, name, old, new) = talk.price.get_untracked();
    let price = RwSignal::new(plain(new, 2));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&price.get(), 2).filter(|p| *p > 0) {
            Some(price) => app.act_then("set_price", SetPrice { id, price }, move || _ = talk.step.try_set(Step::Closed)),
            None => app.note.set(("Type the price as a number, such as 45".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{name}</h2>
            <p>{format!("Now {}", rupees(old))}</p>
            <label>"New price ₹"<input inputmode="decimal" autocomplete="off" bind:value=price /></label>
            <div class="act"><button type="button" class="calm" on:click=move |_| talk.step.set(Step::Closed)>"Back"</button><button class="main" disabled=app.busy>"Change the price"</button></div>
        </form>
    }
}

fn check(app: App, talk: Talk) -> impl IntoView {
    let n = talk.noted.get_untracked();
    let rows: Vec<_> = n.moves.iter().map(|m| (m.clone(), RwSignal::new(m.kind), RwSignal::new(plain(m.qty, 3)), RwSignal::new(true))).collect();
    let money_only = rows.is_empty();
    let (what, cash) = (RwSignal::new(n.what.clone()), RwSignal::new(if n.amount > 0 { plain(n.amount, 2) } else { String::new() }));
    let (photo, no_bill) = (RwSignal::new(None::<String>), RwSignal::new(false));
    let kinds: Vec<_> = rows.iter().map(|r| (r.1, r.3)).collect();
    let came = Memo::new(move |_| kinds.iter().any(|(k, on)| on.get() && k.get() == StockMove::Received));
    let forms = rows.clone();
    let text = n.text.clone();
    let choose = move |e: leptos::ev::Event| {
        let input = event_target::<web_sys::HtmlInputElement>(&e);
        let Some(file) = input.files().and_then(|f| f.get(0)) else { return };
        input.set_value("");
        spawn_local(async move {
            match small(file).await {
                Some(p) => {
                    app.note.set(Default::default());
                    photo.try_set(Some(p));
                }
                None => app.note.set(("This photo could not be opened. Take it again".into(), true)),
            }
        });
    };
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let bad = |why: &str| app.note.set((why.into(), true));
        let moves = forms.iter().filter(|r| r.3.get()).map(|(m, kind, qty, _)| Some(StockSaid { kind: kind.get(), qty: fixed(&qty.get(), 3)?, ..m.clone() })).collect::<Option<Vec<_>>>();
        let paid = if cash.with(|c| c.trim().is_empty()) { Some(0) } else { fixed(&cash.get(), 2) };
        let (Some(moves), Some(amount)) = (moves, paid) else { return bad("Type the amounts as numbers, such as 2.5") };
        let jpeg = photo.get().and_then(|p| p.split_once(',').map(|p| p.1.to_owned())).filter(|_| came.get()).unwrap_or_default();
        if came.get() && jpeg.is_empty() {
            return bad(if no_bill.get() { "Add a photo of the goods" } else { "Add a photo of the bill" });
        }
        let noted = Noted { text: text.clone(), what: what.get(), amount, moves, staff: 0 };
        app.act_then("owner_noted", Save { noted, photo: jpeg, no_bill: no_bill.get() }, move || _ = talk.step.try_set(Step::Closed));
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Is this right?"</h2>
            <p class="mute">{format!("“{}”", n.text)}</p>
            {rows.into_iter().map(|(m, kind, qty, on)| view! {
                <Show when=move || on.get()>
                    <div class="stock-said">
                        <div class="ing"><b>{m.name.clone()}</b><input inputmode="decimal" autocomplete="off" aria-label=format!("{} amount", m.name) bind:value=qty /><span>{m.unit.clone()}</span><button type="button" aria-label=format!("Leave out {}", m.name) on:click=move |_| on.set(false)>"×"</button></div>
                        <select aria-label=format!("What happened to {}", m.name) on:change:target=move |e| if let Some(k) = KINDS.iter().find(|k| k.1 == e.target().value()) { kind.set(k.0) }>
                            {KINDS.iter().map(|k| view! { <option value=k.1 selected={k.0 == kind.get_untracked()}>{k.1}</option> }).collect_view()}
                        </select>
                    </div>
                </Show>
            }).collect_view()}
            {money_only.then(|| view! { <label>"What for"<input autocomplete="off" bind:value=what /></label> })}
            <Show when=move || money_only || came.get()><label>{if money_only { "Cash paid ₹" } else { "Cash paid for it ₹ (optional)" }}<input inputmode="decimal" autocomplete="off" bind:value=cash /></label></Show>
            <Show when=move || came.get()>
                {move || photo.get().map(|p| view! { <img src=p alt="Your photo" /> })}
                <div class="act">
                    <label class="file">{move || if photo.with(|p| p.is_some()) { "Another photo" } else if no_bill.get() { "Photo of the goods" } else { "Photo of the bill" }}<input type="file" accept="image/*" capture="environment" on:change=choose /></label>
                    <label class="file pale">"From gallery"<input type="file" accept="image/*" on:change=choose /></label>
                </div>
                <label class="tick"><input type="checkbox" bind:checked=no_bill />"There is no bill"</label>
            </Show>
            <div class="act"><button type="button" class="calm" on:click=move |_| talk.step.set(Step::Closed)>"Not right"</button><button class="main" disabled=app.busy>"Yes, save"</button></div>
        </form>
    }
}
