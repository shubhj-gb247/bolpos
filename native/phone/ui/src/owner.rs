use super::*;

#[derive(Serialize)]
struct Settle {
    id: i64,
    keep: bool,
}
#[derive(Serialize)]
struct Duty {
    id: i64,
    week: Week,
}
#[derive(Serialize)]
struct Place {
    spot: Spot,
}
#[derive(Serialize)]
pub struct Id {
    pub id: i64,
}

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const STEP: i64 = 30;

#[derive(Clone, Copy)]
pub struct App {
    home: RwSignal<Option<OwnerHome>>,
    back: RwSignal<u64>,
    pub lost: RwSignal<String>,
    pub note: Note,
    pub busy: RwSignal<bool>,
}

impl App {
    async fn reload(self) {
        refresh(&move || ("owner_home", Args::Back { back: self.back.get_untracked() }), self.home, self.lost).await;
    }

    pub fn act(self, cmd: &'static str, args: impl Serialize + 'static) {
        self.act_then(cmd, args, || ());
    }

    /// `then` runs only when it worked.
    pub fn act_then(self, cmd: &'static str, args: impl Serialize + 'static, then: impl FnOnce() + 'static) {
        self.busy.set(true);
        spawn_local(async move {
            match shop::<Done>(cmd, args).await {
                Ok(d) => {
                    self.note.set((d.note, false));
                    then();
                }
                Err(e) => self.note.set((e, true)),
            }
            self.reload().await;
            self.busy.set(false);
        });
    }
}

#[component]
pub fn Owner(role: RwSignal<Option<Role>>) -> impl IntoView {
    let app = App { home: RwSignal::new(None), back: RwSignal::new(0), lost: RwSignal::new(String::new()), note: RwSignal::default(), busy: RwSignal::new(false) };
    let page = RwSignal::new(0);
    follow(move || ("owner_home", Args::Back { back: app.back.get_untracked() }), app.home, app.lost);
    // An old message does not belong to another page.
    Effect::new(move |_| {
        page.track();
        app.note.set(Default::default());
    });
    let waiting = Signal::derive(move || app.home.with(|h| h.as_ref().map_or(0, |h| h.waiting.len())));
    view! {
        {move || page.get().eq(&0).then(|| report(app))}
        {move || page.get().eq(&1).then(|| team(app))}
        {move || page.get().eq(&2).then(|| stock(Signal::derive(move || app.home.with(|h| h.as_ref().map(|h| h.stock.clone()).unwrap_or_default()))))}
        {move || page.get().eq(&3).then(|| menu::menu(app))}
        {move || page.get().eq(&4).then(|| alerts(app, role))}
        <Show when=move || app.note.with(|n| !n.0.is_empty())><p class="note" class:bad=move || app.note.with(|n| n.1) role="status">{move || app.note.get().0}</p></Show>
        {lost_bar(app.lost)}
        {speak::speak(app, page)}
        {tabs(page, vec![
            ("Report", "M5 20v-8M12 20V5M19 20v-5", Signal::stored(0)),
            ("Staff", PERSON, Signal::stored(0)),
            ("Stock", BOX, Signal::stored(0)),
            ("Menu", "M6 3v7a3 3 0 0 0 6 0V3M9 3v18M18 21V3a5 5 0 0 0-3 5v6h3", Signal::stored(0)),
            ("Alerts", "M6 16V11a6 6 0 0 1 12 0v5l2 2H4zM10 21h4", waiting),
        ])}
    }
}

fn when(m: i64) -> String {
    // 24:00 is the end of the day.
    at(m % 1440)
}

fn report(app: App) -> impl IntoView {
    let go = move |back: u64| {
        app.back.set(back);
        spawn_local(app.reload());
    };
    let h = Memo::new(move |_| app.home.get().unwrap_or_default());
    let known = move || app.home.with(|h| h.is_some());
    view! {
        <header>
            <div class="between"><span>{move || h.get().shop}</span><span>{move || if app.back.get() == 0 { format!("Today, {}", h.get().time) } else { "Earlier day".into() }}</span></div>
            <h1>{move || if known() { rupees(h.get().report.sales) } else { "…".into() }}</h1>
            <p>{move || format!("sales from {} bills", h.get().report.bills)}</p>
            {move || bars(&h.get().hours)}
            <div class="days"><button aria-label="Day before" on:click=move |_| go(app.back.get_untracked() + 1)>"‹"</button>{day_picker(move || h.get().report.day, Signal::derive(move || h.get().report.today), app.back, go)}<button aria-label="Next day" disabled=move || app.back.get() == 0 on:click=move |_| go(app.back.get_untracked().saturating_sub(1))>"›"</button></div>
        </header>
        <main>
            <section class="card three">
                <div>"Expenses"<b>{move || rupees(h.get().report.expenses)}</b></div>
                <div>"Wastage"<b>{move || rupees(h.get().wasted)}</b></div>
                <div>"Left over"<b>{move || rupees(h.get().report.left)}</b></div>
            </section>
            {move || (app.back.get() == 0).then(|| view! {
                <section class="card rows"><h2>"Staff now"</h2>
                    {move || h.get().team.into_iter().map(|p| view! { <div><b>{p.name.clone()}</b><span class:bad=late(&p)>{doing(&p)}</span></div> }).collect_view()}
                    {move || h.get().team.is_empty().then(|| view! { <p>"Add your staff on the billing computer, on the Staff page."</p> })}
                </section>
            })}
            {move || list("Not paid yet", h.get().open.into_iter().map(|(n, a)| (n, rupees(a))).collect())}
            {move || list("Paid by", h.get().report.modes.into_iter().map(|(n, a)| (n, rupees(a))).collect())}
            {bills(app)}
            {move || list("Expenses", h.get().report.spent.into_iter().map(|e| (if e.who.is_empty() { e.what } else { format!("{}, {}", e.what, e.who) }, rupees(e.amount))).collect())}
            {move || list("Sold", h.get().report.dishes.into_iter().map(|(n, q)| (n, q.to_string())).collect())}
            {move || list("Thrown away", h.get().report.wasted)}
            {move || list("Count differences", h.get().report.differences)}
        </main>
    }
}

/// Every paid bill of the day, when asked for.
fn bills(app: App) -> impl IntoView {
    let (on, all, open) = (RwSignal::new(false), RwSignal::new(None::<PastBills>), RwSignal::new(0i64));
    let count = Memo::new(move |_| app.home.with(|h| h.as_ref().map_or(0, |h| h.report.bills)));
    Effect::new(move |_| {
        count.track();
        let back = app.back.get();
        // Also after a refund.
        if on.get() && !app.busy.get() {
            spawn_local(async move {
                let got = shop::<PastBills>("past_bills", Args::Back { back }).await;
                if app.back.get_untracked() == back {
                    match got {
                        Ok(b) => _ = all.try_set(Some(b)),
                        Err(e) => app.note.set((e, true)),
                    }
                }
            });
        }
    });
    view! {
        <Show when=move || { count.get() > 0 }>
            <section class="card rows"><div class="between first"><h2>"Bills"</h2><button class="link" aria-expanded=move || on.get().to_string() on:click=move |_| on.update(|o| *o = !*o)>{move || if on.get() { "Hide".into() } else { format!("Show all {}", count.get()) }}</button></div>
                <For each=move || on.get().then(|| all.get()).flatten().map(|b| b.bills).unwrap_or_default() key=|b| (b.id, b.refunded) let:b>{
                    let (id, left, form) = (b.id, b.total - b.refunded, b.clone());
                    view! {
                    <div><span><b>{format!("Bill {}, {}", b.no, b.label)}</b><br/>{b.items}<br/><span class="mute">{format!("{}, {}{}", b.time, b.paid_by, b.khata.map(|k| format!(", khata of {k}")).unwrap_or_default())}</span></span>
                        <span><b>{rupees(b.total)}</b>{(b.refunded > 0).then(|| view! { <br/><span class="bad">{format!("{} refunded", rupees(b.refunded))}</span> })}{(left > 0).then(|| view! { <br/><button class="link" aria-expanded=move || (open.get() == id).to_string() on:click=move |_| open.update(|o| *o = if *o == id { 0 } else { id })>{move || if open.get() == id { "Close" } else { "Refund" }}</button> })}</span></div>
                    <Show when=move || open.get() == id>{change::refund(app, form.clone(), open)}</Show>
                }}</For>
            </section>
        </Show>
    }
}

pub fn list(title: &'static str, rows: Vec<(String, String)>) -> Option<impl IntoView> {
    (!rows.is_empty()).then(|| view! { <section class="card rows"><h2>{title}</h2>{rows.into_iter().map(|(a, b)| view! { <div><span>{a}</span><b>{b}</b></div> }).collect_view()}</section> })
}

/// Sales by hour, from the first to the last hour with a sale.
fn bars(hours: &[Paise]) -> Option<impl IntoView + use<>> {
    let first = hours.iter().position(|h| *h > 0)?;
    let last = hours.iter().rposition(|h| *h > 0)?;
    // A few empty hours around a single one, so that it does not fill the width.
    let (first, last) = if last - first < 7 { (first.min(16), (first.min(16) + 7).max(last)) } else { (first, last) };
    let top = *hours.iter().max()?;
    let best = hours.iter().position(|h| *h == top)?;
    let label = format!("Sales by hour, highest at {} with {}", at(best as i64 * 60), rupees(top));
    let bar = hours[first..=last].iter().enumerate().map(|(i, v)| {
        let hour = first + i;
        view! { <div><div class:best=hour == best style:height=format!("{}px", v * 74 / top)></div>{if hour % 12 == 0 { 12 } else { hour % 12 }}</div> }
    });
    Some(view! { <div class="bars" role="img" aria-label=label>{bar.collect_view()}</div> })
}

pub fn late(p: &Person) -> bool {
    p.late > 10 && !p.now_in && p.visits.is_empty() && p.today.is_some_and(|d| d.0 + p.late < d.1)
}

pub fn doing(p: &Person) -> String {
    match (p.visits.last(), p.today) {
        (Some(v), _) if p.now_in => format!("In since {}", v.came),
        (Some(Visit { went: Some(w), .. }), _) => format!("Left at {w}"),
        (Some(v), _) => format!("Came {}, no check-out", v.came),
        _ if p.now_in => "In since yesterday".into(),
        (None, None) if p.week == Week::default() => "No duty set".into(),
        (None, None) => "Day off".into(),
        (None, Some(_)) if late(p) => format!("Late by {}", span(p.late)),
        (None, Some((a, b))) if p.late == 0 => format!("Starts at {}", when(a.min(b))),
        (None, Some(_)) => "Did not come".into(),
    }
}

fn span(m: i64) -> String {
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", m / 60, m % 60) }
}

pub fn far(m: Option<i64>) -> String {
    match m {
        None => "place not known".into(),
        Some(m) if m < 150 => "at the restaurant".into(),
        Some(m) if m < 1000 => format!("{m} metres away"),
        Some(m) => format!("{} km away", plain(m / 100, 1)),
    }
}

fn team(app: App) -> impl IntoView {
    let (who, week, changed) = (RwSignal::new(0i64), RwSignal::new(Week::default()), RwSignal::new(false));
    let people = Memo::new(move |_| app.home.with(|h| h.as_ref().map(|h| h.team.clone()).unwrap_or_default()));
    let pick = move |p: &Person| {
        who.set(p.id);
        week.set(p.week);
        changed.set(false);
    };
    Effect::new(move |_| {
        people.with(|all| {
            // Shows what is saved, but never over something being changed.
            if let Some(p) = all.iter().find(|p| p.id == who.get_untracked()).or(all.first()) {
                if !changed.get_untracked() {
                    pick(p);
                }
            }
        })
    });
    let me = move || people.with(|all| all.iter().find(|p| p.id == who.get()).cloned()).unwrap_or_default();
    let set = move |i: usize, d: Option<(i64, i64)>| {
        week.update(|w| w[i] = d);
        changed.set(true);
    };
    let place = move |_| {
        app.busy.set(true);
        app.note.set(("Finding your place…".into(), false));
        spawn_local(async move {
            match own::<Spot>("spot", Nothing {}).await {
                Ok(spot) => app.act("save_place", Place { spot }),
                Err(e) => {
                    app.note.set((e, true));
                    app.busy.set(false);
                }
            }
        });
    };
    let hours = move || {
        let m: i64 = week.get().iter().flatten().map(|(a, b)| b - a).sum();
        format!("{} hours a week", plain(m * 10 / 60, 1))
    };
    view! {
        <header><p>"Duty times"</p><div class="people">{move || people.get().into_iter().map(|p| { let q = p.clone(); view! { <button aria-pressed=move || (who.get() == p.id).to_string() on:click=move |_| pick(&q)>{p.name.clone()}</button> } }).collect_view()}</div></header>
        <main>
            <Show when=move || people.with(|p| !p.is_empty()) fallback=|| view! { <section class="card"><p>"Add your staff on the billing computer, on the Staff page. Then set their duty here."</p></section> }>
                <section class="card rows"><h2>{move || me().name}</h2>
                    <div><span>"Today"</span><b>{move || doing(&me())}</b></div>
                    {move || me().visits.into_iter().map(|v| view! {
                        <div><span>{format!("Came {}", v.came)}</span><span>{far(v.came_far)}</span></div>
                        {v.went.map(|w| view! { <div><span>{format!("Left {w}")}</span><span>{far(v.went_far)}</span></div> })}
                    }).collect_view()}
                </section>
                <section class="card duty"><div class="between"><h2>"Every week"</h2><b>{hours}</b></div>
                    {DAYS.into_iter().enumerate().map(|(i, day)| {
                        let d = move || week.get()[i];
                        let shift = move |a: i64, b: i64| if let Some((x, y)) = d() {
                            let new = (x + a, y + b);
                            if new.0 >= 0 && new.1 <= 1440 && new.0 < new.1 { set(i, Some(new)) }
                        };
                        view! {
                            <div class="day">
                                <button class="which" aria-pressed=move || d().is_some().to_string() on:click=move |_| set(i, if d().is_some() { None } else { Some(week.get_untracked().iter().flatten().next().copied().unwrap_or((540, 1020))) })>{day}</button>
                                <Show when=move || d().is_some() fallback=|| view! { <span class="off">"Day off"</span> }>
                                    <div class="times">
                                        {[("from", 0), ("to", 1)].map(|(name, end)| {
                                            let by = move |n: i64| if end == 0 { shift(n, 0) } else { shift(0, n) };
                                            view! { <div><button aria-label=format!("{day} {name}, earlier") on:click=move |_| by(-STEP)>"−"</button><span>{move || d().map(|d| when(if end == 0 { d.0 } else { d.1 }))}</span><button aria-label=format!("{day} {name}, later") on:click=move |_| by(STEP)>"+"</button></div> }
                                        })}
                                    </div>
                                </Show>
                            </div>
                        }
                    }).collect_view()}
                    <Show when=move || week.with(|w| w.iter().flatten().next().is_some() && w.iter().any(|d| *d != w.iter().flatten().next().copied()))>
                        <button class="link" on:click=move |_| { week.update(|w| *w = [w.iter().flatten().next().copied(); 7]); changed.set(true) }>"Same times on all 7 days"</button>
                    </Show>
                    <button class="main" disabled=move || app.busy.get() || !changed.get() on:click=move |_| { changed.set(false); app.act("save_duty", Duty { id: who.get(), week: week.get() }) }>{move || if !changed.get() && week.get() != Week::default() { "Saved, staff can see it" } else { "Save" }}</button>
                </section>
            </Show>
            <section class="card stack"><h2>"Where the restaurant is"</h2>
                <p>{move || if app.home.with(|h| h.as_ref().is_some_and(|h| h.has_place)) { "Saved. Check-ins show how far away the phone was." } else { "Stand in the restaurant and press the button. Check-ins then show how far away the phone was." }}</p>
                <button class="calm" disabled=app.busy on:click=place>"I am in the restaurant now"</button>
            </section>
        </main>
    }
}

pub fn stock(now: Signal<Vec<Ingredient>>) -> impl IntoView {
    let all = Memo::new(move |_| now.get());
    let is_low = |i: &Ingredient| i.low > 0 && i.stock <= i.low;
    let left = |i: &Ingredient| format!("{} {}", plain(i.stock, 3), i.unit);
    let low = move || all.get().into_iter().filter(is_low).collect::<Vec<_>>();
    let soon = move || {
        let mut b: Vec<_> = all.get().into_iter().flat_map(|i| i.batches.into_iter().map(move |b| (b.days, format!("{}, {} {}", i.name, plain(b.left, 3), i.unit), if b.days < 0 { "Expired".into() } else { format!("by {}", b.expires) }))).filter(|b| b.0 <= 3).collect();
        b.sort();
        b.into_iter().map(|b| (b.1, b.2)).collect::<Vec<_>>()
    };
    view! {
        <header><p>"Stock right now"</p><h1 class="small">{move || match low().len() { 0 => "Nothing is running low".into(), 1 => "1 item running low".into(), n => format!("{n} items running low") }}</h1></header>
        <main>
            {move || { let l = low(); (!l.is_empty()).then(|| view! { <section class="card rows">{l.into_iter().map(|i| view! { <div><b>{i.name.clone()}</b><span><b class="bad">{left(&i)}</b>" left"</span></div> }).collect_view()}</section> }) }}
            {move || list("Use first", soon())}
            {move || list("Everything", all.get().into_iter().map(|i| (i.name.clone(), left(&i))).collect())}
        </main>
    }
}

fn alerts(app: App, role: RwSignal<Option<Role>>) -> impl IntoView {
    let waiting = Memo::new(move |_| app.home.with(|h| h.as_ref().map(|h| h.waiting.clone()).unwrap_or_default()));
    view! {
        <header><p>"For you to decide"</p><h1 class="small">{move || match waiting.with(Vec::len) { 0 => "Nothing is waiting".into(), 1 => "1 delivery without a bill".into(), n => format!("{n} deliveries without a bill") }}</h1></header>
        <main>
            <For each=move || waiting.get() key=|t| t.id let:t>{
                let photo = RwSignal::new(None::<String>);
                let id = t.id;
                spawn_local(async move {
                    if let Ok(Some(p)) = shop::<Option<String>>("said_photo", Id { id }).await {
                        photo.try_set(Some(format!("data:image/jpeg;base64,{p}")));
                    }
                });
                view! {
                    <section class="card stack">
                        {move || photo.get().map(|p| view! { <img src=p alt="The photo of the goods" /> })}
                        <h2>{t.what.clone()}</h2>
                        <p>{format!("{}: “{}”, {}", if t.who.is_empty() { "Somebody" } else { &t.who }, t.text, t.time)}</p>
                        {(t.amount > 0).then(|| view! { <p>{format!("Paid in cash: {}", rupees(t.amount))}</p> })}
                        <div class="act"><button class="calm" disabled=app.busy on:click=move |_| app.act("owner_settle", Settle { id, keep: false })>"Do not add"</button><button class="main" disabled=app.busy on:click=move |_| app.act("owner_settle", Settle { id, keep: true })>"Approve"</button></div>
                    </section>
                }
            }</For>
            <section class="card">{change::shop_form(app)}</section>
            <section class="card"><p>"Goods that came without a supplier's bill wait here until you approve them."</p><Leave role ask="Disconnect this phone" sure="Yes, disconnect. A new code is needed after that" /></section>
        </main>
    }
}
