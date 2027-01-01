//! The staff list, teaching the app each voice, and what staff said today.
use super::*;

#[derive(Serialize)]
struct SaveArgs {
    id: i64,
    name: String,
}
#[derive(Serialize)]
struct LearnArgs {
    id: i64,
    prints: Vec<Vec<f32>>,
}

/// Said one after the other. They have the sounds and the length that are needed.
const LESSONS: [&str; 3] = ["आज दूध के दो सौ रुपये दिए हैं, लिख लो भाई", "टेबल चार पर दो समोसे और एक मसाला चाय दे देना", "नमस्ते, मैं यहाँ काम पर हूँ, मेरी आवाज़ याद रखना"];

pub fn staff_sheet(app: App, s: Staff) -> impl IntoView {
    app.note.set(Default::default());
    let id = s.id;
    let name = RwSignal::new(s.name);
    let sure = RwSignal::new(false);
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        app.act("save_staff", SaveArgs { id, name: name.get() }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{if id == 0 { "New staff member" } else { "Staff member" }}</h2>
            {field("Name", "s_name", name)}
            {sheet_error(app)}
            {(id != 0).then(|| view! { <button type="button" class="link" on:click=move |_| if sure.get() { app.act("remove_staff", Id { id }, |_| ()) } else { sure.set(true) }>{move || if sure.get() { "Yes, remove and forget the voice" } else { "Remove from the list" }}</button> })}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

#[derive(Serialize)]
struct Duty {
    id: i64,
    week: Week,
}

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn clock(m: i64) -> String {
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}

fn minutes(text: &str) -> Option<i64> {
    let (h, m) = text.split_once(':')?;
    Some(h.parse::<i64>().ok()? * 60 + m.get(..2)?.parse::<i64>().ok()?)
}

/// "On duty Monday to Saturday" would hide a day off in the middle, so it only counts.
fn duty_line(week: &Week) -> String {
    match week.iter().flatten().count() {
        0 => "No duty set. ".into(),
        1 => "On duty 1 day a week. ".into(),
        n => format!("On duty {n} days a week. "),
    }
}

/// The same week that the owner's phone sets and the person's phone shows.
pub fn duty_sheet(app: App, s: Staff) -> impl IntoView {
    app.note.set(Default::default());
    let (id, week) = (s.id, RwSignal::new(s.week));
    let first = move || week.with(|w| w.iter().flatten().next().copied());
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        app.act("save_duty", Duty { id, week: week.get() }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>{format!("{}: duty", s.name)}</h2>
            <div class="week">{DAYS.into_iter().enumerate().map(|(i, day)| {
                let on = move || week.with(|w| w[i]);
                let time = move |end: bool| view! {
                    <input type="time" required aria-label=format!("{day}, {}", if end { "until" } else { "from" }) prop:value=move || on().map_or(String::new(), |d| clock(if end { d.1 } else { d.0 }))
                        on:change:target=move |e| if let Some(m) = minutes(&e.target().value()) { week.update(|w| if let Some(d) = &mut w[i] { if end { d.1 = if m == 0 { 1440 } else { m } } else { d.0 = m } }) } />
                };
                view! {
                    <div><label class="check"><input type="checkbox" prop:checked=move || on().is_some() on:change:target=move |e| { let d = e.target().checked().then(|| untrack(first).unwrap_or((540, 1020))); week.update(|w| w[i] = d) } />{day}</label>
                        <Show when=move || on().is_some() fallback=|| view! { <span class="note">"Day off"</span> }>{time(false)}<span>"to"</span>{time(true)}</Show></div>
                }
            }).collect_view()}</div>
            <Show when=move || week.with(|w| w.iter().any(|d| *d != w.iter().flatten().next().copied()) && w.iter().any(Option::is_some))>
                <button type="button" class="link" on:click=move |_| { let d = untrack(first); week.set([d; 7]) }>"Same times on all 7 days"</button>
            </Show>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

pub fn voice_sheet(app: App, s: Staff) -> impl IntoView {
    app.note.set(Default::default());
    let id = s.id;
    let ready = RwSignal::new(false);
    let prints = RwSignal::new(Vec::<Vec<f32>>::new());
    let check = move || {
        spawn_local(async move {
            ready.try_set(call::<bool>("knows_people", Nothing {}).await.unwrap_or(false));
        });
    };
    check();
    let get = move |_| {
        app.note.set(Default::default());
        app.voice.set(Voice::Downloading(0, 0));
        spawn_local(async move {
            // Without any voice pack this fetches all of it.
            let whole = call::<Voice>("voice", Nothing {}).await == Ok(Voice::Missing);
            let done = call::<()>(if whole { "voice_download" } else { "people_download" }, Nothing {}).await;
            app.voice.set(call::<Voice>("voice", Nothing {}).await.unwrap_or(Voice::Ready));
            if let Err(e) = done {
                app.note.set((e, true));
            }
            check();
        });
        spawn_local(async move {
            pause(300).await;
            app.watch_voice();
        });
    };
    let speak = move |_| {
        app.note.set(Default::default());
        app.voice.set(Voice::Listening);
        spawn_local(async move {
            let print = call::<Vec<f32>>("lesson", Nothing {}).await;
            app.voice.set(Voice::Ready);
            if prints.is_disposed() {
                return; // the sheet was closed meanwhile
            }
            match print {
                Ok(p) => {
                    prints.update(|all| all.push(p));
                    if prints.with_untracked(|p| p.len() == LESSONS.len()) {
                        let prints_now = prints.get_untracked();
                        app.act("learn_voice", LearnArgs { id, prints: prints_now }, move |ok| if !ok { prints.try_set(vec![]); });
                    }
                }
                Err(e) => app.note.set((e, true)),
            }
        });
    };
    let busy = move || app.busy.get() || matches!(app.voice.get(), Voice::Listening | Voice::Thinking);
    view! {
        <div class="stack">
            <h2>{format!("Teach BolPOS the voice of {}", s.name)}</h2>
            <Show when=move || ready.get() fallback=move || view! {
                <p>"To tell voices apart, this computer needs one small download, about 28 MB. After that it works without internet."</p>
                {move || if let Voice::Downloading(n, all) = app.voice.get() {
                    Some(view! { <p>{format!("{n} of {all} MB")}</p><progress value=n.to_string() max=all.max(1).to_string()></progress> })
                } else {
                    None
                }}
            }>
                <p>{format!("{} presses the button and says each sentence in a normal voice, standing where staff will use the microphone.", s.name.clone())}</p>
                <ol class="lessons">{LESSONS.iter().enumerate().map(|(i, l)| view! { <li class:done=move || { prints.with(|p| p.len()) > i } class:now=move || prints.with(|p| p.len()) == i>{*l}</li> }).collect_view()}</ol>
                <p class="note">"The recording is not kept. This computer saves only numbers that describe the voice, and forgets them when you remove the person. Please ask the person first."</p>
            </Show>
            {sheet_error(app)}
            <div class="act"><button class="plain" on:click=move |_| { spawn_local(async { let _ = call::<()>("listen_stop", Nothing {}).await; }); app.sheet.set(None) }>"Back"</button>
                <Show when=move || ready.get() fallback=move || view! { <button disabled=move || matches!(app.voice.get(), Voice::Downloading(..)) on:click=get>"Download"</button> }>
                    <button disabled=busy on:click=speak>{move || match app.voice.get() {
                        Voice::Listening => "Listening…".to_owned(),
                        Voice::Thinking => "One moment…".into(),
                        _ => format!("Say sentence {}", prints.with(|p| p.len() + 1).min(LESSONS.len())),
                    }}</button>
                </Show>
            </div>
        </div>
    }
}

#[component]
pub fn StaffPage(app: App) -> impl IntoView {
    let book = RwSignal::new(StaffBook::default());
    load(app, "staff", book);
    // Partner writes here from its own window.
    let open = RwSignal::new(true);
    spawn_local(async move {
        loop {
            pause(3000).await;
            if open.is_disposed() {
                break;
            }
            if let Ok(b) = call::<StaffBook>("staff", Nothing {}).await {
                if book.try_with_untracked(|old| *old != b) == Some(true) {
                    book.try_set(b);
                }
            }
        }
    });
    view! {
        <main class="page">
            <header>
                <h1>{move || match book.with(|b| b.staff.len()) { 0 => "Nobody is added yet".to_owned(), 1 => "1 person works here".to_owned(), n => format!("{n} people work here") }}</h1>
                <button class="quiet" on:click=move |_| app.sheet.set(Some(Sheet::Staff(Staff::default())))>"+ Staff member"</button>
                <button class="quiet" on:click=move |_| said::ask_pin(app)>"Owner's PIN"</button>
                {said::speak(app)}
            </header>
            {status(app)}
            <div class="list">
                <Show when=move || book.with(|b| b.staff.is_empty())><p class="none">"Add the people who work here, and give each one a PIN to sign in with. Their name is then on what they save."</p></Show>
                <For each=move || book.get().staff key=|s| format!("{s:?}") let:s>
                    {
                        let (a, b, c, d, e) = (s.clone(), s.clone(), s.clone(), s.clone(), s.clone());
                        view! {
                            <div class="entry">
                                <div><button class="name" title="Set duty" on:click=move |_| app.sheet.set(Some(Sheet::Duty(d.clone())))>{s.name}</button><small>{duty_line(&s.week)}{if s.pin { format!("{}. Signs in with a PIN. ", s.job.label()) } else { "Cannot sign in yet. ".to_owned() }}{if s.known { "BolPOS knows this voice" } else { "BolPOS does not know this voice yet" }}</small></div>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::Duty(e.clone())))>"Duty"</button>
                                <button on:click=move |_| people::ask(app, c.clone())>"Sign-in"</button>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::Voice(b.clone())))>{if s.known { "Teach again" } else { "Teach voice" }}</button>
                                <button on:click=move |_| app.sheet.set(Some(Sheet::Staff(a.clone())))>"Edit"</button>
                            </div>
                        }
                    }
                </For>
            </div>
            <h2>"Said today"</h2>
            <div class="list">
                <Show when=move || book.with(|b| b.said.is_empty())><p class="none">"Nothing yet. Press the microphone and say: “दूध के दो सौ रुपये दिए”"</p></Show>
                <For each=move || book.get().said key=|t| format!("{t:?}") let:t>
                    {
                        let state = match t.state.as_str() {
                            "saved" => "Saved",
                            "owner" => "Waiting for the owner",
                            "dropped" => "Not saved",
                            "asked" | "counter" => "Waiting for a yes",
                            _ => "",
                        };
                        view! {
                            <div class="entry">
                                <div><b>{if t.who.is_empty() { "Somebody".to_owned() } else { t.who.clone() }}{format!(": “{}”", t.text)}</b><small>{t.time.clone()}{(!state.is_empty()).then(|| format!(", {state}"))}</small></div>
                                {t.photo.then(|| { let whole = t.clone(); view! { <button on:click=move |_| app.sheet.set(Some(Sheet::KeptPhoto(whole.clone())))>"Photo"</button> } })}
                                {(t.amount > 0).then(|| view! { <span class="money">{rs(t.amount)}</span> })}
                            </div>
                        }
                    }
                </For>
            </div>
        </main>
    }
}
