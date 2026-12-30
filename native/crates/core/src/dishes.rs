//! "मसाला चाय का दाम पच्चीस रुपये करो" and "मेन्यू में नया आइटम पनीर रोल एक सौ बीस रुपये".
use crate::{command::words, moved, spent, spoken};
use bolpos_types::Paise;

const PRICE: &str = "दाम रेट कीमत प्राइस प्राइज भाव price rate daam";
const NEW: &str = "नया नई न्यू जोड़ जोड़ो जोड़ना ऐड एड new add naya jodo";
const DISH: &str = "आइटम आयटम डिश मेन्यू मेनू item dish menu";
const FILLER: &str = "का की के को में से पर है हैं कर करो करना कर दो देना दे दीजिए बदल बदलो बदलकर चेंज सेट अब नाम एक ओ और रखो रख to the of a in is for at set change make ka ki ke ko mein kar karo do and named";

#[derive(Debug, PartialEq)]
pub(crate) enum Dish {
    Price(i64, Paise),
    New(String, Paise),
}

fn any(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| w == word || (word.chars().count() > 2 && spoken::far(w, word) <= 0.2))
}

/// None when it is not about the menu itself.
pub(crate) fn read_dish(text: &str, menu: &[(i64, Vec<String>)]) -> Result<Option<Dish>, String> {
    let words = words(text);
    let (price, dish) = (words.iter().any(|w| any(w, PRICE)), words.iter().any(|w| any(w, DISH)));
    let new = dish && words.iter().any(|w| any(w, NEW));
    if !price && !new {
        return Ok(None);
    }
    let (mut numbers, mut money) = (Vec::new(), Vec::new());
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        let after = i > 0 && any(&words[i - 1], "कर बदल जोड़ रख सेट ऐड kar");
        // "एक नया आइटम", "कर दो"
        let small = matches!(w, "दो" | "do") && after || matches!(w, "एक" | "ek") && words.get(i + 1).is_some_and(|n| any(n, NEW) || any(n, DISH));
        if small {
            i += 1;
        } else if let Some((n, used)) = spent::number_at(&words[i..]) {
            i += used;
            numbers.push(n);
            if words.get(i).is_some_and(|w| spent::rupees_word(w)) {
                money.push(n);
            }
        } else {
            if !(spent::rupees_word(w) || any(w, PRICE) || any(w, FILLER) || new && (any(w, NEW) || any(w, DISH))) {
                rest.push(words[i].clone());
            }
            i += 1;
        }
    }
    // "रुपये" says which number is the price.
    let paise = match (money.as_slice(), numbers.as_slice()) {
        ([Some(n)], _) | ([], [Some(n)]) => n / 10,
        _ => return Err("Say the new price once, such as: मसाला चाय का दाम पच्चीस रुपये".into()),
    };
    if !(100..=10_000_000).contains(&paise) {
        return Err("That price cannot be right. Please say it again".into());
    }
    if rest.is_empty() {
        return Err("Say the name of the dish too".into());
    }
    let found = moved::thing(&rest, menu, false).map_err(|_| format!("“{}” could be more than one dish. Please say the full name", rest.join(" ")))?.filter(|f| f.1 == rest.len());
    match (found, new) {
        (Some((id, _)), false) => Ok(Some(Dish::Price(id, paise))),
        (None, false) => Err(format!("“{}” is not on the menu", rest.join(" "))),
        // "वेज रोल" is not "वेज पुलाव", so only the same name counts as already there.
        (Some((id, _)), true) if moved::thing(&rest, menu, true).ok().flatten().is_some_and(|f| f.0 == id && f.1 == rest.len()) => Err(format!("“{}” is already on the menu", rest.join(" "))),
        (_, true) => Ok(Some(Dish::New(rest.join(" "), paise))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_in_words() {
        let shop = crate::Shop::in_memory().unwrap();
        let menu: Vec<_> = crate::menu_names(&shop.db).unwrap().into_iter().map(|m| (m.id, m.names)).collect();
        for (said, id, rupees) in [
            ("मसाला चाय का दाम पच्चीस रुपये करो", 1, 25),
            ("पनीर टिक्का का रेट दो सौ चालीस कर दो", 10, 240),
            ("समोसे का दाम बीस रुपये कर दो", 5, 20),
            ("masala chai price 35", 1, 35),
            ("change the price of brownie to 160", 12, 160),
        ] {
            assert_eq!(read_dish(said, &menu), Ok(Some(Dish::Price(id, rupees * 100))), "{said}");
        }
        for (said, name, rupees) in [
            ("मेन्यू में नया आइटम पनीर रोल एक सौ बीस रुपये", "पनीर रोल", 120),
            ("एक नई डिश जोड़ो आलू पराठा साठ रुपये", "आलू पराठा", 60),
            ("मेन्यू में लस्सी जोड़ दो पचास रुपये", "लस्सी", 50),
            ("new item paneer roll 120 rupees", "paneer roll", 120),
        ] {
            assert_eq!(read_dish(said, &menu), Ok(Some(Dish::New(name.into(), rupees * 100))), "{said}");
        }
        for unclear in ["भिंडी मसाला का दाम पचास रुपये करो", "मसाला चाय का दाम करो", "नया आइटम समोसा बीस रुपये", "नया आइटम बीस रुपये"] {
            assert!(read_dish(unclear, &menu).is_err(), "{unclear}: {:?}", read_dish(unclear, &menu));
        }
        for text in include_str!("heard.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').nth(2)).chain(["दस किलो प्याज तीन सौ रुपये का आया", "दूध के दो सौ रुपये दिए", "टेबल चार कैश"]) {
            assert_eq!(read_dish(text, &menu), Ok(None), "{text}");
        }
    }
}
