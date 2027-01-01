//! "कल की बिक्री कितनी थी", "25 दिसंबर की सेल": which day's sales somebody asks for.
use crate::{spent, spoken};
use chrono::{Datelike, NaiveDate};

const SALES: &str = "बिक्री बिकरी बिका सेल सेल्स कमाई गल्ला sale sales sell bikri kamai";
const MONTHS: [&str; 12] = ["जनवरी january", "फरवरी february", "मार्च march", "अप्रैल april", "मई may", "जून june", "जुलाई july", "अगस्त august", "सितंबर september", "अक्टूबर अक्तूबर october", "नवंबर november", "दिसंबर december"];
const AROUND: &str = "का की के को कितना कितनी कितने क्या है हैं था थी थे हुआ हुई हुए रही रहा तक टोटल कुल पूरे पूरी दिन दिखाओ दिखा बताओ बता तारीख how much what was were is the of on for show total tell me kitna kitni ka ki hai thi hui batao";

fn any(word: &str, list: &str) -> bool {
    list.split_whitespace().any(|w| w == word || spoken::far(w, word) <= 0.2)
}

/// How many days ago. None when it is not about sales, or has other words in it.
pub(crate) fn sales(words: &[String], today: NaiveDate) -> Option<u64> {
    if !words.iter().any(|w| any(w, SALES)) {
        return None;
    }
    let (mut back, mut day, mut month) = (None, None, None);
    for w in words.iter().filter(|w| !any(w, SALES)) {
        if let Some((_, b)) = [("आज aaj today अभी", 0), ("कल kal yesterday", 1), ("परसों परसो parso", 2)].into_iter().find(|d| any(w, d.0)) {
            back = Some(b);
        } else if let Some(m) = MONTHS.iter().position(|m| any(w, m)) {
            month = Some(m as u32 + 1);
        } else if any(w, AROUND) {
        } else {
            day = Some(u32::try_from(spent::number(w)?).ok()?);
        }
    }
    let Some(day) = day else { return if month.is_some() { None } else { Some(back.unwrap_or(0)) } };
    // The last day with that date: "25" in the first days of January was in December.
    let (mut y, mut m) = (today.year(), month.unwrap_or(today.month()));
    for _ in 0..12 {
        if let Some(d) = NaiveDate::from_ymd_opt(y, m, day).filter(|d| *d <= today) {
            return Some((today - d).num_days() as u64);
        }
        if month.is_some() || m == 1 {
            y -= 1;
            m = month.unwrap_or(12);
        } else {
            m -= 1;
        }
    }
    None
}

#[test]
fn which_day() {
    let today = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    let ask = |t: &str| sales(&crate::command::words(t), today);
    for (text, back) in [("आज की बिक्री कितनी है", Some(0)), ("बिक्री बताओ", Some(0)), ("कल कितनी सेल हुई", Some(1)), ("परसों की बिक्री", Some(2)), ("25 दिसंबर की सेल", Some(7)), ("पच्चीस तारीख की बिक्री", Some(7)),
        ("yesterday sales", Some(1)), ("दिसंबर की बिक्री", None), ("पचास तारीख की बिक्री", None), ("टेबल दो पर एक चाय", None), ("प्याज कितना है", None), ("प्याज की बिक्री", None)] {
        assert_eq!(ask(text), back, "{text}");
    }
}
