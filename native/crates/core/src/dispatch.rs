//! One door for every screen: a command by name with its arguments as JSON. The screens on this computer and the
//! other computers of the restaurant both come through here.
use crate::Shop;
use bolpos_types::*;
use serde::Deserialize;
use serde_json::{from_value, to_value, Value};

macro_rules! commands {
    ($cmd:ident, $all:ident; $($name:ident($($arg:ident: $t:ty),*) => $run:expr;)*) => {
        match $cmd {
            $(stringify!($name) => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Args { $($arg: $t),* }
                let Args { $($arg),* } = from_value($all).map_err(|e| format!("{}: {e}", $cmd))?;
                to_value($run.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            })*
            _ => Err(format!("There is no command {}", $cmd)),
        }
    };
}

impl Shop {
    pub fn call(&mut self, cmd: &str, args: Value) -> Result<Value, String> {
        let s = self;
        commands! { cmd, args;
            state() => s.state();
            change(key: String, item: i64, by: i64) => s.change(&key, item, by);
            new_takeaway() => s.new_takeaway();
            send_kot(key: String) => s.send_kot(&key);
            print_bill(key: String) => s.print_bill(&key);
            pay(key: String, parts: Vec<(PayMode, Paise)>, expected: Paise, who: Option<Who>) => s.pay(&key, &parts, expected, who.as_ref());
            run(text: String, current: String) => s.run(&text, &current);
            hear(text: String, current: String) => s.hear(&text, &current);
            save_settings(settings: Settings) => s.save_settings(settings);
            upi_qr(key: String, amount: Paise) => s.upi_qr(&key, amount);

            menu_book() => s.menu_book();
            save_dish(dish: Dish) => s.save_dish(dish);
            remove_dish(id: i64) => s.remove_dish(id);
            add_ingredient(name: String, unit: String) => s.add_ingredient(&name, &unit);
            paste_menu(text: String, replace: bool) => s.paste_menu(&text, replace);
            set_discount(key: String, discount: Discount) => s.set_discount(&key, discount);
            past_bills(back: u64) => s.past_bills(back);
            reprint(id: i64) => s.reprint(id);
            refund(id: i64, amount: Paise, mode: PayMode, why: String) => s.refund(id, amount, mode, &why);

            khata() => s.khata();
            khata_receive(id: i64, amount: Paise, mode: PayMode) => s.khata_receive(id, amount, mode);
            shifts() => s.shifts();
            open_shift(opening: Paise) => s.open_shift(opening);
            close_shift(counted: Paise, why: String) => s.close_shift(counted, &why);

            stock() => s.stock();
            stock_log(id: i64) => s.stock_log(id);
            move_stock(id: i64, kind: StockMove, qty: i64, price: Paise, expires: String) => s.move_dated(id, kind, qty, price, &expires);
            save_ingredient(ingredient: Ingredient) => s.save_ingredient(ingredient);
            remove_ingredient(id: i64) => s.remove_ingredient(id);
            count_stock(counted: Vec<(i64, i64)>) => s.count_stock(&counted);
            waste_batch(id: i64) => s.waste_batch(id);
            pack(code: String) => s.pack(&code);
            link_pack(code: String, ing: i64, qty: i64, expires: String) => s.link_pack(&code, ing, qty, &expires);
            scan_pack(code: String, expires: String) => s.scan_pack(&code, &expires);
            import_web(text: String) => s.import_web(&text);

            kitchen() => s.kitchen();
            kot_ready(no: i64, ready: bool) => s.kot_ready(no, ready);
            report(back: u64) => s.report(back);
            print_report(back: u64) => s.print_report(back);
            add_expense(what: String, amount: Paise, mode: PayMode) => s.add_expense(&what, amount, mode);
            remove_expense(id: i64) => s.remove_expense(id);

            buying() => s.buying();
            save_vendor(id: i64, name: String, phone: String) => s.save_vendor(id, &name, &phone);
            remove_vendor(id: i64) => s.remove_vendor(id);
            order_stock(vendor: i64, lines: Vec<(i64, i64)>) => s.order_stock(vendor, &lines);
            order_text(id: i64) => s.order_text(id);
            cancel_order(id: i64) => s.cancel_order(id);
            receive_order(id: i64, came: Vec<Came>, paid: Paise, mode: PayMode) => s.receive_order(id, &came, paid, mode);
            receive_bill(bill: SupplierBill, paid: Paise, mode: PayMode, said: String, staff: i64, photo: String) => s.receive_bill(&bill, paid, mode, &said, staff, &photo);
            pay_vendor(id: i64, amount: Paise, mode: PayMode) => s.pay_vendor(id, amount, mode);

            staff() => s.staff();
            save_staff(id: i64, name: String) => s.save_staff(id, &name);
            save_login(id: i64, job: Job, pin: Option<String>, pages: Vec<String>, owner: String) => s.save_login(id, job, pin.as_deref(), &pages, &owner);
            change_pin(old: String, new: String) => s.change_pin(&old, &new);
            remove_staff(id: i64) => s.remove_staff(id);
            learn_voice(id: i64, prints: Vec<Vec<f32>>) => s.learn_voice(id, &prints);
            knows_voices() => s.knows_voices();
            told() => s.told();
            speak(text: String, current: String, voice: Option<Vec<f32>>) => s.speak(&text, &current, voice.as_deref());
            save_noted(noted: Noted, photo: String, no_bill: bool) => s.save_noted(&noted, &photo, no_bill);
            goods_waiting() => s.goods_waiting();
            settle_goods(id: i64, keep: bool, pin: String) => s.settle_goods(id, keep, &pin);
            has_owner_pin() => s.has_owner_pin();
            save_owner_pin(old: String, new: String) => s.save_owner_pin(&old, &new);
            set_price(id: i64, price: Paise) => s.set_price(id, price);
            said_photo(id: i64) => s.said_photo(id);
            settle_told(id: i64, keep: bool, staff: Option<i64>) => s.settle_told(id, keep, staff);

            partner_hear(text: String, called: bool, asked: Asked) => s.partner_hear(&text, called, asked);
            partner_price(items: Vec<(i64, i64)>) => s.partner_price(&items);
            partner_order(items: Vec<(i64, i64)>, cash: bool, after: Option<i64>) => s.partner_order(&items, cash, after);
            partner_customer(id: i64, name: String, phone: String) => s.partner_customer(id, &name, &phone);
            partner_orders() => s.partner_orders();
            partner_cancel(id: i64) => s.partner_cancel(id);
            tokens() => s.tokens();
            guest_waiting() => s.guest_waiting();
            guest_settle(id: i64, accept: bool) => s.guest_settle(id, accept);

            owner_home(back: u64) => s.owner_home(back);
            owner_settle(id: i64, keep: bool) => s.owner_settle(id, keep);
            owner_noted(noted: Noted, photo: String, no_bill: bool) => s.owner_noted(&noted, &photo, no_bill);
            save_duty(id: i64, week: Week) => s.save_duty(id, week);
            save_place(spot: Spot) => s.save_place(spot);
            manager_home() => s.manager_home();
            manager_paid(id: i64, expected: Paise) => s.manager_paid(id, expected);
            owner_menu() => s.owner_menu();
            owner_off(id: i64, off: bool) => s.owner_off(id, off);
            owner_refund(id: i64, amount: Paise, mode: PayMode, why: String, refunded: Paise) => s.owner_refund(id, amount, mode, &why, refunded);
            owner_shop() => s.owner_shop();
            owner_save_shop(settings: Settings) => s.owner_save_shop(settings);
            my_day(staff: i64) => s.my_day(staff);
            my_check(staff: i64, leave: bool, spot: Option<Spot>) => s.my_check(staff, leave, spot);
            my_undo(staff: i64) => s.my_undo(staff);
            my_expense(staff: i64, what: String, amount: Paise) => s.my_expense(staff, &what, amount);
            my_goods_read(text: String) => s.my_goods_read(&text);
            my_goods(staff: i64, text: String, moves: Vec<StockSaid>, paid: Paise, photo: String, no_bill: bool) => s.my_goods(staff, &text, moves, paid, &photo, no_bill);
        }
    }
}
