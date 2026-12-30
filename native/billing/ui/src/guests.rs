//! QR scan and order: the tables' QR codes, and at the counter the orders that customers sent.
use super::*;

#[derive(Serialize)]
struct Start {
    start: bool,
}
#[derive(Serialize)]
struct Settle {
    id: i64,
    accept: bool,
}

pub fn ask(app: App) {
    spawn_local(async move {
        match call::<GuestBook>("guest_book", Start { start: false }).await {
            Ok(b) => app.sheet.set(Some(Sheet::Guests(b))),
            Err(e) => app.note.set((e, true)),
        }
    });
}

pub fn sheet(app: App, book: GuestBook) -> impl IntoView {
    app.note.set(Default::default());
    let (book, sure) = (RwSignal::new(book), RwSignal::new(false));
    let take = move |got: Result<GuestBook, String>| match got {
        Ok(b) => {
            sure.set(false);
            book.set(b);
        }
        Err(e) => app.note.set((e, true)),
    };
    let start = move |_| spawn_local(async move { take(call("guest_book", Start { start: true }).await) });
    let stop = move |_| if sure.get() { spawn_local(async move { take(call("guest_stop", Nothing {}).await) }) } else { sure.set(true) };
    let on = move || book.with(|b| b.on);
    view! {
        <div class="stack">
            <h2 class="noprint">"Table QR codes"</h2>
            <Show when=on fallback=|| view! { <p>"A customer scans the QR on the table, chooses from your menu and sends the order. It goes to the kitchen only after you accept it here. They pay as usual."</p> }>
                <p class="noprint">{move || if book.with(|b| b.anywhere) {
                    "These work on any network, through your own online server. Changing the server's address changes the QRs, so print them again then."
                } else {
                    "These work only for phones on this restaurant's Wi-Fi. If this computer's address changes, the QRs must be printed again. To let customers use their own internet, set up the server first: Other computers and phones, Owner's phone from anywhere."
                }}</p>
                {move || book.with(|b| b.problem.clone()).map(|p| view! { <p class="note bad noprint">{p}</p> })}
                <div class="tables">{move || {
                    let b = book.get();
                    b.tables.into_iter().map(|(key, link, qr)| view! {
                        <div class="table-qr"><b>{format!("Table {}", &key[1..])}</b>
                            <svg role="img" aria-label=format!("QR code of table {}", &key[1..]) viewBox=format!("-2 -2 {0} {0}", qr.size + 4) shape-rendering="crispEdges"><path d=qr.path></path></svg>
                            <p>"Scan to order"<br/><b class="shop">{b.shop.clone()}</b></p><p class="noprint">{link}</p></div>
                    }).collect_view()
                }}</div>
            </Show>
            {sheet_error(app)}
            <Show when=move || sure.get()><p class="noprint">"The printed QR codes stop working for good. If you turn it on again you must print new ones."</p></Show>
            <div class="act noprint"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button>
                <Show when=on fallback=move || view! { <button on:click=start>"Turn on"</button> }>
                    <button class="plain" on:click=stop>{move || if sure.get() { "Yes, turn off" } else { "Turn off" }}</button>
                    <button on:click=move |_| _ = window().print()>"Print"</button>
                </Show></div>
        </div>
    }
}

/// At the counter: orders from customers' phones that nobody has answered.
pub fn waiting(app: App) -> impl IntoView {
    let all = RwSignal::new(Vec::<GuestOrder>::new());
    spawn_local(async move {
        loop {
            if let Ok(now) = call::<Vec<GuestOrder>>("guest_waiting", Nothing {}).await {
                if all.try_with_untracked(|old| *old != now) == Some(true) {
                    all.try_set(now);
                }
            }
            if all.is_disposed() {
                break;
            }
            pause(2000).await;
        }
    });
    let sure = RwSignal::new(0i64);
    let settle = move |id: i64, accept: bool| app.act("guest_settle", Settle { id, accept }, move |ok| if ok { _ = all.try_update(|a| a.retain(|o| o.id != id)) });
    view! {
        <Show when=move || all.with(|a| !a.is_empty())>
            <div class="list from-partner">
                <For each=move || all.get() key=|o| format!("{o:?}") let:o>
                    {
                        let id = o.id;
                        view! {
                            <div class="entry">
                                <div><b>{format!("{}: {}", o.label, o.items)}</b><small>{format!("From the customer's phone, {}", o.time)}</small></div>
                                <span class="money">{rupees(o.total)}</span>
                                <button on:click=move |_| if sure.get() == id { settle(id, false) } else { sure.set(id) }>{move || if sure.get() == id { "Yes, refuse" } else { "Refuse" }}</button>
                                <button class="paid" disabled=move || app.busy.get() on:click=move |_| settle(id, true)>"Accept"</button>
                            </div>
                        }
                    }
                </For>
            </div>
        </Show>
    }
}
