//! GST and rounding, in whole paise.
use bolpos_types::{Discount, Paise, Totals};
use std::collections::BTreeMap;

/// Division that rounds halves up, for amounts that are never negative.
fn div(a: i64, b: i64) -> i64 {
    (a + b / 2) / b
}

/// `lines` is (price of one, quantity, GST percent). CGST and SGST are each half of the tax,
/// so they are rounded as halves: the printed numbers always add up to the printed total.
pub fn totals(lines: impl IntoIterator<Item = (Paise, i64, i64)>, discount: Discount, inclusive: bool) -> Totals {
    let mut by_rate: BTreeMap<i64, i64> = BTreeMap::new();
    for (price, qty, gst) in lines {
        *by_rate.entry(gst).or_default() += price * qty;
    }
    let gross: i64 = by_rate.values().sum();
    let off = match discount {
        Discount::None => 0,
        Discount::Percent(p) => div(gross * p, 10_000),
        Discount::Amount(a) => a.min(gross),
    };
    // GST is on the price after the discount, so each rate gets its share. The shares add up exactly.
    let mut before = 0;
    for amount in by_rate.values_mut() {
        let share = |x: i64| if gross == 0 { 0 } else { div(off * x, gross) };
        let mine = share(before + *amount) - share(before);
        before += *amount;
        *amount -= mine;
    }
    let half: i64 = by_rate
        .iter()
        .map(|(gst, amount)| div(amount * gst, 2 * if inclusive { 100 + gst } else { 100 }))
        .sum();
    let sub = if inclusive { gross - 2 * half } else { gross };
    let raw = sub - off + 2 * half;
    let total = div(raw, 100) * 100;
    Totals { sub, discount: off, cgst: half, sgst: half, round: total - raw, total }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_approved_design() {
        // 2 chai, 1 veg sandwich, 1 paneer tikka
        let t = totals([(3000, 2, 5), (9000, 1, 5), (22000, 1, 5)], Discount::None, false);
        assert_eq!(t, Totals { sub: 37000, discount: 0, cgst: 925, sgst: 925, round: 50, total: 38900 });
    }

    #[test]
    fn gst_is_charged_after_the_discount() {
        let t = totals([(10000, 1, 5), (10000, 1, 18)], Discount::Percent(1000), false);
        assert_eq!(t, Totals { sub: 20000, discount: 2000, cgst: 1035, sgst: 1035, round: 30, total: 20100 });
    }

    #[test]
    fn inclusive_prices_keep_the_menu_price() {
        let t = totals([(10500, 1, 5)], Discount::None, true);
        assert_eq!(t, Totals { sub: 10000, discount: 0, cgst: 250, sgst: 250, round: 0, total: 10500 });
    }

    #[test]
    fn always_adds_up() {
        for price in (1..40_000).step_by(37) {
            for inclusive in [false, true] {
                for off in [Discount::None, Discount::Percent(1250), Discount::Percent(10_000), Discount::Amount(777), Discount::Amount(99_999_999)] {
                    let t = totals([(price, 3, 5), (price + 11, 1, 18), (999, 1, 0)], off, inclusive);
                    assert_eq!(t.sub - t.discount + t.cgst + t.sgst + t.round, t.total);
                    assert_eq!(t.total % 100, 0);
                    assert!(t.round.abs() <= 50 && t.total >= 0);
                }
            }
        }
        assert_eq!(totals([], Discount::Amount(500), false), Totals::default());
    }
}
