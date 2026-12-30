//! Turns "टेबल 4 पर दो मसाला चाय" or "table 4 two masala chai" into an order.
//! Typed today; a speech engine will feed the same function later.
//! It never guesses: one word it does not know and nothing is added.

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Table(i64),
    Takeaway,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    pub place: Option<Place>,
    /// (menu item id, quantity)
    pub items: Vec<(i64, i64)>,
    pub kot: bool,
}

/// A menu item with every name staff use for it.
pub struct Spoken {
    pub id: i64,
    pub names: Vec<String>,
}

const NUMBERS: &[(i64, &[&str])] = &[
    (1, &["one", "ek", "एक"]),
    (2, &["two", "do", "दो"]),
    (3, &["three", "teen", "tin", "तीन"]),
    (4, &["four", "char", "chaar", "चार"]),
    (5, &["five", "paanch", "panch", "पांच", "पाँच"]),
    (6, &["six", "chhe", "che", "cheh", "छह", "छे", "छः"]),
    (7, &["seven", "saat", "sat", "सात"]),
    (8, &["eight", "aath", "ath", "आठ"]),
    (9, &["nine", "nau", "नौ"]),
    (10, &["ten", "das", "दस"]),
    (11, &["eleven", "gyarah", "ग्यारह"]),
    (12, &["twelve", "barah", "बारह"]),
];
const TABLE: &[&str] = &["table", "tebal", "tabel", "टेबल", "टेबिल"];
const TAKEAWAY: &[&str] = &["parcel", "takeaway", "पार्सल", "पैक"];
const KOT: &[&str] = &["kot", "केओटी"];
const FILLER: &[&str] = &[
    "and", "add", "please", "on", "for", "the", "send", "number", "no", "plate", "aur", "par", "pe", "mein", "me",
    "ko", "ka", "ke", "bhejo", "bhej", "chahiye", "dena", "order", "new", "और", "पर", "पे", "में", "को", "का",
    "के", "भेजो", "भेज", "चाहिए", "देना", "नंबर", "प्लेट", "ऑर्डर", "नया", "नई",
];

pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            '०'..='९' => char::from_digit(c as u32 - '०' as u32, 10).unwrap(),
            // Keep letters, digits and every Devanagari sign (vowel marks are not "alphanumeric").
            c if c.is_alphanumeric() || ('\u{0900}'..='\u{0963}').contains(&c) => c,
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

pub(crate) fn number(w: &str) -> Option<i64> {
    w.parse().ok().or_else(|| NUMBERS.iter().find(|(_, names)| names.contains(&w)).map(|(n, _)| *n))
}

enum Token {
    Number(i64),
    Item(i64),
}

pub fn parse(text: &str, menu: &[Spoken]) -> Result<Command, String> {
    let mut names: Vec<(Vec<String>, i64)> =
        menu.iter().flat_map(|m| m.names.iter().map(|n| (words(n), m.id))).filter(|(n, _)| !n.is_empty()).collect();
    names.sort_by_key(|(n, _)| std::cmp::Reverse(n.len())); // "masala chai" before "chai"

    let all = words(text);
    let mut cmd = Command::default();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let w = all[i].as_str();
        if let Some((name, id)) = names.iter().find(|(n, _)| starts(&all[i..], n)) {
            tokens.push(Token::Item(*id));
            i += name.len();
            continue;
        }
        if TABLE.contains(&w) {
            let skip = matches!(all.get(i + 1).map(String::as_str), Some("number" | "no" | "नंबर")) as usize;
            let n = all.get(i + 1 + skip).and_then(|w| number(w)).ok_or("Which table number?")?;
            cmd.place = Some(Place::Table(n));
            i += 2 + skip;
            continue;
        }
        if let Some(n) = w.strip_prefix('t').and_then(|n| n.parse().ok()) {
            cmd.place = Some(Place::Table(n));
        } else if TAKEAWAY.contains(&w) {
            cmd.place = Some(Place::Takeaway);
        } else if KOT.contains(&w) {
            cmd.kot = true;
        } else if let Some(n) = number(w) {
            tokens.push(Token::Number(n));
        } else if !FILLER.contains(&w) {
            return Err(format!("Did not understand “{w}”, so nothing was added"));
        }
        i += 1;
    }
    // "chai do" is both "two chai" and "give chai".
    if matches!(tokens[..], [.., Token::Item(_), Token::Number(2)]) && matches!(all.last().map(String::as_str), Some("do" | "दो")) {
        return Err("“do” can mean two or give. Put the number first, such as: 2 chai".into());
    }
    cmd.items = quantities(tokens)?;
    if cmd == Command::default() {
        return Err("Type a table and what to add, such as: table 4 two masala chai".into());
    }
    Ok(cmd)
}

fn starts(text: &[String], name: &[String]) -> bool {
    text.len() >= name.len()
        && name.iter().zip(text).all(|(n, t)| n == t || t.strip_suffix('s').is_some_and(|t| t == n))
}

/// "two chai one samosa" and "chai two samosa one" both work. A number with no item is an error.
fn quantities(tokens: Vec<Token>) -> Result<Vec<(i64, i64)>, String> {
    let after = matches!(tokens.first(), Some(Token::Item(_))) && matches!(tokens.last(), Some(Token::Number(_)));
    let mut out: Vec<(i64, i64)> = Vec::new();
    let mut held: Option<i64> = None;
    let mut fresh = false; // the last item has no quantity yet
    for t in tokens {
        match t {
            Token::Number(n) if !(1..=99).contains(&n) => return Err(format!("{n} is not a quantity I can add")),
            Token::Number(n) if after && fresh => {
                out.last_mut().unwrap().1 = n;
                fresh = false;
            }
            Token::Number(n) if held.is_none() && !after => held = Some(n),
            Token::Number(n) => return Err(format!("{n} of what? Nothing was added")),
            Token::Item(id) => {
                out.push((id, held.take().unwrap_or(1)));
                fresh = true;
            }
        }
    }
    match held {
        Some(n) => Err(format!("{n} of what? Nothing was added")),
        None => Ok(out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Result<Command, String> {
        let m = |id, names: &[&str]| Spoken { id, names: names.iter().map(|s| s.to_string()).collect() };
        parse(
            text,
            &[
                m(1, &["Masala Chai", "chai", "tea", "मसाला चाय", "चाय"]),
                m(2, &["Samosa", "samose", "समोसा", "समोसे"]),
                m(3, &["Masala Maggi", "maggi", "मैगी"]),
                m(4, &["Paneer Tikka", "पनीर टिक्का"]),
            ],
        )
    }
    fn at(place: Option<Place>, items: &[(i64, i64)]) -> Result<Command, String> {
        Ok(Command { place, items: items.to_vec(), kot: false })
    }

    #[test]
    fn english_hindi_and_hinglish() {
        let t4 = || Some(Place::Table(4));
        assert_eq!(run("table 4 two masala chai and one paneer tikka"), at(t4(), &[(1, 2), (4, 1)]));
        assert_eq!(run("टेबल 4 पर दो मसाला चाय और एक पनीर टिक्का"), at(t4(), &[(1, 2), (4, 1)]));
        assert_eq!(run("Table chaar pe do chai, teen samose"), at(t4(), &[(1, 2), (2, 3)]));
        assert_eq!(run("टेबल नंबर ४ पर ३ समोसे"), at(t4(), &[(2, 3)]));
        assert_eq!(run("t4 maggi"), at(t4(), &[(3, 1)]));
        assert_eq!(run("parcel 2 samosas"), at(Some(Place::Takeaway), &[(2, 2)]));
        assert_eq!(run("chai 2 samosa 3"), at(None, &[(1, 2), (2, 3)]));
        assert_eq!(run("send kot"), Ok(Command { kot: true, ..Default::default() }));
    }

    #[test]
    fn refuses_instead_of_guessing() {
        for bad in ["", "hello", "table 4 two pizza", "cancel 2 chai", "table 4 two", "0 chai", "200 chai", "table chai", "2 3 chai", "table 4 ko chai do", "चाय दो"] {
            assert!(run(bad).is_err(), "{bad:?} should be refused");
        }
    }
}
