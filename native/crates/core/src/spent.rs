//! "दूध के दो सौ रुपये दिए": what the money was for, and how much.
use crate::{command::words, spoken};
use bolpos_types::{fixed, Paise};

const NUMBERS: &[(i64, &str)] = &[
    (1, "एक वन"), (2, "दो टू"), (3, "तीन थ्री"), (4, "चार फोर"), (5, "पांच फाइव"), (6, "छह छः छे सिक्स"), (7, "सात सेवन"), (8, "आठ एट"), (9, "नौ नाइन"), (10, "दस टेन"),
    (11, "ग्यारह इलेवन"), (12, "बारह ट्वेल्व"), (13, "तेरह थर्टीन"), (14, "चौदह फोर्टीन"), (15, "पंद्रह फिफ्टीन"), (16, "सोलह सिक्सटीन"), (17, "सत्रह सेवनटीन"), (18, "अठारह एटीन"), (19, "उन्नीस नाइनटीन"), (20, "बीस ट्वेंटी"),
    (21, "इक्कीस"), (22, "बाईस"), (23, "तेईस"), (24, "चौबीस"), (25, "पच्चीस"), (26, "छब्बीस"), (27, "सत्ताईस"), (28, "अट्ठाईस"), (29, "उनतीस"), (30, "तीस थर्टी"),
    (31, "इकतीस"), (32, "बत्तीस"), (33, "तैंतीस"), (34, "चौंतीस"), (35, "पैंतीस"), (36, "छत्तीस"), (37, "सैंतीस"), (38, "अड़तीस"), (39, "उनतालीस"), (40, "चालीस फोर्टी"),
    (41, "इकतालीस"), (42, "बयालीस"), (43, "तैंतालीस"), (44, "चवालीस चौवालीस"), (45, "पैंतालीस"), (46, "छियालीस"), (47, "सैंतालीस"), (48, "अड़तालीस"), (49, "उनचास"), (50, "पचास फिफ्टी"),
    (51, "इक्यावन"), (52, "बावन"), (53, "तिरपन तिरेपन"), (54, "चौवन"), (55, "पचपन"), (56, "छप्पन"), (57, "सत्तावन"), (58, "अट्ठावन"), (59, "उनसठ"), (60, "साठ सिक्सटी"),
    (61, "इकसठ"), (62, "बासठ"), (63, "तिरसठ"), (64, "चौंसठ"), (65, "पैंसठ"), (66, "छियासठ"), (67, "सड़सठ"), (68, "अड़सठ"), (69, "उनहत्तर"), (70, "सत्तर सेवंटी"),
    (71, "इकहत्तर"), (72, "बहत्तर"), (73, "तिहत्तर"), (74, "चौहत्तर"), (75, "पचहत्तर"), (76, "छिहत्तर"), (77, "सतहत्तर"), (78, "अठहत्तर"), (79, "उनासी"), (80, "अस्सी एटी"),
    (81, "इक्यासी"), (82, "बयासी"), (83, "तिरासी"), (84, "चौरासी"), (85, "पचासी"), (86, "छियासी"), (87, "सत्तासी"), (88, "अट्ठासी"), (89, "नवासी"), (90, "नब्बे नाइंटी"),
    (91, "इक्यानवे"), (92, "बानवे"), (93, "तिरानवे"), (94, "चौरानवे"), (95, "पचानवे"), (96, "छियानवे"), (97, "सत्तानवे"), (98, "अट्ठानवे"), (99, "निन्यानवे"),
];
const RUPEES: &str = "रुपये रुपए रुपया रुपीज रुपीस rupees rupaye rs रु";
/// Words that say money was spent.
const SPENT: &str = "खर्च खर्चा खरचा kharcha expense एक्सपेंस";
/// Words around the thing itself: "[दूध] के … दिए", "… की [बर्फ] मंगाई".
const AROUND: &str = "का के की को में मे से ने है हैं था थे हुआ हुए हुई हो गया गए गई दिए दिया दी दे देना लिए लिया ली आया आए आई मंगाया मंगाए मंगाई मंगवाया मंगवाई मगाई \
    लिख लिखो लिखना लिखदो कर करो करना ऐड नोट सेव और कैश नकद आज अभी for of the paid gave spent add note cash ka ke ki ko diye diya";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Word {
    /// In quarters, so that डेढ़ (one and a half) is a whole number.
    Number(i64),
    Hundred,
    Thousand,
    Lakh,
    /// साढ़े, सवा, पौने: so many quarters are added to the next number.
    Plus(i64),
    Rupees,
    Other,
}

fn any(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| w == word || spoken::far(w, word) <= 0.2)
}

/// One word that is a whole number.
pub(crate) fn number(word: &str) -> Option<i64> {
    match read(word) {
        Word::Number(n) if n % 4 == 0 => Some(n / 4),
        _ => None,
    }
}

fn read(word: &str) -> Word {
    if let Ok(n) = word.parse::<i64>() {
        return Word::Number(n.clamp(0, 10_000_000) * 4);
    }
    for (list, w) in [("सौ हंड्रेड ह्ड्रेड hundred sau", Word::Hundred), ("हजार हज़ार थाउजेंड thousand hazar", Word::Thousand), ("लाख lakh", Word::Lakh), ("डेढ़", Word::Number(6)), ("ढाई अढ़ाई", Word::Number(10)), ("साढ़े", Word::Plus(2)), ("सवा", Word::Plus(1)), ("पौने", Word::Plus(-1))] {
        if any(word, list) {
            return w;
        }
    }
    if any(word, RUPEES) || (word.starts_with("रुप") && spoken::far("रुपये", word) <= 0.9) {
        return Word::Rupees;
    }
    // As it is written first: सात and साठ sound the same here.
    let same = |w: &str| w.replace('़', "").replace('ँ', "ं");
    if let Some((n, _)) = NUMBERS.iter().find(|(_, names)| names.split_whitespace().any(|name| same(name) == same(word))) {
        return Word::Number(n * 4);
    }
    // Then the nearest sound, and only when no other number is as near.
    let mut near: Vec<(f32, i64)> = NUMBERS.iter().map(|(n, names)| (names.split_whitespace().map(|name| spoken::far(name, word)).fold(9.0, f32::min), *n)).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    if near[0].0 <= 0.45 && near[1].0 - near[0].0 >= 0.15 { Word::Number(near[0].1 * 4) } else { Word::Other }
}

/// "एक हज़ार दो सौ" in paise. None when the words are not one number.
fn amount(run: &[Word]) -> Option<Paise> {
    let (mut all, mut now, mut plus) = (0i64, 0i64, None);
    for w in run {
        match *w {
            Word::Number(n) => {
                // "दो पचास" could be 52 or 250.
                if now % 400 != 0 || (now > 0 && n >= 400) {
                    return None;
                }
                now += n + plus.take().unwrap_or(0);
            }
            Word::Plus(q) => plus = Some(q),
            Word::Hundred | Word::Thousand | Word::Lakh => {
                let one = 4 + plus.take().unwrap_or(0); // सौ, सवा सौ
                let n = if now == 0 { one } else { now };
                match w {
                    Word::Hundred if n < 400 => now = n * 100,
                    Word::Thousand if n < 400_000 => (all, now) = (all + n * 1000, 0),
                    Word::Lakh if n < 400 => (all, now) = (all + n * 100_000, 0),
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    (plus.is_none() && all + now > 0).then_some((all + now) * 25)
}

/// What for, and how much. None when it is not about money spent, or not clear enough to write down.
pub(crate) fn read_expense(text: &str) -> Option<(String, Paise)> {
    let words = words(&text.replace(',', ""));
    let read: Vec<Word> = words.iter().map(|w| read(w)).collect();
    let number = |w: &Word| !matches!(w, Word::Rupees | Word::Other);
    // Runs of number words: (from, to, whether "rupees" stands beside it)
    let mut runs = Vec::new();
    let mut i = 0;
    while i < read.len() {
        if number(&read[i]) {
            let to = read[i..].iter().position(|w| !number(w)).map_or(read.len(), |n| i + n);
            runs.push((i, to, read.get(to) == Some(&Word::Rupees) || (i > 0 && read[i - 1] == Word::Rupees && !runs.last().is_some_and(|r: &(usize, usize, bool)| r.1 + 1 == i))));
            i = to;
        }
        i += 1;
    }
    let spent = words.iter().any(|w| any(w, SPENT));
    let sure: Vec<_> = runs.iter().filter(|r| r.2).collect();
    let (from, to) = match (sure.as_slice(), spent) {
        ([one], _) => (one.0, one.1),
        // Without "rupees" it takes "खर्चा" and a number that can only be money.
        ([], true) => {
            let big: Vec<_> = runs.iter().filter(|r| amount(&read[r.0..r.1]).is_some_and(|a| a >= 1000)).collect();
            let [one] = big.as_slice() else { return None };
            (one.0, one.1)
        }
        _ => return None,
    };
    let paise = amount(&read[from..to])?;
    let edge = |i: &usize| read[*i] == Word::Rupees || any(&words[*i], AROUND) || any(&words[*i], SPENT);
    let trim = |mut part: Vec<usize>| {
        while part.last().is_some_and(|i| edge(i) || words[*i] == "दो") { // "लिख दो"
            part.pop();
        }
        part.into_iter().skip_while(edge).map(|i| words[i].as_str()).collect::<Vec<_>>().join(" ")
    };
    let what = [trim((0..from).collect()), trim((to..words.len()).collect())].join(" ").trim().to_owned();
    (!what.is_empty() && what.chars().count() <= 60).then_some((what, paise))
}

pub(crate) fn rupees_word(word: &str) -> bool {
    word == "₹" || (word.parse::<i64>().is_err() && read(word) == Word::Rupees)
}

/// Typed in Latin letters. By sound too much would be a number: "the" is close to three.
fn latin(word: &str) -> Word {
    match word {
        "hundred" | "sau" => Word::Hundred,
        "thousand" | "hazar" | "hazaar" => Word::Thousand,
        _ => crate::command::number(word).map_or(Word::Other, |n| Word::Number(n * 4)),
    }
}

/// The number these words start with, in thousandths, and how many words it takes. The number is None when it is not clear.
pub(crate) fn number_at(words: &[String]) -> Option<(Option<i64>, usize)> {
    let first = words.first()?;
    let next = words.get(1).map(String::as_str).unwrap_or_default();
    if first.contains('.') {
        return Some((fixed(first, 3), 1));
    }
    match first.as_str() {
        "पर" | "पे" => return None, // sounds like "four"
        "आधा" | "आधी" | "आधे" | "half" | "aadha" | "adha" => return Some((Some(500), 1)),
        "पौन" | "पौना" => return Some((Some(750), 1)),
        // Without a unit it is bread.
        "पाव" | "पाँव" | "paav" | "pav" if any(next, "किलो लीटर kilo kg") => return Some((Some(250), 1)),
        "एक" if next == "पाव" => return Some((Some(250), 2)),
        _ => {}
    }
    let run: Vec<Word> = words.iter().map(|w| if w.starts_with(|c: char| c.is_ascii_alphabetic()) { latin(w) } else { read(w) }).take_while(|w| !matches!(w, Word::Rupees | Word::Other)).collect();
    match run.as_slice() {
        [] => None,
        // "सवा किलो"
        [Word::Plus(q)] => Some((Some((4 + q) * 250), 1)),
        _ => Some((amount(&run).map(|paise| paise * 10), run.len())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoken_expenses() {
        for (heard, what, rupees) in [
            // What the engine wrote for four computer voices.
            ("दूध के दो सौ रुपएे दिए", "दूध", 200),
            ("एलपीजी सिलेंडर अठारह सौ पचास रुपएे का आया", "एलपीजी सिलेंडर", 1850),
            ("सब्ज़ी में तीन सौ पचास रुपए ख़र्च हुए", "सब्ज़ी", 350),
            ("डेढ़ सौ रुपये की बर्फ़ मगाई", "बर्फ़", 150),
            ("डेढ़ सौ रुपए की बर्फ़ मंगाई", "बर्फ़", 150),
            ("गैस का खर्चा एक हज़ार दो सौ रुपएे", "गैस", 1200),
            ("ढाई सौ का दूध आया खर्चा लिख दो", "दूध", 250),
            ("ऑटो वाले को अस्सी रुपये दिए", "ऑटो वाले", 80),
            ("पनीर पांँच सौ पच्चीस रुपये", "पनीर", 525),
            ("पनिए पांच सौ पच्चीस रुपए", "पनिए", 525),
            ("सफ़ाई वाले को साढ़े तीन सौ रुपय दिए", "सफ़ाई वाले", 350),
            ("मिल्क के टू ह्ड्रेड रुपीज़ दिए", "मिल्क", 200),
            ("मिल्क के टू हंड्रेड रुपीस़ दिए", "मिल्क", 200),
            ("चाय पत्ती के लिए नौ सौ निन्यानवे रुपय", "चाय पत्ती", 999),
            ("नमक का पैंतीस रुपये खर्चा", "नमक", 35),
            // Typed the way people say them.
            ("milk 200 rupees", "milk", 200),
            ("दूध 1,850 रुपये", "दूध", 1850),
            ("दो किलो टमाटर अस्सी रुपये", "दो किलो टमाटर", 80),
            ("सवा सौ रुपये का दही", "दही", 125),
            ("पौने दो सौ रुपये का दही", "दही", 175),
            ("डेढ़ हज़ार रुपये बिजली", "बिजली", 1500),
        ] {
            assert_eq!(read_expense(heard), Some((what.into(), rupees * 100)), "{heard}");
        }
        for no in ["दो समोसे और एक चाय देना", "दो सौ रुपये", "दूध का खर्चा", "दूध के दो पचास रुपये", "दूध सौ रुपये और दही पचास रुपये", "एक कोल्ड ड्रिंक चाहिए", "नमस्ते", ""] {
            assert_eq!(read_expense(no), None, "{no}");
        }
        for text in include_str!("heard.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').nth(2)) {
            assert_eq!(read_expense(text), None, "{text}");
        }
        // Every number is heard as itself.
        for (n, names) in NUMBERS {
            for name in names.split_whitespace() {
                assert_eq!(read(name), Word::Number(n * 4), "{name}");
            }
        }
    }
}
