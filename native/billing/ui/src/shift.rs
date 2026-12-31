//! Shift: cash at the start, what the drawer should hold, and the count at the end.
use super::*;

#[derive(Serialize)]
struct OpenArgs {
    opening: Paise,
}
#[derive(Serialize)]
struct CloseArgs {
    counted: Paise,
    why: String,
}

pub fn open_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let cash = RwSignal::new(String::new());
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&cash.get(), 2) {
            Some(opening) => app.act("open_shift", OpenArgs { opening }, |_| ()),
            None => app.note.set(("Type the cash in the drawer, or 0".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Open a shift"</h2>
            {field("Cash in the drawer now ₹", "h_open", cash)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Open"</button></div>
        </form>
    }
}

pub fn close_sheet(app: App, s: OpenShift) -> impl IntoView {
    app.note.set(Default::default());
    let (cash, why) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        match fixed(&cash.get(), 2) {
            Some(counted) => app.act("close_shift", CloseArgs { counted, why: why.get() }, |_| ()),
            None => app.note.set(("Count the cash and type the amount".into(), true)),
        }
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Close the shift"</h2>
            <p>{format!("The drawer should hold {}.", rs(s.expected))}</p>
            {field("Cash you counted ₹", "h_count", cash)}
            <p class="note">{move || fixed(&cash.get(), 2).map(|c| short_or_extra(c - s.expected))}</p>
            {field("Note (optional)", "h_why", why)}
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Close shift"</button></div>
        </form>
    }
}

#[component]
pub fn ShiftPage(app: App) -> impl IntoView {
    let book = RwSignal::new(ShiftBook::default());
    load(app, "shifts", book);
    let line = |name: &'static str, p: Paise| view! { <p class="sum"><span>{name}</span><span>{rs(p)}</span></p> };
    view! {
        <main class="page">
            <header><h1>{move || book.with(|b| b.open.as_ref().map_or("No shift is open".to_owned(), |s| format!("{} should be in the drawer", rs(s.expected))))}</h1>{said::speak(app)}</header>
            {status(app)}
            <section class="box stack">
                {move || match book.get().open {
                    Some(s) => {
                        let again = s.clone();
                        view! {
                            <h2>{format!("The shift is open since {}{}", s.since, by(&s.who))}</h2>
                            <div>{line("Cash at the start", s.opening)}{line("Cash bills", s.bills)}{line("Cash from khata", s.khata)}{line("Cash refunds", -s.refunds)}{line("Cash expenses", -s.expenses)}</div>
                            <div class="act"><button on:click=move |_| app.sheet.set(Some(Sheet::CloseShift(again.clone())))>"Close shift"</button></div>
                        }.into_any()
                    }
                    None => view! {
                        <p>"Open one with the cash in the drawer. At the end you count the cash, and any difference shows."</p>
                        <div class="act"><button on:click=move |_| app.sheet.set(Some(Sheet::OpenShift))>"Open a shift"</button></div>
                    }.into_any(),
                }}
            </section>
            <Show when=move || book.with(|b| !b.past.is_empty())>
                <h2>"Past shifts"</h2>
                <div class="list">{move || book.get().past.into_iter().map(|s| view! {
                    <div class="entry">
                        <div><b>{format!("{} to {}", s.opened, s.closed)}</b><small>{[(!s.opened_by.is_empty()).then(|| format!("Opened by {}", s.opened_by)), (!s.closed_by.is_empty()).then(|| format!("Closed by {}", s.closed_by)), (!s.note.is_empty()).then_some(s.note)].into_iter().flatten().collect::<Vec<_>>().join(". ")}</small></div>
                        <span>{format!("Should be {}", rs(s.expected))}</span>
                        <span>{format!("Counted {}", rs(s.counted))}</span>
                        <span class="money" class:bad={s.counted < s.expected}>{short_or_extra(s.counted - s.expected)}</span>
                    </div>
                }).collect_view()}</div>
            </Show>
        </main>
    }
}
