//! Turns what the speech engine heard into an order.
//!
//! Spoken text is messier than typed text: Hindi, English and dialect words come mixed, words run
//! together ("टेबलचार") and sounds are misheard ("केबल" for "टेबल"). So everything is compared by
//! sound, over the whole sentence at once. What stays strict: a number must belong to something we
//! know, two dishes that sound equally close are refused, and extra words are reported, not hidden.
use crate::command::{Command, Place, Spoken};
use bolpos_types::Heard as Answer;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Word {
    Number(i64),
    /// "दो" on its own: two, or "give".
    Do,
    Item(i64),
    Table,
    No,
    /// "पर": after a number it means a table, even when the word "table" itself was misheard.
    On,
    Takeaway,
    Kot,
    Filler,
    /// Cancel, less, don't: voice only adds for now.
    Refuse,
    Unknown,
}

const VOCABULARY: &[(Word, &str)] = &[
    (Word::Number(1), "एक वन ओन ऑन ऑने एगो एको एकठो येक इक"),
    (Word::Do, "दो"),
    (Word::Number(2), "टू दू दोय दोई दुई दोन दोगो दूगो दोठो"),
    (Word::Number(3), "तीन थ्री तीनगो"),
    (Word::Number(4), "चार फोर चारगो"),
    (Word::Number(5), "पांच फाइव पाच पंज"),
    (Word::Number(6), "छह छः छे छय सिक्स छै"),
    (Word::Number(7), "सात सेवन"),
    (Word::Number(8), "आठ एट"),
    (Word::Number(9), "नौ नाइन"),
    (Word::Number(10), "दस टेन"),
    (Word::Number(11), "ग्यारह इलेवन"),
    (Word::Number(12), "बारह ट्वेल्व"),
    (Word::Number(13), "तेरह"),
    (Word::Number(14), "चौदह"),
    (Word::Number(15), "पंद्रह"),
    (Word::Number(16), "सोलह"),
    (Word::Number(17), "सत्रह"),
    (Word::Number(18), "अठारह"),
    (Word::Number(19), "उन्नीस"),
    (Word::Number(20), "बीस ट्वेंटी"),
    (Word::Table, "टेबल टेबिल मेज"),
    (Word::No, "नंबर नम्बर लंबर"),
    (Word::On, "पर पे प पररो आरो आरोप"),
    (Word::Takeaway, "पार्सल पैक टेकअवे"),
    (Word::Kot, "केओटी केउल्टी"),
    (Word::Refuse, "कैंसल कैंसिल हटा हटाओ हटादो निकाल कम मत नहीं नही रिमूव डिलीट"),
    (
        Word::Filler,
        "और अर अउर एंड प्लस में को के का की ने से लिए लगा लगाओ लगाना लगादो भेज भेजो भेजना भेजदो भिजवादो दे देना देदो दीजिए दी दिया \
         चाहिए चाही कर करो करदो बना बनाओ बनाना बनादो ला लाओ लाना लादो ले लेना ऑर्डर प्लेट कप गिलास पीस भाई भैया अरे सुनो जरा जल्दी \
         प्लीज है हैं हो जी सर मैडम साहब सा तो वाला वाली वाले नया नई गो ठो ठोस भी ऐड द फॉर",
    ),
];

/// Letters that mean the same sound for us. `.` is the short "a" that Hindi often leaves unwritten.
fn sounds(word: &str) -> Vec<char> {
    let c: Vec<char> = word.to_lowercase().chars().filter(|c| *c != '\u{200d}' && *c != '\u{200c}').collect();
    let mut out: Vec<char> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let next = c.get(i + 1).copied().unwrap_or(' ');
        let hindi = match c[i] {
            'क' | 'ख' => "k",
            'ग' | 'घ' => "g",
            'ड' | 'ढ' if next == '़' => "r",
            '\u{95c}' | '\u{95d}' | 'र' => "r",
            'च' => "c",
            'छ' => "C",
            'ज' | 'झ' | '\u{95b}' => "j",
            'ट' | 'ठ' | 'त' | 'थ' => "t",
            'ड' | 'ढ' | 'द' | 'ध' => "d",
            'ण' | 'न' | 'ङ' | 'ञ' => "n",
            'प' | 'फ' | '\u{95e}' => "p",
            'ब' | 'भ' => "b",
            'म' => "m",
            'य' => "y",
            'ल' | 'ळ' => "l",
            'व' => "w",
            'श' | 'ष' | 'स' => "s",
            'ह' => "h",
            _ => "",
        };
        if !hindi.is_empty() {
            out.extend(hindi.chars());
            if next == '़' {
                i += 1;
            }
            // A consonant carries a short "a" unless a vowel sign or a joiner follows, or the word ends.
            if c.get(i + 1).is_some_and(|n| !matches!(n, 'ा'..='ौ' | '्')) {
                out.push('.');
            }
            i += 1;
            continue;
        }
        let pair: String = [c[i], next].iter().collect();
        let (s, used) = match pair.as_str() {
            "sh" => ("s", 2),
            "ch" => ("c", 2),
            "ph" => ("p", 2),
            "th" => ("t", 2),
            "kh" | "ck" => ("k", 2),
            "gh" => ("g", 2),
            "bh" => ("b", 2),
            "dh" => ("d", 2),
            "jh" => ("j", 2),
            "ee" | "ea" => ("i", 2),
            "oo" => ("u", 2),
            "au" | "ou" => ("o", 2),
            "aa" => ("a", 2),
            "ce" | "ci" | "cy" => ("s", 1),
            _ => (
                match c[i] {
                    'आ' | 'ा' | 'a' => "a",
                    'अ' => ".",
                    'इ' | 'ई' | 'ि' | 'ी' | 'i' => "i",
                    'उ' | 'ऊ' | 'ु' | 'ू' | 'u' => "u",
                    'ए' | 'ऐ' | 'े' | 'ै' | 'ऍ' | 'ॅ' | 'e' => "e",
                    'ओ' | 'औ' | 'ऑ' | 'ो' | 'ौ' | 'ॉ' | 'o' => "o",
                    'ऋ' | 'ृ' => "ri",
                    'ं' | 'ँ' | 'n' => "n",
                    'c' | 'k' | 'q' => "k",
                    'v' | 'w' => "w",
                    'f' | 'p' => "p",
                    'z' | 'j' => "j",
                    'x' => "ks",
                    'b' => "b",
                    'd' => "d",
                    'g' => "g",
                    'h' => "h",
                    'l' => "l",
                    'm' => "m",
                    'r' => "r",
                    's' => "s",
                    't' => "t",
                    'y' => "y",
                    _ => "",
                },
                1,
            ),
        };
        out.extend(s.chars());
        i += used;
    }
    // English writes an "e" at the end that nobody says: coke, cheese.
    if out.len() > 3 && c.last() == Some(&'e') && !c.ends_with(&['e', 'e']) {
        out.pop();
    }
    out.dedup(); // पनीर टिक्का, coffee
    out
}

fn swap(a: char, b: char) -> f32 {
    if a == b {
        return 0.0;
    }
    match if a < b { (a, b) } else { (b, a) } {
        ('.', 'a') => 0.2,
        ('C', 'c') | ('i', 'y') => 0.3,
        ('.', 'e' | 'i' | 'o' | 'u') | ('e', 'i') | ('o', 'u') => 0.4,
        ('g', 'k') | ('d', 't') | ('b', 'p') | ('b', 'w') | ('c', 'j') | ('m', 'n') | ('p', 'w') | ('j', 's') => 0.5,
        ('a', 'e' | 'o') => 0.6,
        _ => 1.0,
    }
}

fn miss(c: char) -> f32 {
    match c {
        '.' => 0.2,
        'n' | 'h' => 0.5,
        'a' | 'e' | 'i' | 'o' | 'u' | 'y' => 0.7,
        _ => 1.0,
    }
}

/// How far `name` is from each beginning of `heard`: result[n] is the distance to its first n sounds.
fn distances(name: &[char], heard: &[char]) -> Vec<f32> {
    let mut row = vec![0.0; heard.len() + 1];
    for (j, h) in heard.iter().enumerate() {
        row[j + 1] = row[j] + miss(*h);
    }
    for n in name {
        let mut before = row[0];
        row[0] += miss(*n);
        for (j, h) in heard.iter().enumerate() {
            let best = (before + swap(*n, *h)).min(row[j + 1] + miss(*n)).min(row[j] + miss(*h));
            before = std::mem::replace(&mut row[j + 1], best);
        }
    }
    row
}

/// Short words must match almost exactly, long ones may lose a few sounds.
fn allowed(len: usize) -> f32 {
    match len {
        0..=3 => 0.3,
        4 => 0.6,
        5 => 1.1,
        n => (n as f32 * 0.27).min(3.0),
    }
}

pub struct Heard {
    pub command: Command,
    /// Words that were heard but not used, to show the person.
    pub skipped: Vec<String>,
}

struct Piece {
    word: Word,
    text: String,
    sounds: usize,
}

pub fn understand(text: &str, menu: &[Spoken]) -> Result<Heard, String> {
    let words: Vec<String> = crate::command::words(text);
    let mut known: Vec<(Word, Vec<char>)> = VOCABULARY.iter().flat_map(|(w, names)| names.split_whitespace().map(|n| (*w, sounds(n)))).collect();
    known.extend(menu.iter().flat_map(|m| m.names.iter().map(|n| (Word::Item(m.id), join(&crate::command::words(n)).0))).filter(|(_, s)| s.len() > 1));

    let pieces = split(&words, &known, menu)?;
    let mut skipped = Vec::new();
    let command = order(&pieces, &mut skipped)?;
    Ok(Heard { command, skipped })
}

/// The words after "Hey Partner", or None when nobody called. The engine writes the English word in many ways.
pub fn after_partner(text: &str) -> Option<String> {
    let words = crate::command::words(text);
    let (heard, starts) = join(&words);
    let names: Vec<Vec<char>> = ["पार्टनर", "पाटनर", "पात्न", "पाठवर"].iter().map(|n| sounds(n)).collect();
    let first = heard.len().min(12); // it comes at the start, after "hey" and a word or two at most
    let mut best: Option<(f32, usize)> = None;
    for from in 0..first {
        for name in &names {
            for (n, d) in distances(name, &heard[from..(from + name.len() + 3).min(heard.len())]).into_iter().enumerate().skip(4) {
                let end = from + n;
                if d <= 0.7 && starts.contains(&end) && best.is_none_or(|b| d < b.0) {
                    best = Some((d, end));
                }
            }
        }
    }
    let end = best?.1;
    Some(words[starts.iter().position(|s| *s == end)?..].join(" "))
}

/// Looks for any of the names in a short answer.
fn short(text: &str) -> Option<impl Fn(&str) -> bool> {
    let words = crate::command::words(text);
    if words.is_empty() || words.len() > 6 {
        return None;
    }
    let (heard, starts) = join(&words);
    Some(move |names: &str| {
        names.split(',').any(|name| {
            let name = join(&crate::command::words(name)).0;
            starts.iter().any(|&from| distances(&name, &heard[from..]).into_iter().enumerate().skip(1).any(|(n, d)| starts.contains(&(from + n)) && d <= if name.len() <= 2 { 0.0 } else if name.len() <= 4 { 0.5 } else { 0.9 }))
        })
    })
}

/// "Is this right?" while an expense is on the screen.
pub(crate) fn yes_or_no(text: &str) -> Option<Answer> {
    let has = short(text)?;
    if has("नहीं,नही,नो,no,गलत,कैंसल,कैंसिल,रद्द,मत") {
        Some(Answer::No)
    } else if has("हाँ,हां,सही,येस,यस,yes,ठीक,ओके,ok,सेव,करेक्ट") {
        Some(Answer::Yes)
    } else {
        None
    }
}

/// How far apart two words sound.
pub(crate) fn far(a: &str, b: &str) -> f32 {
    let (a, b) = (sounds(a), sounds(b));
    if a.is_empty() || b.is_empty() { 9.0 } else { distances(&a, &b)[b.len()] }
}

/// A short answer while an order is on the screen.
pub(crate) fn answer(text: &str) -> Option<Answer> {
    let has = short(text)?;
    if has("कैंसल,कैंसिल,रद्द,नहीं चाहिए") {
        Some(Answer::Cancel)
    } else if has("यू पी आई,upi,ऑनलाइन,फोन पे,गूगल पे,पेटीएम,क्यूआर") {
        Some(Answer::Upi)
    } else if has("कैश,नकद,cash,ऐश,ैश") {
        Some(Answer::Cash)
    } else {
        None
    }
}

/// "चाय" and "chai" are the same name.
pub(crate) fn same_sound(a: &str, b: &str) -> bool {
    let run = |s: &str| {
        let w = crate::command::words(s);
        // Figures carry no sound, so they are compared as they are.
        (join(&w).0.into_iter().filter(|c| *c != '.').collect::<Vec<_>>(), w.into_iter().filter(|w| w.parse::<i64>().is_ok()).collect::<Vec<_>>())
    };
    let (a, b) = (run(a), run(b));
    a.1 == b.1 && !a.0.is_empty() && !b.0.is_empty() && distances(&a.0, &b.0)[b.0.len()] <= 0.3
}

/// All words as one run of sounds, and where each word starts.
fn join(words: &[String]) -> (Vec<char>, Vec<usize>) {
    let (mut all, mut starts) = (Vec::new(), Vec::new());
    for w in words {
        starts.push(all.len());
        match w.parse::<i64>() {
            Ok(_) => all.push('#'), // a figure; read back from the word itself
            Err(_) => all.extend(sounds(w)),
        }
    }
    starts.push(all.len());
    (all, starts)
}

/// Finds the cheapest way to read the whole sentence as known words.
fn split(words: &[String], known: &[(Word, Vec<char>)], menu: &[Spoken]) -> Result<Vec<Piece>, String> {
    let (heard, starts) = join(words);
    let end = heard.len();
    let word_at = |p: usize| starts.iter().rposition(|s| *s <= p).unwrap_or(0).min(words.len().saturating_sub(1));
    let inside = |p: usize| if starts.contains(&p) { 0.0 } else { 0.6 };
    // Words do run together, but a match that cuts through a word needs to be nearly perfect.
    let fits = |w: Word, len: usize, d: f32, from: usize, to: usize| match (w, inside(from) + inside(to) == 0.0) {
        (Word::Refuse, whole) => whole && d <= 0.2,
        (_, true) => d <= allowed(len),
        (_, false) => d <= allowed(len) * 0.4,
    };
    let breaks = |w: Word, from: usize, to: usize| if matches!(w, Word::Item(_)) { 0.0 } else { 0.15 * starts.iter().filter(|s| from < **s && **s < to).count() as f32 };
    // best[p] = (cost of reading the first p sounds, where the last piece starts, that piece)
    let mut best: Vec<Option<(f32, usize, Word)>> = vec![None; end + 1];
    best[0] = Some((0.0, 0, Word::Unknown));
    let offer = |best: &mut Vec<Option<(f32, usize, Word)>>, to: usize, cost: f32, from: usize, w: Word| {
        if best[to].is_none_or(|b| cost < b.0) {
            best[to] = Some((cost, from, w));
        }
    };
    for p in 0..end {
        let Some((so_far, _, _)) = best[p] else { continue };
        if heard[p] == '#' {
            let n = words[word_at(p)].parse().unwrap_or(0);
            offer(&mut best, p + 1, so_far, p, Word::Number(n));
            continue;
        }
        let stop = heard[p..].iter().position(|c| *c == '#').map_or(end, |n| p + n);
        for (w, name) in known {
            let far = (p + name.len() + 4).min(stop);
            for (n, d) in distances(name, &heard[p..far]).into_iter().enumerate().skip(1) {
                if fits(*w, name.len(), d, p, p + n) {
                    offer(&mut best, p + n, so_far + d + 0.05 + inside(p) + inside(p + n) + breaks(*w, p, p + n), p, *w);
                }
            }
        }
        let next = starts.iter().copied().find(|s| *s > p).unwrap_or(end);
        offer(&mut best, next, so_far + 0.4 + 0.55 * (next - p) as f32, p, Word::Unknown);
    }

    let mut pieces = Vec::new();
    let mut p = end;
    while p > 0 {
        let (_, from, word) = best[p].ok_or("Did not catch that. Please say it again")?;
        let text = words[word_at(from)..=word_at(p - 1)].join(" ");
        if let Word::Item(id) = word {
            clear_winner(id, &heard[from..p], &text, known, menu)?;
        }
        pieces.push(Piece { word, text, sounds: p - from });
        p = from;
    }
    pieces.reverse();
    Ok(pieces)
}

/// "biryani" must not quietly become veg biryani when the menu also has chicken biryani.
fn clear_winner(id: i64, heard: &[char], text: &str, known: &[(Word, Vec<char>)], menu: &[Spoken]) -> Result<(), String> {
    let near = |only: &dyn Fn(i64) -> bool| {
        known
            .iter()
            .filter_map(|(w, name)| match w {
                Word::Item(i) if only(*i) => Some((distances(name, heard)[heard.len()], *i)),
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mine = near(&|i| i == id).map_or(0.0, |n| n.0);
    match near(&|i| i != id) {
        Some((d, other)) if mine > 0.3 && d - mine < 1.2 => {
            let name = |id| menu.iter().find(|m| m.id == id).map_or("", |m| m.names[0].as_str());
            Err(format!("“{text}” could be {} or {}. Please say the full name", name(id), name(other)))
        }
        _ => Ok(()),
    }
}

fn order(pieces: &[Piece], skipped: &mut Vec<String>) -> Result<Command, String> {
    let mut cmd = Command::default();
    let p: Vec<&Piece> = pieces.iter().filter(|p| p.word != Word::Filler).collect();
    if let Some(no) = p.iter().find(|p| p.word == Word::Refuse) {
        return Err(format!("Heard “{}”. Voice can only add for now, so use − on the bill", no.text));
    }
    let number = |i: usize| match p.get(i).map(|p| p.word) {
        Some(Word::Number(n)) => Some(n),
        Some(Word::Do) => Some(2),
        _ => None,
    };
    let is = |i: usize, w: Word| p.get(i).is_some_and(|p| p.word == w);

    let mut held: Option<i64> = None; // a number waiting for its dish
    let mut counted = true; // the last dish already has its number
    let mut unclear = false; // something before this dish was not understood
    let place = |cmd: &mut Command, to: Place| match &cmd.place {
        Some(was) if *was != to => Err("Heard two different tables. Please say one table at a time".to_owned()),
        _ => {
            cmd.place = Some(to);
            Ok(())
        }
    };
    let mut i = 0;
    while i < p.len() {
        match p[i].word {
            // "टेबल [नंबर] चार"
            Word::Table | Word::No if number(i + 1 + is(i + 1, Word::No) as usize).is_some() => {
                i += 1 + is(i + 1, Word::No) as usize;
                place(&mut cmd, Place::Table(number(i).unwrap()))?;
            }
            Word::Table | Word::No => return Err("Which table number? Please say it again".into()),
            // "चार पर दो चाय"
            Word::Number(_) | Word::Do if held.is_none() && cmd.place.is_none() && cmd.items.is_empty() && is(i + 1, Word::On) => {
                place(&mut cmd, Place::Table(number(i).unwrap()))?;
                skipped.clear();
                unclear = false;
            }
            // "चार नंबर [टेबल]", "चार टेबल"
            Word::Number(_) | Word::Do if held.is_none() && (is(i + 1, Word::No) || is(i + 1, Word::Table)) => {
                place(&mut cmd, Place::Table(number(i).unwrap()))?;
                i += 1 + (is(i + 1, Word::No) && is(i + 2, Word::Table)) as usize;
            }
            Word::Number(_) | Word::Do => {
                let n = number(i).unwrap();
                let last = i + 1 == p.len();
                // "दे दो", also when the end of "दो" was heard with some noise stuck to it ("दे दोसा").
                let tail = p.last().is_some_and(|l| l.word == Word::Unknown && i + 2 == p.len() && l.text == p[i].text) as usize;
                let give = p[i..p.len() - tail].iter().all(|p| p.word == Word::Do);
                if give && held.is_none() && (cmd.kot || !cmd.items.is_empty()) {
                    if !counted {
                        return Err("“दो” can mean two or give. Say the number first, such as: दो चाय".into());
                    }
                    break; // "चार चाय दो": give four chai.
                } else if let Some(h) = held {
                    return Err(format!("{h} of what? Please say it again"));
                } else if last && !counted && cmd.items.len() == 1 {
                    cmd.items[0].1 = n; // "चाय तीन"
                } else {
                    held = Some(n);
                }
            }
            Word::Item(id) => {
                let n = held.take();
                counted = n.is_some();
                // A two-sound name such as "tea" is too easy to hear by mistake.
                if !counted && (unclear || p[i].sounds < 3) {
                    return Err(format!("How many “{}”? Please say the number first", p[i].text));
                }
                unclear = false;
                cmd.items.push((id, n.unwrap_or(1)));
            }
            // "एक पार्सल": the one is the parcel, not a dish.
            Word::Takeaway if held.is_none_or(|n| n == 1) => {
                held = None;
                place(&mut cmd, Place::Takeaway)?;
            }
            Word::Takeaway => return Err("How many of what? Please say the dish after the number".into()),
            Word::Kot => cmd.kot = true,
            Word::Unknown => {
                if let Some(n) = held {
                    return Err(format!("Heard “{n} {}”, which is not on the menu. Nothing was added", p[i].text));
                }
                unclear = true;
                skipped.push(p[i].text.clone());
            }
            Word::On | Word::Filler | Word::Refuse => {}
        }
        i += 1;
    }
    if let Some(n) = held {
        return Err(format!("{n} of what? Please say it again"));
    }
    if let Some((_, n)) = cmd.items.iter().find(|(_, n)| !(1..=99).contains(n)) {
        return Err(format!("{n} is not a quantity I can add"));
    }
    if cmd.items.is_empty() && !cmd.kot && (cmd.place.is_none() || !skipped.is_empty()) {
        return Err("Did not hear a dish from the menu".into());
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> Vec<Spoken> {
        let shop = crate::Shop::in_memory().unwrap();
        crate::menu_names(&shop.db).unwrap()
    }

    fn show(r: Result<Heard, String>) -> String {
        let Ok(Heard { command: c, .. }) = r else { return "X".into() };
        let place = match c.place {
            Some(Place::Table(n)) => format!("T{n}"),
            Some(Place::Takeaway) => "P".into(),
            None => "-".into(),
        };
        let mut items = c.items;
        items.sort();
        format!("{place} {}{}", if c.kot { "KOT " } else { "" }, items.iter().map(|(i, n)| format!("{i}x{n}")).collect::<Vec<_>>().join(","))
    }

    /// What the engine really wrote for 55 orders read by 6 computer voices. Half have loud talk behind them.
    #[test]
    fn real_engine_output() {
        let menu = menu();
        let sorted = |s: &str| {
            let (place, items) = s.rsplit_once(' ').unwrap_or(("", s));
            let mut items: Vec<&str> = items.split(',').collect();
            items.sort();
            format!("{place} {items:?}")
        };
        for (kind, least_right, most_wrong) in [("clean", 0.90, 0.01), ("noisy", 0.50, 0.05)] {
            let (mut right, mut wrong, mut all) = (0, Vec::new(), 0);
            for line in include_str!("heard.tsv").lines().filter(|l| l.starts_with(kind)) {
                let mut f = line.split('\t').skip(1);
                let (want, text) = (f.next().unwrap(), f.next().unwrap());
                let got = show(understand(text, &menu));
                all += 1;
                if sorted(&got) == sorted(want) {
                    right += 1;
                } else if got != "X" {
                    wrong.push(format!("wanted {want}, got {got}: {text}"));
                }
            }
            println!("{kind}: {right} of {all} right, {} wrong, the rest refused\n{}", wrong.len(), wrong.join("\n"));
            assert!(right as f32 >= least_right * all as f32);
            assert!(wrong.len() as f32 <= most_wrong * all as f32);
        }
    }

    #[test]
    fn hey_partner() {
        // What the engine wrote for five computer voices.
        for (heard, rest) in [
            ("ए पार्टनर एक कोल्ड्रिंक चाहिए", "एक कोल्ड्रिंक चाहिए"),
            ("ए पॉर््टनर ए कोल्ड ब्रिंक चाहिए", "ए कोल्ड ब्रिंक चाहिए"),
            ("हिपार्टनर एक कोल्ड ड्रिंक चाहिए", "एक कोल्ड ड्रिंक चाहिए"),
            ("के पाठवर", ""),
            ("एे पार्टनर एक कोल ड्रिंक चाहिए", "एक कोल ड्रिंक चाहिए"),
            ("हे पार्टनर", ""),
            ("एपात्न दो समोसे और एक चाय देना", "दो समोसे और एक चाय देना"),
            ("हेई पात् न दो समोसे", "दो समोसे"),
            ("hey partner 2 samose", "2 samose"),
        ] {
            assert_eq!(after_partner(heard).as_deref(), Some(rest), "{heard}");
        }
        for text in include_str!("heard.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').nth(2)) {
            assert_eq!(after_partner(text), None, "{text}");
            assert_eq!(answer(text).filter(|a| *a != Answer::Cancel), None, "{text}");
        }
        for (heard, want) in [
            ("कैश दूँगा", Some(Answer::Cash)),
            ("कैज", Some(Answer::Cash)),
            ("कऐश दूँगा", Some(Answer::Cash)),
            ("ऐश दूँगा", Some(Answer::Cash)),
            ("कैश से दूंगा", Some(Answer::Cash)),
            ("न कद दूँगा", Some(Answer::Cash)),
            ("cash", Some(Answer::Cash)),
            ("यू पीआई से करूँगा", Some(Answer::Upi)),
            ("भौन पे से", Some(Answer::Upi)),
            ("ऑनलाइन पेमेड", Some(Answer::Upi)),
            ("गूगल पे", Some(Answer::Upi)),
            ("नहीं कैंसल कर दो", Some(Answer::Cancel)),
            ("एक चाय और", None),
            ("हाँ सही है", None),
        ] {
            assert_eq!(answer(heard), want, "{heard}");
        }
        for (heard, want) in [("हाँ सही है", Some(Answer::Yes)), ("येस", Some(Answer::Yes)), ("यस", Some(Answer::Yes)), ("हाँ", Some(Answer::Yes)), ("ढीक है सेव कर दो", Some(Answer::Yes)), ("ठीक है सिव कर दो", Some(Answer::Yes)), ("नहीं ग़लत है", Some(Answer::No)), ("ये सही नहीं है", Some(Answer::No)), ("दो चाय देना", None)] {
            assert_eq!(yes_or_no(heard), want, "{heard}");
        }
    }

    #[test]
    fn asks_again_instead_of_guessing() {
        let menu = menu();
        for bad in ["", "दो चाय कैंसल कर दो", "टेबल चार पर दो पिज़्ज़ा", "चाय दो", "टेबल पर दो चाय", "टेबल एक दो चाय टेबल तीन दो चाय", "आज मौसम अच्छा है", "एक सौ चाय बना दो", "cancel two chai"] {
            assert_eq!(show(understand(bad, &menu)), "X", "{bad}");
        }
        let two = [(1, "Veg Biryani"), (2, "Egg Biryani")].map(|(id, n)| Spoken { id, names: vec![n.into()] });
        assert!(understand("एक बिरयानी", &two).is_err());
        assert_eq!(show(understand("दो एग बिरयानी", &two)), "- 2x2");
    }

    #[test]
    fn mixed_speech() {
        let menu = menu();
        for (text, want) in [
            ("टेबलचार पे दू गो चाय", "T4 1x2"),
            ("चार चाय दो", "- 1x4"),
            ("table 4 par 2 masala chai aur ek paneer tikka", "T4 1x2,10x1"),
            ("टेबल 4 पर 2 cold coffee", "T4 4x2"),
            ("केओटी भेज दो", "- KOT "),
        ] {
            assert_eq!(show(understand(text, &menu)), want, "{text}");
        }
assert_eq!(understand("दो चाय और फटाफट एक समोसा", &menu).unwrap().skipped, ["फटाफट"]);
    }
}
