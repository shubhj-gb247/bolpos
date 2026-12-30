use super::*;

#[derive(Serialize)]
struct Check {
    leave: bool,
    spot: Option<Spot>,
}
#[derive(Serialize)]
struct Spend {
    what: String,
    amount: Paise,
}

const DAYS: [&str; 7] = ["सोमवार", "मंगलवार", "बुधवार", "गुरुवार", "शुक्रवार", "शनिवार", "रविवार"];

/// 540 is "9:00". Morning or evening is clear from the row.
fn at_short(m: i64) -> String {
    let h = m / 60 % 12;
    format!("{}:{:02}", if h == 0 { 12 } else { h }, m % 60)
}

fn duty(week: &Week, i: usize) -> String {
    if *week == Week::default() {
        return "तय नहीं".into();
    }
    week[i].map_or("छुट्टी".into(), |(a, b)| format!("{} – {}", at_short(a), at_short(b)))
}

fn far(m: Option<i64>) -> String {
    match m {
        None => "जगह पता नहीं चली".into(),
        Some(m) if m < 150 => format!("दुकान पर, {m} मीटर के अंदर"),
        Some(m) if m < 1000 => format!("दुकान से {m} मीटर दूर"),
        Some(m) => format!("दुकान से {} किलोमीटर दूर", plain(m / 100, 1)),
    }
}

#[component]
pub fn Staff(role: RwSignal<Option<Role>>) -> impl IntoView {
    let (day, lost, note, busy, page) = (RwSignal::new(None::<MyDay>), RwSignal::new(String::new()), Note::default(), RwSignal::new(false), RwSignal::new(0));
    let ask = || ("my_day", Args::None {});
    follow(ask, day, lost);
    Effect::new(move |_| {
        page.track();
        note.set(Default::default());
    });
    view! {
        {move || page.get().eq(&0).then(|| here(day, lost, note, busy, role))}
        {move || page.get().eq(&1).then(|| goods::goods(day, lost, note, busy))}
        {move || page.get().eq(&2).then(|| spent(day, lost, note, busy))}
        <Show when=move || note.with(|n| !n.0.is_empty())><p class="note" class:bad=move || note.with(|n| n.1) role="status">{move || note.get().0}</p></Show>
        {lost_bar(lost)}
        {tabs(page, vec![("हाज़िरी", "M4 11l8-7 8 7v9H4zM10 20v-6h4v6", Signal::stored(0)), ("सामान", BOX, Signal::stored(0)), ("खर्चा", "M7 5h10M7 9h10M7 13h3a4 4 0 0 0 0-8M7 13l7 7", Signal::stored(0))])}
    }
}

pub async fn act(cmd: &'static str, args: impl Serialize, day: RwSignal<Option<MyDay>>, lost: RwSignal<String>, note: Note) -> bool {
    let done = shop::<Done>(cmd, args).await;
    let ok = done.is_ok();
    note.set(match done {
        Ok(d) => (d.note, false),
        Err(e) => (e, true),
    });
    refresh(&|| ("my_day", Args::None {}), day, lost).await;
    ok
}

fn here(day: RwSignal<Option<MyDay>>, lost: RwSignal<String>, note: Note, busy: RwSignal<bool>, role: RwSignal<Option<Role>>) -> impl IntoView {
    let d = Memo::new(move |_| day.get().unwrap_or_default());
    // Set when the phone could not find its place. The next tap goes on without it.
    let blind = RwSignal::new(false);
    let check = move |_| {
        busy.set(true);
        note.set(("जगह देख रहे हैं…".into(), false));
        let leave = d.with_untracked(|d| d.now_in);
        spawn_local(async move {
            let spot = own::<Spot>("spot", Nothing {}).await;
            if spot.is_err() && !blind.get_untracked() {
                note.set(("जगह पता नहीं चली। लोकेशन चालू करके फिर दबाएँ। दोबारा दबाने पर बिना जगह के लिख लेंगे।".into(), true));
                blind.set(true);
            } else if act("my_check", Check { leave, spot: spot.ok() }, day, lost, note).await {
                blind.set(false);
            }
            busy.set(false);
        });
    };
    let undo = move |_| {
        busy.set(true);
        spawn_local(async move {
            act("my_undo", Nothing {}, day, lost, note).await;
            busy.set(false);
        });
    };
    view! {
        <header><p>{move || format!("नमस्ते {}, आज की ड्यूटी", d.get().name)}</p><h1>{move || { let d = d.get(); duty(&d.week, d.weekday) }}</h1></header>
        <main>
            <section class="card stack">
                {move || d.get().visits.into_iter().map(|v| view! {
                    <p><b>{format!("{} पर चेक-इन", v.came)}</b><br/>{far(v.came_far)}</p>
                    {v.went.map(|w| view! { <p><b>{format!("{w} पर चेक-आउट")}</b><br/>{far(v.went_far)}</p> })}
                }).collect_view()}
                {move || { let d = d.get(); (!d.visits.is_empty()).then(|| view! { <p>{format!("आज का काम: {} घंटे {} मिनट", d.minutes / 60, d.minutes % 60)}</p> }) }}
                <button class="huge" class:dark=move || d.get().now_in disabled=move || busy.get() || day.with(|d| d.is_none()) on:click=check>{move || if d.get().now_in { "चेक-आउट करें" } else { "चेक-इन करें" }}</button>
                <Show when=move || d.get().can_undo><button class="calm" disabled=busy on:click=undo>"चेक-आउट वापस लें"</button></Show>
                <p class="mute">"लोकेशन सिर्फ़ बटन दबाते समय ली जाती है। सिर्फ़ दुकान से दूरी लिखी जाती है।"</p>
            </section>
            <section class="card rows"><h2>"इस हफ़्ते की ड्यूटी"</h2>
                {move || { let d = d.get(); DAYS.into_iter().enumerate().map(|(i, name)| view! { <div><span>{if i == d.weekday { view! { <b>{format!("{name}, आज")}</b> }.into_any() } else { name.into_any() }}</span><span>{duty(&d.week, i)}</span></div> }).collect_view() }}
            </section>
            <section class="card"><Leave role ask="यह फ़ोन हटाएँ" sure="हाँ, हटाएँ। फिर नया कोड लगेगा" /></section>
        </main>
    }
}

fn spent(day: RwSignal<Option<MyDay>>, lost: RwSignal<String>, note: Note, busy: RwSignal<bool>) -> impl IntoView {
    let (what, amount) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let list = Memo::new(move |_| day.with(|d| d.as_ref().map(|d| d.spent.clone()).unwrap_or_default()));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        let Some(sum) = fixed(&amount.get(), 2).filter(|a| *a > 0) else { return note.set(("कितने रुपये? सिर्फ़ नंबर लिखें".into(), true)) };
        if what.with(|w| w.trim().is_empty()) {
            return note.set(("किस चीज़ पर खर्च हुआ?".into(), true));
        }
        busy.set(true);
        spawn_local(async move {
            if act("my_expense", Spend { what: what.get_untracked(), amount: sum }, day, lost, note).await {
                what.set(String::new());
                amount.set(String::new());
            }
            busy.set(false);
        });
    };
    view! {
        <header><p>"आज का खर्चा"</p><h1>{move || rupees(list.with(|l| l.iter().map(|e| e.amount).sum()))}</h1></header>
        <main>
            <form class="card stack" on:submit=save><h2>"दुकान के कैश से खर्चा"</h2>
                <label for="what">"किस चीज़ पर"<input id="what" autocomplete="off" bind:value=what /></label>
                <label for="amount">"कितने ₹"<input id="amount" inputmode="decimal" autocomplete="off" bind:value=amount /></label>
                <button class="main" disabled=busy>"लिख लें"</button>
            </form>
            {move || (!list.with(Vec::is_empty)).then(|| view! { <section class="card rows"><h2>"आज लिखा हुआ"</h2>{list.get().into_iter().map(|e| view! { <div><span>{e.what}</span><b>{rupees(e.amount)}</b></div> }).collect_view()}</section> })}
        </main>
    }
}
