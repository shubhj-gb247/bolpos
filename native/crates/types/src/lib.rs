//! Plain data shared by the core and every screen. Money is always whole paise, never a float.
use serde::{Deserialize, Serialize};

pub type Paise = i64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub sub: Paise,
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
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub item: i64,
    pub name: String,
    pub qty: i64,
    pub amount: Paise,
}

/// One table or takeaway. A free table has no lines.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    /// `T4` for a table, `P17` for a takeaway.
    pub key: String,
    pub label: String,
    pub lines: Vec<Line>,
    pub totals: Totals,
    /// The kitchen has not been told about the latest changes.
    pub unsent: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub name: String,
    pub address: String,
    pub gstin: String,
    pub upi: String,
    pub tables: i64,
    pub prices_include_gst: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub settings: Settings,
    pub menu: Vec<MenuItem>,
    pub orders: Vec<Order>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PayMode {
    Cash,
    Upi,
    Card,
}

impl PayMode {
    pub fn label(self) -> &'static str {
        match self {
            PayMode::Cash => "Cash",
            PayMode::Upi => "UPI",
            PayMode::Card => "Card",
        }
    }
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

#[cfg(test)]
mod tests {
    use super::rupees;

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
