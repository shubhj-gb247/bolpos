//! Plain data shared by the core and every screen. Money is always whole paise, never a float.
use serde::{Deserialize, Serialize};

pub type Paise = i64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub sub: Paise,
    #[serde(default)]
    pub discount: Paise,
    pub cgst: Paise,
    pub sgst: Paise,
    pub round: Paise,
    pub total: Paise,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MenuItem {
    pub id: i64,
    pub name: String,
    pub cat: String,
    pub price: Paise,
    /// Not on sale for now.
    pub off: bool,
    /// There is not enough stock for one more plate.
    pub out: bool,
}

/// A menu item with everything the menu screen can change. Id 0 is a new one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dish {
    pub id: i64,
    pub name: String,
    pub cat: String,
    pub price: Paise,
    pub gst: i64,
    /// Other names staff say, with commas between them.
    pub aliases: String,
    pub off: bool,
    /// Empty when it has none.
    #[serde(default)]
    pub barcode: String,
    /// (ingredient, thousandths of its unit for one plate)
    pub recipe: Vec<(i64, i64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ingredient {
    pub id: i64,
    pub name: String,
    /// kg, L or pc
    pub unit: String,
    /// Other names people say, with commas between them.
    pub aliases: String,
    /// In thousandths of the unit, like `low`.
    pub stock: i64,
    /// Warn at this level. 0 is never.
    pub low: i64,
    /// For one kg, litre or piece. 0 when unknown.
    pub cost: Paise,
    /// Who sells it. 0 is nobody.
    pub vendor: i64,
    /// What one batch gives, for a prep item such as gravy. 0 for one that is bought.
    pub makes: i64,
    /// (ingredient, amount) for one batch
    pub parts: Vec<(i64, i64)>,
    /// Stock with an expiry date, the earliest first.
    pub batches: Vec<Batch>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub id: i64,
    pub left: i64,
    /// Such as "3 Jan"
    pub expires: String,
    /// Days until then. Below 0 is expired.
    pub days: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuyLine {
    pub ing: i64,
    pub name: String,
    pub unit: String,
    pub qty: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vendor {
    pub id: i64,
    pub name: String,
    pub phone: String,
    pub owed: Paise,
    /// (time, note, amount), the newest first
    pub entries: Vec<(String, String, Paise)>,
    pub sells: Vec<BuyLine>,
    /// What is running low, and how much to order.
    pub low: Vec<BuyLine>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Purchase {
    pub id: i64,
    pub vendor: i64,
    pub name: String,
    pub time: String,
    pub lines: Vec<BuyLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Buying {
    pub vendors: Vec<Vendor>,
    /// Orders that have not come in yet.
    pub open: Vec<Purchase>,
    /// Low, but nobody is set to sell it.
    pub no_vendor: Vec<String>,
}

/// What Partner made of the words it heard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Heard {
    /// People talking to each other.
    NotMe,
    /// "Hey Partner" and nothing more.
    Hello,
    /// Dishes (id, plates), names that are not available now, and words that were not understood.
    Order { items: Vec<(i64, i64)>, out: Vec<String>, skipped: String },
    Cash,
    Upi,
    Cancel,
    Unclear,
}

/// What the screen has asked, so that a short answer is understood.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Asked {
    #[default]
    Nothing,
    CashOrUpi,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Staff {
    pub id: i64,
    pub name: String,
    /// Partner has learned the voice.
    pub known: bool,
    /// They have a PIN and can sign in.
    pub pin: bool,
    pub job: Job,
    /// Which pages they see when they are signed in. An owner sees all.
    pub pages: Vec<String>,
    pub week: Week,
}

/// Who did something, when it is not a person on the staff list. OWNER signs in with the owner's PIN.
pub const OWNER: i64 = -1;
pub const MANAGER: i64 = -2;

pub const PAGES: &[&str] = &["Billing", "Past bills", "Khata", "Kitchen", "Stock", "Buy", "Menu", "Shift", "Report", "Staff", "Settings"];
/// What the owner can open for staff. The rest is for the owner alone.
pub const STAFF_MAY: [&str; 9] = ["Billing", "Khata", "Kitchen", "Stock", "Shift", "Past bills", "Buy", "Menu", "Report"];

/// What a person is here. The same on the counter and on their phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Job {
    #[default]
    Staff,
    Manager,
    Owner,
}

impl Job {
    pub const ALL: [Job; 3] = [Job::Staff, Job::Manager, Job::Owner];

    pub fn label(self) -> &'static str {
        match self {
            Job::Staff => "Staff",
            Job::Manager => "Manager",
            Job::Owner => "Owner",
        }
    }

    /// The pages to start with. The owner can change them for each person.
    pub fn pages(self) -> Vec<String> {
        let all: &[&str] = match self {
            Job::Staff => &["Billing", "Khata", "Kitchen", "Stock", "Shift"],
            Job::Manager => &["Billing", "Khata", "Kitchen", "Stock", "Shift", "Buy"],
            Job::Owner => &STAFF_MAY,
        };
        all.iter().map(|p| (*p).to_owned()).collect()
    }

    pub fn phone(self) -> Role {
        match self {
            Job::Staff => Role::Staff,
            Job::Manager => Role::Manager,
            Job::Owner => Role::Owner,
        }
    }
}

/// Who is signed in at a computer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Me {
    /// People sign in here. Otherwise everybody sees everything.
    pub on: bool,
    /// 0 is nobody yet.
    pub id: i64,
    pub name: String,
    pub job: Job,
    pub pages: Vec<String>,
    /// Who can sign in.
    pub people: Vec<(i64, String)>,
}

impl Me {
    pub fn signed(&self) -> bool {
        !self.on || self.id != 0
    }
    /// An owner, or a shop where nobody signs in.
    pub fn boss(&self) -> bool {
        !self.on || (self.id != 0 && self.job == Job::Owner)
    }
    pub fn can(&self, page: &str) -> bool {
        self.boss() || self.pages.iter().any(|p| p == page)
    }
}

/// One change of the stock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub time: String,
    pub name: String,
    pub why: String,
    /// Above 0 when it came in.
    pub qty: i64,
    pub unit: String,
    pub who: String,
}

/// Something staff said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub id: i64,
    pub time: String,
    pub who: String,
    pub text: String,
    /// What the money was for. Empty when it was not an expense.
    pub what: String,
    pub amount: Paise,
    /// asked, counter, owner, saved, dropped, or empty when it was not an expense
    pub state: String,
    /// There is a photo of the bill.
    pub photo: bool,
}

/// One thing that came in, went out or was counted, as it was said.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StockSaid {
    pub ing: i64,
    pub name: String,
    pub unit: String,
    pub kind: StockMove,
    pub qty: i64,
}

/// Stock or money that was told by voice, for a person to check.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Noted {
    pub text: String,
    /// What the money was for, when nothing moved.
    pub what: String,
    /// Cash that was paid.
    pub amount: Paise,
    pub moves: Vec<StockSaid>,
    /// Who said it. 0 when the voice is not known.
    pub staff: i64,
}

/// What a sentence at the main app asks for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Spoken {
    /// Dishes for a table: the same words go to `run` or `hear`.
    Order,
    Answer(String),
    /// To be checked, and who could have said it.
    Check(Noted, Vec<Staff>),
    /// The bill to take money for.
    Pay(String, PayMode),
    /// A new price for a dish, to be confirmed.
    Price { id: i64, name: String, old: Paise, new: Paise },
    /// A dish to add: its name and price.
    NewDish(String, Paise),
    /// The name of a page.
    Page(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StaffBook {
    pub staff: Vec<Staff>,
    /// Today's, the newest first.
    pub said: Vec<Told>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartnerOrder {
    pub id: i64,
    /// The token, such as P4.
    pub key: String,
    pub label: String,
    /// Cash or UPI
    pub how: String,
    pub name: String,
    pub phone: String,
    pub items: String,
    pub total: Paise,
    pub time: String,
    /// The token of the order this one was added to.
    pub after: Option<String>,
    pub paid: bool,
    /// Every dish is made.
    pub ready: bool,
}

/// The token display.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tokens {
    pub preparing: Vec<String>,
    /// The newest first.
    pub ready: Vec<String>,
}

/// What the customer sees of the bill at the counter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CustomerView {
    pub order: Option<Order>,
    pub qr: Option<Qr>,
    /// A bill that was paid a moment ago.
    pub paid: Option<Paise>,
}

/// What one pack with a barcode holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    pub ing: i64,
    pub name: String,
    pub unit: String,
    pub qty: i64,
}

/// One line of a delivery.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Came {
    pub ing: i64,
    pub qty: i64,
    /// For the whole line. 0 when unknown.
    pub price: Paise,
    /// YYYY-MM-DD, or empty
    pub expires: String,
}

/// One line of a supplier's bill, read from a photo and then checked by a person.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BillLine {
    /// As it stands on the bill.
    pub text: String,
    /// 0 is a new ingredient, made from `name` and `unit`.
    pub ing: i64,
    pub name: String,
    /// kg, L or pc
    pub unit: String,
    pub qty: i64,
    /// For the whole line.
    pub price: Paise,
    /// YYYY-MM-DD, or empty
    #[serde(default)]
    pub expires: String,
    /// It was easy to read.
    pub sure: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SupplierBill {
    /// 0 is a new one, made from `vendor_name`.
    pub vendor: i64,
    pub vendor_name: String,
    pub no: String,
    pub lines: Vec<BillLine>,
    /// With tax and discounts, as printed.
    pub total: Paise,
}

/// What another computer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Till,
    Kitchen,
    Partner,
    Kiosk,
    Tokens,
    /// The owner's phone.
    Owner,
    /// A staff member's phone.
    Staff,
    /// The manager's phone: the team, Partner's orders and stock, no sales.
    Manager,
}

impl Role {
    pub const ALL: [Role; 8] = [Role::Till, Role::Kitchen, Role::Partner, Role::Kiosk, Role::Tokens, Role::Owner, Role::Manager, Role::Staff];

    /// These run the phone app. The others run this same program.
    pub fn is_phone(self) -> bool {
        matches!(self, Role::Owner | Role::Manager | Role::Staff)
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Till => "Second billing counter",
            Role::Kitchen => "Kitchen screen",
            Role::Partner => "Partner",
            Role::Kiosk => "Kiosk",
            Role::Tokens => "Token display",
            Role::Owner => "Owner's phone",
            Role::Staff => "Staff phone",
            Role::Manager => "Manager's phone",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub role: Role,
    /// What is typed on it to connect. Empty for an owner's phone that has connected once.
    pub code: String,
    /// It asked for something a moment ago.
    pub here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceBook {
    pub devices: Vec<Device>,
    /// This computer on the local network.
    pub address: Option<String>,
    /// Why others cannot connect.
    pub problem: Option<String>,
    /// The relay for the owner's phone: its address, and whether it is connected or why not.
    pub relay: Option<(String, Result<bool, String>)>,
}

/// How this computer works. No role is a billing computer with its own data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LinkInfo {
    pub role: Option<Role>,
}

/// Seven days from Monday: (start, end) in minutes after midnight, or None for a day off.
pub type Week = [Option<(i64, i64)>; 7];

/// Where a phone is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub lat: f64,
    pub lon: f64,
    /// Right to this many metres.
    pub sure: f64,
}

/// From check-in to check-out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Visit {
    pub came: String,
    pub went: Option<String>,
    /// Never checked out.
    pub forgot: bool,
    /// Metres from the restaurant. None when not known.
    pub came_far: Option<i64>,
    pub went_far: Option<i64>,
}

/// One staff member on one day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub week: Week,
    /// Duty on that day.
    pub today: Option<(i64, i64)>,
    /// Minutes after the start of duty, when they came or until now.
    pub late: i64,
    pub now_in: bool,
    pub visits: Vec<Visit>,
}

/// The owner's phone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnerHome {
    pub shop: String,
    pub time: String,
    pub report: Report,
    /// Sales in each of the 24 hours.
    pub hours: Vec<Paise>,
    pub wasted: Paise,
    /// Bills that are not paid yet.
    pub open: Vec<(String, Paise)>,
    pub team: Vec<Person>,
    /// Goods without a bill.
    pub waiting: Vec<Told>,
    pub stock: Vec<Ingredient>,
    /// The restaurant's place is saved.
    pub has_place: bool,
}

/// A staff member's phone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MyDay {
    pub name: String,
    pub week: Week,
    /// Today, from Monday.
    pub weekday: usize,
    pub now_in: bool,
    /// Worked today.
    pub minutes: i64,
    pub can_undo: bool,
    pub visits: Vec<Visit>,
    /// What they paid in cash today.
    pub spent: Vec<Expense>,
    /// Goods they told about in the last days, the newest first.
    pub goods: Vec<Told>,
}

/// Everything on the manager's phone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ManagerHome {
    pub shop: String,
    pub time: String,
    pub team: Vec<Person>,
    /// Orders from Partner and the kiosk that are not paid yet.
    pub orders: Vec<PartnerOrder>,
    /// Without what it cost.
    pub stock: Vec<Ingredient>,
}

/// Minutes after midnight as "9:00 am".
pub fn at(minutes: i64) -> String {
    let h = minutes / 60 % 24;
    format!("{}:{:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, minutes % 60, if h < 12 { "am" } else { "pm" })
}

/// A link that opens a WhatsApp chat with the text typed in. A 10 digit number is taken as Indian.
pub fn whatsapp(phone: &str, text: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_start_matches('0');
    let to = match digits.len() {
        10 => format!("91{digits}"),
        11..=15 => digits.to_owned(),
        _ => return None,
    };
    let text: String = text.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    Some(format!("https://wa.me/{to}?text={text}"))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MenuBook {
    pub dishes: Vec<Dish>,
    pub ingredients: Vec<Ingredient>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Discount {
    #[default]
    None,
    /// Hundredths of a percent
    Percent(i64),
    Amount(Paise),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaidBill {
    pub id: i64,
    pub no: i64,
    pub label: String,
    pub time: String,
    pub items: String,
    pub paid_by: String,
    pub total: Paise,
    pub refunded: Paise,
    /// Whose khata it went on.
    pub khata: Option<String>,
    /// Who took the payment, and who gave money back.
    pub who: String,
    pub refunded_by: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PastBills {
    pub day: String,
    pub today: String,
    pub bills: Vec<PaidBill>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub item: i64,
    pub name: String,
    pub qty: i64,
    pub amount: Paise,
    /// Plates the kitchen knows about. More than `qty` when some were cancelled since.
    #[serde(default)]
    pub sent: i64,
    /// Plates the kitchen has marked ready.
    #[serde(default)]
    pub ready: i64,
}

impl Line {
    /// Plates that are not sent yet, in the kitchen, and on the table.
    pub fn places(&self) -> (i64, i64, i64) {
        let known = self.qty.min(self.sent);
        let ready = self.ready.clamp(0, known);
        (self.qty - known, known - ready, ready)
    }
}

/// One table or takeaway. A free table has no lines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Order {
    /// `T4` for a table, `P17` for a takeaway.
    pub key: String,
    pub label: String,
    pub lines: Vec<Line>,
    pub totals: Totals,
    pub discount: Discount,
    /// The kitchen has not been told about the latest changes.
    pub unsent: bool,
    /// Dishes the kitchen still has to be told to stop: item, name, plates.
    #[serde(default)]
    pub cancelled: Vec<(i64, String, i64)>,
    /// When the order was started, in milliseconds. 0 for a free table.
    #[serde(default)]
    pub opened: i64,
    /// When the oldest ticket that the kitchen has not finished was sent. 0 when there is none.
    #[serde(default)]
    pub waiting: i64,
    /// The bill was printed and nothing changed since, so they are about to pay.
    #[serde(default)]
    pub billed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub name: String,
    pub address: String,
    pub gstin: String,
    pub upi: String,
    pub tables: i64,
    pub prices_include_gst: bool,
    /// Keep selling a dish after its ingredients have run out.
    #[serde(default)]
    pub sell_without_stock: bool,
    /// `net <address>`, `name <printer>`, or empty for the system print window.
    #[serde(default)]
    pub printer: String,
    /// 58 mm paper. Otherwise 80 mm.
    #[serde(default)]
    pub narrow: bool,
    /// Print tickets and bills without being asked.
    #[serde(default)]
    pub auto_print: bool,
}

/// An order from a customer's own phone that waits at the counter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GuestOrder {
    pub id: i64,
    pub label: String,
    pub items: String,
    pub total: Paise,
    pub time: String,
}

/// The QR code of each table, when customers may order from their phones.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GuestBook {
    pub on: bool,
    /// They work on any network. Otherwise only on the restaurant's Wi-Fi.
    pub anywhere: bool,
    pub shop: String,
    /// (table, the link, its QR)
    pub tables: Vec<(String, String, Qr)>,
    /// Why the links cannot be made or do not work now.
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub settings: Settings,
    pub menu: Vec<MenuItem>,
    pub orders: Vec<Order>,
    /// The time on the billing computer, because another counter's clock can be wrong.
    #[serde(default)]
    pub now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PayMode {
    Cash,
    Upi,
    Card,
    Khata,
}

impl PayMode {
    pub fn label(self) -> &'static str {
        match self {
            PayMode::Cash => "Cash",
            PayMode::Upi => "UPI",
            PayMode::Card => "Card",
            PayMode::Khata => "Khata",
        }
    }
}

/// A credit customer as typed at the till.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Who {
    pub name: String,
    pub phone: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub phone: String,
    pub owes: Paise,
    /// (when, what, amount, who did it), newest first
    pub entries: Vec<(String, String, Paise, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StockMove {
    Received,
    Wasted,
    /// Taken out by hand, without a bill.
    Used,
    /// A prep item made in the kitchen.
    Made,
    Counted,
}

impl StockMove {
    pub fn label(self) -> &'static str {
        match self {
            StockMove::Received => "Received",
            StockMove::Wasted => "Wasted",
            StockMove::Used => "Used",
            StockMove::Made => "Made",
            StockMove::Counted => "Counted",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenShift {
    pub since: String,
    pub who: String,
    pub opening: Paise,
    pub bills: Paise,
    pub khata: Paise,
    pub refunds: Paise,
    pub expenses: Paise,
    /// What the drawer should hold now.
    pub expected: Paise,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PastShift {
    pub opened: String,
    pub closed: String,
    pub opening: Paise,
    pub expected: Paise,
    pub counted: Paise,
    pub note: String,
    pub opened_by: String,
    pub closed_by: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShiftBook {
    pub open: Option<OpenShift>,
    pub past: Vec<PastShift>,
}

pub fn short_or_extra(diff: Paise) -> String {
    match diff {
        0 => "Cash matches".into(),
        d if d < 0 => format!("{} short", rupees(-d)),
        d => format!("{} extra", rupees(d)),
    }
}

/// A kitchen ticket. A line below 0 is cancelled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ticket {
    pub no: i64,
    pub label: String,
    pub time: String,
    pub minutes: i64,
    pub lines: Vec<(String, i64)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kitchen {
    pub waiting: Vec<Ticket>,
    /// The last few that were marked ready.
    pub done: Vec<Ticket>,
    /// Which days the forecast comes from. Empty when there are no sales yet.
    pub basis: String,
    /// (dish, plates)
    pub expect: Vec<(String, i64)>,
    /// (ingredient, how much is missing)
    pub buy: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Expense {
    pub id: i64,
    pub what: String,
    pub amount: Paise,
    pub mode: String,
    /// A payment to a vendor, which stays.
    pub fixed: bool,
    /// Who spent it, or else who typed it.
    pub who: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub day: String,
    /// Today as 2027-01-31, for choosing another day.
    pub today: String,
    pub bills: i64,
    pub sales: Paise,
    pub discounts: Paise,
    pub gst: Paise,
    pub refunds: Paise,
    pub expenses: Paise,
    /// Sales less refunds and expenses.
    pub left: Paise,
    pub modes: Vec<(String, Paise)>,
    pub khata_back: Paise,
    pub dishes: Vec<(String, i64)>,
    pub wasted: Vec<(String, String)>,
    /// Counted less than, or more than, the app expected.
    pub differences: Vec<(String, String)>,
    pub spent: Vec<Expense>,
}

/// A paper slip: a kitchen ticket or a bill.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slip {
    pub title: String,
    pub head: Vec<String>,
    pub rows: Vec<(String, String)>,
    pub sums: Vec<(String, String)>,
    pub foot: String,
}

/// What every action gives back: the fresh state, a line to show, and slips to print.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub state: State,
    pub note: String,
    /// The order the screen should now show.
    pub open: Option<String>,
    pub slips: Vec<Slip>,
}

/// A QR code as an SVG path on a `size` x `size` grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Qr {
    pub path: String,
    pub size: usize,
}

/// `12345600` paise -> `₹1,23,456`. Paise are shown only when there are some.
pub fn rupees(p: Paise) -> String {
    let abs = p.unsigned_abs();
    let (whole, paise) = ((abs / 100).to_string(), abs % 100);
    let mut out = String::new();
    let n = whole.len();
    for (i, c) in whole.chars().enumerate() {
        let left = n - i;
        // Indian grouping: a comma before the last 3 digits, then before every 2.
        if i > 0 && (left == 3 || (left > 3 && left % 2 == 1)) {
            out.push(',');
        }
        out.push(c);
    }
    let sign = if p < 0 { "−" } else { "" };
    if paise == 0 {
        format!("{sign}₹{out}")
    } else {
        format!("{sign}₹{out}.{paise:02}")
    }
}

/// Reads what a person typed as a whole number of the smallest part: `fixed("₹12.5", 2)` is 1250.
/// More decimals than `places` is refused, not rounded.
pub fn fixed(text: &str, places: usize) -> Option<i64> {
    let t: String = text.trim().trim_start_matches('₹').chars().filter(|c| *c != ',' && *c != ' ').collect();
    let (whole, part) = t.split_once('.').unwrap_or((&t, ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && part.is_empty()) || !digits(whole) || !digits(part) || part.len() > places || whole.len() > 9 {
        return None;
    }
    format!("{whole}{part:0<places$}").parse().ok()
}

/// Recipes are typed in grams, ml or pieces: (what to show, decimals that fit in a thousandth of the unit).
pub fn small(unit: &str) -> (&'static str, usize) {
    match unit {
        "kg" => ("g", 0),
        "L" => ("ml", 0),
        _ => ("pc", 3),
    }
}

/// The opposite of `fixed`: 1250 with 2 places is "12.5".
pub fn plain(n: i64, places: usize) -> String {
    if n < 0 {
        return format!("-{}", plain(-n, places));
    }
    let one = 10i64.pow(places as u32);
    let part = format!("{:0places$}", n % one);
    match part.trim_end_matches('0') {
        "" => (n / one).to_string(),
        part => format!("{}.{part}", n / one),
    }
}

#[cfg(test)]
mod tests {
    use super::{fixed, plain, rupees};

    #[test]
    fn typed_numbers() {
        for (t, places, n) in [("₹ 1,200", 2, Some(120000)), ("12.5", 2, Some(1250)), (".5", 2, Some(50)), ("5", 0, Some(5)), ("5.5", 0, None), ("", 2, None), ("-4", 2, None), ("abc", 2, None), ("1.234", 2, None)] {
            assert_eq!(fixed(t, places), n, "{t}");
        }
        assert_eq!([plain(1250, 2), plain(3000, 2), plain(5, 2), plain(7, 0)], ["12.5", "30", "0.05", "7"]);
    }

    #[test]
    fn indian_grouping() {
        for (p, s) in [
            (0, "₹0"),
            (5, "₹0.05"),
            (99900, "₹999"),
            (100000, "₹1,000"),
            (1842000, "₹18,420"),
            (12345650, "₹1,23,456.50"),
            (1234567800, "₹1,23,45,678"),
            (-50, "−₹0.50"),
        ] {
            assert_eq!(rupees(p), s);
        }
    }
}

/// What the microphone button is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Voice {
    /// The voice pack is not on this computer yet.
    #[default]
    Missing,
    /// Megabytes so far, and in all.
    Downloading(u64, u64),
    Ready,
    Listening,
    Thinking,
}
