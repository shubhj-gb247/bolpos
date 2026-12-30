//! GST and rounding, in whole paise.
use bolpos_types::{Paise, Totals};
use std::collections::BTreeMap;

/// Division that rounds halves up, for amounts that are never negative.
fn div(a: i64, b: i64) -> i64 {
    (a + b / 2) / b
}

/// `lines` is (price of one, quantity, GST percent). CGST and SGST are each half of the tax,
/// so they are rounded as halves: the printed numbers always add up to the printed total.
pub fn totals(lines: impl IntoIterator<Item = (Paise, i64, i64)>, inclusive: bool) -> Totals {
    let mut by_rate: BTreeMap<i64, i64> = BTreeMap::new();
    for (price, qty, gst) in lines {
        *by_rate.entry(gst).or_default() += price * qty;
    }
    let gross: i64 = by_rate.values().sum();
    let half: i64 = by_rate
        .iter()
        .map(|(gst, amount)| div(amount * gst, 2 * if inclusive { 100 + gst } else { 100 }))
        .sum();
    let sub = if inclusive { gross - 2 * half } else { gross };
    let raw = sub + 2 * half;
    let total = div(raw, 100) * 100;
    Totals { sub, cgst: half, sgst: half, round: total - raw, total }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_approved_design() {
        // 2 chai, 1 veg sandwich, 1 paneer tikka
        let t = totals([(3000, 2, 5), (9000, 1, 5), (22000, 1, 5)], false);
        assert_eq!(t, Totals { sub: 37000, cgst: 925, sgst: 925, round: 50, total: 38900 });
    }

    #[test]
    fn inclusive_prices_keep_the_menu_price() {
        let t = totals([(10500, 1, 5)], true);
        assert_eq!(t, Totals { sub: 10000, cgst: 250, sgst: 250, round: 0, total: 10500 });
    }

    #[test]
    fn always_adds_up() {
        for price in (1..40_000).step_by(37) {
            for inclusive in [false, true] {
                let t = totals([(price, 3, 5), (price + 11, 1, 18), (999, 1, 0)], inclusive);
                assert_eq!(t.sub + t.cgst + t.sgst + t.round, t.total);
                assert_eq!(t.total % 100, 0);
                assert!(t.round.abs() <= 50);
            }
        }
        assert_eq!(totals([], false), Totals::default());
    }
}
