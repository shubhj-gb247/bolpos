//! "दस किलो प्याज आया", "two litre milk wasted", "प्याज खत्म": what happened to the stock, in words.
use crate::{command::words, spent, spoken};
use bolpos_types::*;
use StockMove::*;

/// The same thing in the languages of a kitchen. An ingredient with one of these names answers to all of them.
const SAME: &[&str] = &[
    "milk,दूध,doodh,dudh,मिल्क", "onion,प्याज,प्याज़,कांदा,pyaz,pyaaz,ओनियन", "tomato,टमाटर,tamatar,टोमेटो", "potato,आलू,aloo,aalu,पोटैटो,बटाटा", "paneer,पनीर", "tea leaves,tea,चाय पत्ती,चायपत्ती,पत्ती,chai patti",
    "coffee powder,coffee,कॉफी पाउडर,कॉफी", "sugar,चीनी,शक्कर,cheeni,chini,शुगर", "bread,ब्रेड,डबल रोटी,डबलरोटी", "pav,पाव", "butter,मक्खन,बटर,makhan", "cheese slice,cheese,चीज़ स्लाइस,चीज़,चीज", "maggi noodles,maggi,मैगी,नूडल्स,नूडल",
    "oil,तेल,tel,ऑयल", "rice,चावल,chawal,राइस", "ice cream,आइसक्रीम,आइस क्रीम", "cold drink bottle,cold drink,कोल्ड ड्रिंक,कोल्डड्रिंक", "gulab jamun,गुलाब जामुन", "samosa,समोसा,समोसे", "flour,atta,wheat flour,आटा", "maida,मैदा", "besan,gram flour,बेसन",
    "dal,lentils,दाल", "salt,नमक,namak", "ghee,घी", "curd,yogurt,yoghurt,dahi,दही", "cream,malai,मलाई,क्रीम", "khoya,mawa,खोया,मावा", "ginger,अदरक,adrak", "garlic,लहसुन,lahsun", "green chilli,chilli,हरी मिर्च,मिर्च,mirch", "coriander,धनिया,dhaniya",
    "lemon,नींबू,निम्बू,nimbu", "capsicum,शिमला मिर्च", "cabbage,पत्ता गोभी,पत्तागोभी", "cauliflower,फूल गोभी,फूलगोभी,गोभी", "carrot,गाजर", "peas,मटर,matar", "cucumber,खीरा", "spinach,पालक,palak", "mint,पुदीना", "egg,eggs,अंडा,अंडे,anda", "chicken,चिकन,मुर्गा", "mutton,मटन", "fish,मछली",
    "banana,केला,केले", "mango,आम", "ice,बर्फ", "water bottle,पानी की बोतल", "masala,मसाला", "turmeric,हल्दी,haldi", "cumin,जीरा,jeera",
];

const WASTED: &str = "खराब बर्बाद बरबाद फेंक फेंका फेंकी फेंके फेंकना फेंकनी वेस्ट वेस्टेज सड़ सढ़ सढ सड़ा सड़ी सड़े गिर गिरा गिरी गिरे टूट टूटा टूटी टूटे फट फटा फटी wasted waste wastage spoiled spoilt rotten threw kharab phenk phenka";
const USED: &str = "इस्तेमाल यूज यूज्ड used use istemal";
const OVER: &str = "खत्म finished khatam khatm over";
const LEFT: &str = "बचा बची बचे बाकी left remaining bacha bachi bache baki";
const CAME: &str = "आया आयी आए आये आई मंगाया मंगाए मंगाई मंगवाया मंगवाई मंगवाए मगाया मगाई मगाए लाया लाए लाये लाई खरीदा खरीदी खरीदे मिला मिली मिले जोड़ जोड़ो ऐड एड received came bought add added aaya aya aayi ayi aaye aye";
const HOW_MUCH: &str = "कितना कितनी कितने कित्ता kitna kitni kitne much many";
/// "जोड़ दो", "फेंक दो": here दो is not a number.
const ROOTS: &str = "कर लिख जोड़ डाल फेंक दे हटा घटा रख चढ़ा ऐड एड kar likh jod daal";
const FILLER: &str = "का के की को में मे से ने है हैं था थे थी हुआ हुए हुई हो आ गया गए गई गयी दिया दी दिए दे लो ले लिया ली कर करो करना करदो लिख लिखो लिखना डाल डालो डाला और एंड व आज अभी सुबह नया नई स्टॉक माल पूरा सब कुल अब तो भी ही \
    and of the is are has have in to stock more new today we got ka ke ki hai hain gaya gayi gaye ho kar do diya aur aaj how there";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
    Kg,
    Gram,
    Litre,
    Ml,
    Piece,
    Dozen,
}

const UNITS: &[(Unit, &str)] = &[
    (Unit::Kg, "किलो केजी किलोग्राम kg kgs kilo kilos"),
    (Unit::Gram, "ग्राम g gm gms gram grams"),
    (Unit::Litre, "लीटर लिटर l ltr litre litres liter liters"),
    (Unit::Ml, "एमएल मिलीलीटर ml"),
    (Unit::Dozen, "दर्जन डजन dozen darjan"),
    (Unit::Piece, "पीस नग पैकेट पैक बोतल अदद pc pcs piece pieces packet packets bottle bottles"),
];

impl Unit {
    /// What the stock list calls it, and how many thousandths one of these is.
    fn base(self) -> (&'static str, i64) {
        match self {
            Unit::Kg => ("kg", 1000),
            Unit::Gram => ("kg", 1),
            Unit::Litre => ("L", 1000),
            Unit::Ml => ("L", 1),
            Unit::Piece => ("pc", 1000),
            Unit::Dozen => ("pc", 12_000),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    /// Thousandths, and the unit when it was said.
    Much(i64, Option<Unit>),
    Thing(i64),
    Price(Paise),
    /// "तीस रुपये किलो"
    Rate(Paise, Unit),
}

fn exact(word: &str, list: &str) -> bool {
    let plain = |w: &str| w.replace('़', "");
    list.split_whitespace().any(|w| plain(w) == plain(word))
}

/// Exactly, or for words of some length also by sound.
fn like(word: &str, list: &str) -> bool {
    exact(word, list) || (word.chars().count() > 3 && list.split_whitespace().any(|w| w.chars().count() > 3 && spoken::far(w, word) <= 0.2))
}

fn unit(word: &str) -> Option<Unit> {
    UNITS.iter().find(|(_, names)| like(word, names)).map(|u| u.0)
}

/// Every name an ingredient answers to.
fn names(i: &Ingredient) -> Vec<String> {
    let mut all = vec![i.name.clone()];
    all.extend(i.aliases.split(',').map(|a| a.trim().to_owned()).filter(|a| !a.is_empty()));
    let known: Vec<String> = all.iter().map(|n| n.to_lowercase()).collect();
    all.extend(SAME.iter().filter(|g| g.split(',').any(|n| known.iter().any(|k| k == n))).flat_map(|g| g.split(',').map(str::to_owned)));
    all
}

/// "2.5" stays one number, and "5kg" becomes two words. Thousandths follow a mark that no word has.
fn tidy(text: &str) -> Vec<String> {
    const MARK: char = 'ƥ';
    let c: Vec<char> = text.chars().collect();
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
        let (before, after) = (i > 0 && c[i - 1].is_numeric(), c.get(i + 1).is_some_and(|n| n.is_numeric()));
        match x {
            '.' if before && after => out.push(MARK),
            ',' if before && after => {}
            _ if before && x.is_alphabetic() => out.extend([' ', *x]),
            _ => out.push(*x),
        }
    }
    words(&out).into_iter().map(|w| w.replace(MARK, ".")).collect()
}

/// The ingredient that starts at this word, and how many words it takes. An Err names two that sound the same.
pub(crate) fn thing(words: &[String], book: &[(i64, Vec<String>)], sure: bool) -> Result<Option<(i64, usize)>, (i64, i64)> {
    let mut found: Vec<(usize, f32, i64)> = Vec::new();
    for n in 1..=3.min(words.len()) {
        for (id, names) in book {
            let best = names.iter().filter_map(|name| spoken::near(&words[..n], name)).fold(f32::MAX, f32::min);
            if best <= if sure { 0.05 } else { 1.2 } {
                found.push((n, best, *id));
            }
        }
    }
    // The longest name first, unless a shorter one fits much better.
    found.sort_by(|a, b| (a.1 - a.0 as f32 * 0.6).total_cmp(&(b.1 - b.0 as f32 * 0.6)));
    let Some(&(n, d, id)) = found.first() else { return Ok(None) };
    match found.iter().find(|f| f.2 != id && f.0 == n && f.1 - d < 0.3) {
        Some(other) if d > 0.05 || other.1 <= 0.05 => Err((id, other.2)),
        _ => Ok(Some((id, n))),
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Said {
    /// What moved, and what was paid for it.
    Moved(Vec<StockSaid>, Paise),
    /// "दूध कितना है"
    HowMuch(Vec<i64>),
}

/// None when it is not about stock. An Err when it is, but something is missing.
pub(crate) fn read_stock(text: &str, stock: &[Ingredient]) -> Result<Option<Said>, String> {
    let words = tidy(text);
    let book: Vec<(i64, Vec<String>)> = stock.iter().map(|i| (i.id, names(i))).collect();
    let one = |id: i64| stock.iter().find(|i| i.id == id).unwrap();
    let (mut parts, mut unknown) = (Vec::new(), Vec::new());
    let (mut kind, mut ask, mut odd, mut twins) = (None::<(u8, StockMove)>, false, false, None);
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        if let Ok(Some((id, n))) = thing(&words[i..], &book, true) {
            parts.push(Part::Thing(id));
            i += n;
            continue;
        }
        if (w == "दो" || w == "do") && i > 0 && exact(&words[i - 1], ROOTS) {
            i += 1;
            continue;
        }
        if let Some((much, n)) = spent::number_at(&words[i..]) {
            i += n;
            let Some(much) = much else {
                odd = true;
                continue;
            };
            let next = words.get(i).map(String::as_str).unwrap_or_default();
            let before = i > n && spent::rupees_word(&words[i - n - 1]);
            if spent::rupees_word(next) || before {
                i += !before as usize;
                let paise = much / 10;
                match words.get(i).and_then(|w| unit(w)) {
                    // "तीस रुपये किलो", but not "तीस रुपये का दो किलो"
                    Some(u) => {
                        parts.push(Part::Rate(paise, u));
                        i += 1;
                    }
                    None => parts.push(Part::Price(paise)),
                }
            } else {
                let u = unit(next);
                parts.push(Part::Much(much, u));
                i += u.is_some() as usize;
            }
            continue;
        }
        // What was wasted also "came" in "खराब माल आया", so the clearer word wins.
        let said = [(WASTED, 0, Wasted), (USED, 1, Used), (OVER, 2, Counted), (LEFT, 3, Counted), (CAME, 4, Received)].into_iter().find(|k| exact(w, k.0));
        let said = said.or_else(|| if exact(w, FILLER) { None } else { [(WASTED, 0, Wasted), (USED, 1, Used), (OVER, 2, Counted), (LEFT, 3, Counted), (CAME, 4, Received)].into_iter().find(|k| like(w, k.0)) });
        if let Some((_, rank, k)) = said {
            if kind.is_none_or(|(old, _)| rank < old) {
                kind = Some((rank, k));
            }
        } else if like(w, HOW_MUCH) {
            ask = true;
        } else if !exact(w, FILLER) && unit(w).is_none() {
            match thing(&words[i..], &book, false) {
                Ok(Some((id, n))) => {
                    parts.push(Part::Thing(id));
                    i += n;
                    continue;
                }
                Err(pair) => twins = Some(pair),
                Ok(None) => {
                    // "प्याजाया": the engine runs the two words together.
                    let name = ["ाया", "ाए", "ाई"].iter().find_map(|end| w.strip_suffix(end)).map(|n| [n.to_owned()]);
                    match name.and_then(|n| thing(&n, &book, true).ok().flatten()) {
                        Some((id, _)) => {
                            parts.push(Part::Thing(id));
                            kind = kind.or(Some((4, Received)));
                        }
                        None => unknown.push(w.to_owned()),
                    }
                }
            }
        }
        i += 1;
    }

    let things: Vec<i64> = parts.iter().filter_map(|p| if let Part::Thing(id) = p { Some(*id) } else { None }).collect();
    let much: Vec<(i64, Option<Unit>)> = parts.iter().filter_map(|p| if let Part::Much(n, u) = p { Some((*n, *u)) } else { None }).collect();
    if ask {
        return Ok((!things.is_empty() && much.is_empty() && unknown.is_empty() && kind.is_none_or(|k| k.0 == 3)).then_some(Said::HowMuch(things)));
    }
    // Only stock is weighed, so without "came" or "wasted" a weight is enough: it came.
    let weighed = much.iter().any(|m| matches!(m.1, Some(Unit::Kg | Unit::Gram | Unit::Litre | Unit::Ml)));
    if odd {
        // The number was next to its unit, so the unit is still among the words.
        return if words.iter().any(|w| matches!(unit(w), Some(Unit::Kg | Unit::Gram | Unit::Litre | Unit::Ml))) { Err("Did not get the number. Please say it again".into()) } else { Ok(None) };
    }
    let Some((rank, kind)) = kind.or(weighed.then_some((4, Received))) else { return Ok(None) };
    if let Some((a, b)) = twins.filter(|_| weighed) {
        return Err(format!("That could be {} or {}. Please say the full name", one(a).name, one(b).name));
    }
    if things.is_empty() {
        return if weighed && !unknown.is_empty() { Err(format!("“{}” is not in the stock list. Add it on the Stock page first", unknown.join(" "))) } else { Ok(None) };
    }
    if much.is_empty() {
        return match rank {
            // "प्याज और टमाटर खत्म"
            2 if unknown.is_empty() => Ok(Some(Said::Moved(things.iter().map(|id| line(one(*id), Counted, 0)).collect(), 0))),
            // "दूध के दो सौ रुपये दिए" is money, and somebody else reads that.
            _ if parts.iter().any(|p| matches!(p, Part::Price(_))) || !unknown.is_empty() => Ok(None),
            2 => Ok(None),
            _ => Err(format!("How much {}? Say it with the amount, such as: दो किलो", one(things[0]).name)),
        };
    }
    if !unknown.is_empty() {
        // "दो किलो प्याज और पांच किलो भिंडी": better nothing than half of it.
        return if weighed { Err(format!("Did not understand “{}”. It may not be in the stock list", unknown.join(" "))) } else { Ok(None) };
    }
    // Amount and thing take turns, all the way in the same order.
    let turns: Vec<Part> = parts.iter().copied().filter(|p| matches!(p, Part::Much(..) | Part::Thing(_))).collect();
    let fair = turns.len() % 2 == 0 && turns.chunks(2).all(|c| matches!((c[0], c[1], turns[0]), (Part::Much(..), Part::Thing(_), Part::Much(..)) | (Part::Thing(_), Part::Much(..), Part::Thing(_))));
    if !fair {
        return Err("Say the amount for each thing, such as: दो किलो प्याज, पांच लीटर दूध".into());
    }
    // "दो किलो प्याज खत्म": that much was used.
    let kind = if rank == 2 { Used } else { kind };
    let mut lines = Vec::new();
    for (id, (n, u)) in things.iter().zip(&much) {
        let i = one(*id);
        let factor = match u.map(Unit::base) {
            Some((base, _)) if base != i.unit => return Err(format!("{} is counted in {}. Please say it that way", i.name, unit_name(&i.unit))),
            Some((_, f)) => f,
            None => 1000,
        };
        let qty = (*n as i128 * factor as i128 / 1000) as i64;
        if !(1..=100_000_000).contains(&qty) && !(kind == Counted && qty == 0) {
            return Err(format!("That amount of {} cannot be right. Please say it again", i.name));
        }
        lines.push(line(i, kind, qty));
    }
    let prices: Vec<Part> = parts.iter().copied().filter(|p| matches!(p, Part::Price(_) | Part::Rate(..))).collect();
    let paid = match prices.as_slice() {
        [] => 0,
        _ if kind != Received => return Ok(None),
        [Part::Price(p)] => *p,
        [Part::Rate(p, u)] if lines.len() == 1 && u.base().0 == lines[0].unit => (lines[0].qty as i128 * *p as i128 / u.base().1 as i128) as i64,
        _ => return Err("Say one price at a time".into()),
    };
    Ok(Some(Said::Moved(lines, paid)))
}

fn unit_name(unit: &str) -> &str {
    match unit {
        "L" => "litres",
        "pc" => "pieces",
        u => u,
    }
}

fn line(i: &Ingredient, kind: StockMove, qty: i64) -> StockSaid {
    StockSaid { ing: i.id, name: i.name.clone(), unit: i.unit.clone(), kind, qty }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(text: &str, stock: &[Ingredient]) -> String {
        match read_stock(text, stock) {
            Ok(None) => "-".into(),
            Err(e) => format!("? {e}"),
            Ok(Some(Said::HowMuch(ids))) => format!("ask {}", ids.len()),
            Ok(Some(Said::Moved(m, paid))) => {
                let lines: Vec<String> = m.iter().map(|m| format!("{} {} {}{}", m.kind.label(), m.name, plain(m.qty, 3), m.unit)).collect();
                lines.join(", ") + &if paid > 0 { format!(" for {}", paid / 100) } else { String::new() }
            }
        }
    }

    #[test]
    fn stock_in_words() {
        let stock = crate::Shop::in_memory().unwrap().stock().unwrap();
        let show = |text: &str| show(text, &stock);
        for (said, want) in [
            ("दस किलो प्याज आया है", "Received Onion 10kg"),
            ("10 kg pyaaz aya hai", "Received Onion 10kg"),
            ("10kg onion", "Received Onion 10kg"),
            ("दूध पांच लीटर आया", "Received Milk 5L"),
            ("ढाई किलो पनीर आ गया", "Received Paneer 2.5kg"),
            ("डेढ़ लीटर दूध खराब हो गया", "Wasted Milk 1.5L"),
            ("साढ़े तीन किलो टमाटर सड़ गए", "Wasted Tomato 3.5kg"),
            ("पांच सौ ग्राम पनीर फेंक दिया", "Wasted Paneer 0.5kg"),
            ("आधा किलो मक्खन इस्तेमाल हुआ", "Used Butter 0.5kg"),
            ("पाव किलो चाय पत्ती आई", "Received Tea leaves 0.25kg"),
            ("सवा किलो चीनी आई", "Received Sugar 1.25kg"),
            ("प्याज दस किलो टमाटर पांच किलो आया", "Received Onion 10kg, Received Tomato 5kg"),
            ("दस किलो प्याज और पांच किलो आलू जोड़ दो", "Received Onion 10kg, Received Potato 5kg"),
            ("दो दर्जन समोसे आए", "Received Samosa 24pc"),
            ("चालीस ब्रेड आए", "Received Bread 40pc"),
            ("2.5 kg paneer wasted", "Wasted Paneer 2.5kg"),
            ("प्याज खत्म हो गया", "Counted Onion 0kg"),
            ("दो किलो चावल खत्म हुआ", "Used Rice 2kg"),
            ("तीन लीटर तेल बचा है", "Counted Oil 3L"),
            ("दस किलो प्याज तीन सौ रुपये का आया", "Received Onion 10kg for 300"),
            ("दस किलो प्याज तीस रुपये किलो आया", "Received Onion 10kg for 300"),
            ("दूध कितना है", "ask 1"),
            ("how much milk is left", "ask 1"),
            // Money and orders are for others.
            ("दूध के दो सौ रुपये दिए", "-"),
            ("एलपीजी सिलेंडर अठारह सौ पचास रुपए का आया", "-"),
            ("टेबल चार पर दो मसाला चाय", "-"),
            ("दो समोसे और एक चाय देना", "-"),
            ("एक कोल्ड ड्रिंक चाहिए", "-"),
            ("नमस्ते", "-"),
            ("", "-"),
        ] {
            assert_eq!(show(said), want, "{said}");
        }
        for unclear in ["पांच किलो भिंडी आई", "दो किलो प्याज और पांच किलो भिंडी आई", "दस किलो दूध आया", "प्याज आया", "दो पचास किलो प्याज आया", "दस किलो प्याज टमाटर आया"] {
            assert!(show(unclear).starts_with('?'), "{unclear}: {}", show(unclear));
        }
        // No order is ever taken for stock.
        for text in include_str!("heard.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').nth(2)) {
            assert_eq!(show(text), "-", "{text}");
        }
    }
}
