//! Signing in at this counter, and what the owner sets for each person: role, PIN and pages.
use super::*;

#[derive(Serialize)]
struct SignIn {
    id: i64,
    pin: String,
}
#[derive(Serialize)]
struct Login {
    id: i64,
    job: Job,
    pin: Option<String>,
    pages: Vec<String>,
    owner: String,
}
#[derive(Serialize)]
struct NewPin {
    old: String,
    new: String,
}

impl App {
    /// Whether this person has the page. Everybody has all of them until people sign in.
    pub fn can(self, page: &str) -> bool {
        self.me.with(|m| m.can(page))
    }

    pub fn set_me(self, me: Me) {
        if self.me.with_untracked(|old| *old == me) {
            return;
        }
        // Nothing of the last person stays on the screen.
        if self.me.with_untracked(|old| old.id != me.id) {
            self.sheet.set(None);
            self.steps.set(vec![]);
            self.way.set(None);
            self.text.set(String::new());
            self.heard.set(String::new());
            self.typing.set(false);
            self.note.set(Default::default());
        }
        if me.signed() {
            let has = |p: Page| PAGES.iter().any(|x| x.0 == p && me.can(x.1));
            if !has(self.page.get_untracked()) {
                self.page.set(PAGES.iter().find(|p| has(p.0)).map_or(Page::Billing, |p| p.0));
            }
        }
        self.me.set(me);
    }

    pub async fn learn_me(self) {
        // Only counters have people who sign in.
        if !matches!(devices::role(), None | Some(Role::Till)) {
            return self.set_me(Me::default());
        }
        if let Ok(me) = call::<Me>("me", Nothing {}).await {
            self.set_me(me);
        }
    }

    pub fn sign_out(self) {
        spawn_local(async move {
            match call::<Me>("sign_out", Nothing {}).await {
                Ok(me) => self.set_me(me),
                Err(e) => self.note.set((e, true)),
            }
        });
    }
}

/// Covers everything until somebody signs in: tap your name, then four digits.
#[component]
pub fn Lock(app: App) -> impl IntoView {
    let who = RwSignal::new(None::<(i64, String)>);
    let (pin, wrong, busy) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(false));
    let go = move || {
        let Some((id, _)) = who.get_untracked() else { return };
        if busy.get_untracked() || pin.with_untracked(|p| p.len() < 4) {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let done = call::<Me>("sign_in", SignIn { id, pin: pin.get_untracked() }).await;
            busy.try_set(false);
            pin.try_set(String::new());
            match done {
                Ok(me) => {
                    app.page.set(Page::Billing);
                    app.set_me(me);
                }
                Err(e) => { wrong.try_set(e); }
            }
        });
    };
    let digit = move |d: char| {
        if busy.get_untracked() || who.with_untracked(Option::is_none) || pin.with_untracked(|p| p.len() >= 8) {
            return;
        }
        wrong.set(String::new());
        pin.update(|p| p.push(d));
        // The owner's PIN can be longer, so that one ends with OK.
        if who.with_untracked(|w| w.as_ref().is_some_and(|w| w.0 != OWNER)) && pin.with_untracked(|p| p.len() == 4) {
            go();
        }
    };
    let back = move || { pin.update(|p| { p.pop(); }); };
    let choose = move |w: Option<(i64, String)>| {
        pin.set(String::new());
        wrong.set(String::new());
        who.set(w);
    };
    let keys = window_event_listener(leptos::ev::keydown, move |e| match e.key().as_str() {
        "Backspace" => back(),
        "Escape" => choose(None),
        "Enter" if who.with_untracked(Option::is_some) => {
            e.prevent_default();
            go();
        }
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() => digit(k.as_bytes()[0] as char),
        _ => {}
    });
    on_cleanup(move || keys.remove());
    view! {
        <main class="lock">
            <p class="place">{move || app.state.with(|s| s.settings.name.clone())}</p>
            {move || match who.get() {
                None => view! {
                    <h1>"Who is working?"</h1>
                    <div class="faces">{move || app.me.get().people.into_iter().map(|p| { let name = p.1.clone(); view! { <button class="face" on:click=move |_| choose(Some(p.clone()))>{name}</button> } }).collect_view()}</div>
                }.into_any(),
                Some((id, name)) => view! {
                    <h1>{format!("{name}, type your PIN")}</h1>
                    <p class="dots" aria-label=move || format!("{} digits typed", pin.with(String::len))>{move || (0..pin.with(String::len).max(4)).map(|i| view! { <i class:on=pin.with(|p| i < p.len())></i> }).collect_view()}</p>
                    <p class="wrong" role="alert">{wrong}</p>
                    <div class="pad">
                        {('1'..='9').map(|d| view! { <button on:click=move |_| digit(d)>{d.to_string()}</button> }).collect_view()}
                        <button aria-label="Delete the last digit" on:click=move |_| back()>"⌫"</button>
                        <button on:click=move |_| digit('0')>"0"</button>
                        {(id == OWNER).then(|| view! { <button class="ok" disabled=move || pin.with(|p| p.len() < 4) on:click=move |_| go()>"OK"</button> })}
                    </div>
                    <button class="btn small" on:click=move |_| choose(None)>"Somebody else"</button>
                }.into_any(),
            }}
        </main>
    }
}

/// The owner sets what a person is, their PIN and their pages.
pub fn login_sheet(app: App, s: Staff) -> impl IntoView {
    app.note.set(Default::default());
    let (id, has) = (s.id, s.pin);
    let (pin, owner, off) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(false));
    let (job, pages) = (RwSignal::new(s.job), RwSignal::new(s.pages));
    // Until people sign in, the owner's PIN says who is asking.
    let ask = !app.me.with_untracked(|m| m.on);
    let save = move |new: Option<String>| app.act("save_login", Login { id, job: job.get_untracked(), pin: new, pages: pages.get_untracked(), owner: owner.get_untracked() }, move |ok| if ok { spawn_local(app.learn_me()) });
    let submit = move |e: SubmitEvent| {
        e.prevent_default();
        let new = pin.get().trim().to_owned();
        save((!new.is_empty()).then_some(new));
    };
    view! {
        <form class="stack" on:submit=submit>
            <h2>{format!("{}: sign-in", s.name)}</h2>
            <div class="cats" role="group" aria-label="Role">{Job::ALL.map(|j| view! { <button type="button" class:on=move || job.get() == j aria-pressed=move || (job.get() == j).to_string() on:click=move |_| { job.set(j); pages.set(j.pages()) }>{j.label()}</button> }).collect_view()}</div>
            <Show when=move || job.get() != Job::Owner fallback=|| view! { <p class="note">"An owner sees every page, and can change accounts and settings."</p> }>
                <fieldset class="ticks"><legend>"Pages"</legend>
                    {STAFF_MAY.map(|p| view! { <label class="check"><input type="checkbox" prop:checked=move || pages.with(|v| v.iter().any(|x| x == p)) on:change:target=move |e| { let on = e.target().checked(); pages.update(|v| { v.retain(|x| x != p); if on { v.push(p.into()) } }) } />{p}</label> }).collect_view()}
                </fieldset>
                <p class="note">"What goods cost shows only with Buy. Refunds come with Past bills, and prices with Menu."</p>
            </Show>
            <label for="l_pin">{if has { "New PIN, 4 digits (leave empty to keep the old one)" } else { "PIN, 4 digits" }}<input id="l_pin" type="password" inputmode="numeric" maxlength="4" autocomplete="off" bind:value=pin /></label>
            {ask.then(|| view! {
                <label for="l_owner">"The owner's PIN"<input id="l_owner" type="password" inputmode="numeric" autocomplete="off" bind:value=owner /></label>
                <p class="note">"From now on everybody signs in with a name and a PIN. The owner signs in with the owner's PIN, so please keep it safe."</p>
            })}
            {sheet_error(app)}
            {has.then(|| view! { <button type="button" class="link" on:click=move |_| if off.get() { save(Some(String::new())) } else { off.set(true) }>{move || if off.get() { "Yes, take the PIN away" } else { "Stop this person from signing in" }}</button> })}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

pub fn own_pin_sheet(app: App) -> impl IntoView {
    app.note.set(Default::default());
    let (old, new) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let save = move |e: SubmitEvent| {
        e.prevent_default();
        app.act("change_pin", NewPin { old: old.get(), new: new.get() }, |_| ());
    };
    view! {
        <form class="stack" on:submit=save>
            <h2>"Change my PIN"</h2>
            <label for="p_old">"Old PIN"<input id="p_old" type="password" inputmode="numeric" maxlength="4" autocomplete="off" bind:value=old /></label>
            <label for="p_new">"New PIN, 4 digits"<input id="p_new" type="password" inputmode="numeric" maxlength="4" autocomplete="off" bind:value=new /></label>
            {sheet_error(app)}
            <div class="act"><button class="plain" type="button" on:click=move |_| app.sheet.set(None)>"Back"</button><button disabled=move || app.busy.get()>"Save"</button></div>
        </form>
    }
}

/// Without the owner's PIN there would be no way back to the accounts, so that one comes first.
pub fn ask(app: App, s: Staff) {
    spawn_local(async move {
        match call::<bool>("has_owner_pin", Nothing {}).await {
            Ok(true) => app.sheet.set(Some(Sheet::Login(s))),
            Ok(false) => app.note.set(("First set the owner's PIN, with the button above. The owner signs in with it".into(), true)),
            Err(e) => app.note.set((e, true)),
        }
    });
}
