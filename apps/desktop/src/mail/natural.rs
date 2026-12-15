//! Search's words in plain language, read into the operators the search already takes, so the
//! field can offer them under what the person typed: "pdfs from Dana last month" is from:dana
//! has:attachment filename:pdf after:2026-10-01 before:2026-11-01.
//!
//! The rules are small and local on purpose: a file kind, a name, a place, a date, a flag. What
//! they can't read stays a word, and words alone are no suggestion: the search looks for them as
//! they are.

/// A day: (year, month 1-12, day 1-31).
pub type Day = (i32, u32, u32);

/// The search's own operators for words typed in plain language, or None when no rule finds
/// anything to turn into an operator (then the words are searched as they are). today is the
/// person's local date.
pub fn read(text: &str, today: Day) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let words = tokenize(text);
    // A colon is the person's own operator syntax: the words are already a search.
    if words.iter().any(|w| w.text.contains(':')) {
        return None;
    }
    let mut found = Found::default();
    let mut i = 0;
    while i < words.len() {
        i += found.take(&words, i, today);
    }
    found.search()
}

/// One word as typed: its text without surrounding punctuation or quotes, the same lowercased,
/// and whether it was in quotes (which keep it whole, and as typed, in the search).
struct Word {
    text: String,
    lower: String,
    quoted: bool,
}

/// The words of the text: whitespace-separated, surrounding punctuation trimmed, a quoted run
/// kept whole.
fn tokenize(text: &str) -> Vec<Word> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1.is_whitespace() {
            i += 1;
            continue;
        }
        let start = chars[i].0;
        let mut quoted = false;
        while i < chars.len() && (quoted || !chars[i].1.is_whitespace()) {
            if chars[i].1 == '"' {
                quoted = !quoted;
            }
            i += 1;
        }
        let end = chars.get(i).map_or(text.len(), |c| c.0);
        let run = text[start..end].trim_matches(|c: char| matches!(c, ',' | '.' | '?' | '!' | ';'));
        let (run, quoted) = match run.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
            Some(inner) => (inner, true),
            None => (run.trim_matches('"'), false),
        };
        if !run.is_empty() {
            out.push(Word { text: run.to_owned(), lower: run.to_lowercase(), quoted });
        }
    }
    out
}

/// What the words have made so far.
#[derive(Default)]
struct Found {
    from: Option<String>,
    to: Option<String>,
    has: bool,
    filename: Option<&'static str>,
    unread: bool,
    starred: bool,
    place: Option<&'static str>,
    after: Option<Day>,
    before: Option<Day>,
    age: Option<String>,
    words: Vec<String>,
    /// A date is named: only the first one counts.
    dated: bool,
}

impl Found {
    /// The first date named is the one searched; a later one is dropped.
    fn span(&mut self, after: Option<Day>, before: Option<Day>) {
        if self.dated {
            return;
        }
        self.dated = true;
        self.after = after;
        self.before = before;
    }

    /// An age is a date too: the first one named counts.
    fn aged(&mut self, age: String) {
        if self.dated {
            return;
        }
        self.dated = true;
        self.age = Some(age);
    }

    /// What the word at i (with the words after it) makes of itself: how many words it used.
    fn take(&mut self, w: &[Word], i: usize, today: Day) -> usize {
        // A date before anything else: "last month" is a date, not a person or a file.
        if let Some((after, before, n)) = date(w, i, today) {
            self.span(after, before);
            return n;
        }
        // An age: "in the last 3 days", "the past 2 weeks", "older than a year".
        if let Some((age, n)) = age_of(w, i) {
            self.aged(age);
            return n;
        }
        // The person's own sent mail: "from me", "i sent", "sent by me", "that i sent".
        if let Some(n) = own(w, i) {
            self.place.get_or_insert("sent");
            return n;
        }
        // "sent by Dana", "sent to Sasha": a name after the sent word.
        if at(w, i) == "sent"
            && matches!(at(w, i + 1), "by" | "to")
            && let Some((name, n)) = person(w, i + 2)
        {
            if at(w, i + 1) == "by" {
                self.from.get_or_insert(name);
            } else {
                self.to.get_or_insert(name);
            }
            return n + 2;
        }
        // "from Dana Ruiz", "by mum", "with Dana"; "to Sasha".
        if matches!(at(w, i), "from" | "by" | "with" | "to")
            && let Some((name, n)) = person(w, i + 1)
        {
            if at(w, i) == "to" {
                self.to.get_or_insert(name);
            } else {
                self.from.get_or_insert(name);
            }
            return n + 1;
        }
        // Places: "in sent", "sent mail", "spam", "drafts", "archived".
        if let Some((place, n)) = placed(w, i) {
            self.place.get_or_insert(place);
            return n;
        }
        // Flags.
        if at(w, i) == "unread" {
            self.unread = true;
            return 1;
        }
        if at(w, i) == "starred" {
            self.starred = true;
            return 1;
        }
        // File kinds: "pdfs" and its like are mail with a file of that kind.
        if let Some(kind) = file_kind(at(w, i)) {
            self.has = true;
            if self.filename.is_none() {
                self.filename = kind;
            }
            return 1;
        }
        // A rule's word with nothing to take: "from" before a date, "in" with no place. Dropped,
        // so the search doesn't look for it as a word.
        if matches!(at(w, i), "from" | "by" | "with" | "to" | "in" | "during" | "since" | "before" | "after") {
            return 1;
        }
        // A word between rules: "the", "emails", "please".
        if filler(at(w, i)) {
            return 1;
        }
        // The search's own OR (upper case, as Gmail) between words: kept as typed, so it joins
        // them rather than becoming the word "or".
        if is_or(&w[i]) && i > 0 && i + 1 < w.len() {
            self.words.push("OR".to_owned());
            return 1;
        }
        // Anything else is searched as it is: lowercased, a quoted phrase as it was typed.
        self.words.push(if w[i].quoted { format!("\"{}\"", w[i].text) } else { w[i].lower.clone() });
        1
    }

    /// The operators found, in the search's own order, or None when only words were.
    fn search(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if let Some(name) = &self.from {
            parts.push(op("from", name));
        }
        if let Some(name) = &self.to {
            parts.push(op("to", name));
        }
        parts.extend(self.words.iter().cloned());
        if self.has {
            parts.push("has:attachment".to_owned());
        }
        if let Some(file) = self.filename {
            parts.push(format!("filename:{file}"));
        }
        if self.unread {
            parts.push("is:unread".to_owned());
        }
        if self.starred {
            parts.push("is:starred".to_owned());
        }
        if let Some(place) = self.place {
            parts.push(format!("in:{place}"));
        }
        if let Some(day) = self.after {
            parts.push(format!("after:{}", stamp(day)));
        }
        if let Some(day) = self.before {
            parts.push(format!("before:{}", stamp(day)));
        }
        if let Some(age) = &self.age {
            parts.push(age.clone());
        }
        // Nothing but the words themselves: no operator to offer.
        if parts.len() == self.words.len() {
            return None;
        }
        Some(parts.join(" "))
    }
}

/// An operator and its value, quoted when the value has a space in it.
fn op(name: &str, value: &str) -> String {
    if value.contains(char::is_whitespace) {
        format!("{name}:\"{value}\"")
    } else {
        format!("{name}:{value}")
    }
}

/// The word at i, lowercased, or "" past the end.
fn at(w: &[Word], i: usize) -> &str {
    w.get(i).map_or("", |w| w.lower.as_str())
}

/// The date the words at i name: what to search after, what before, and how many words it took.
fn date(w: &[Word], i: usize, today: Day) -> Option<(Option<Day>, Option<Day>, usize)> {
    match at(w, i) {
        "today" => return Some((Some(today), None, 1)),
        "yesterday" => return Some((Some(add_days(today, -1)), Some(today), 1)),
        _ => {}
    }
    // "this week", "last month", "last year": the calendar's own spans.
    if matches!(at(w, i), "this" | "last") {
        let last = at(w, i) == "last";
        let after: Day;
        let before: Option<Day>;
        match at(w, i + 1) {
            "week" => {
                let week = monday(today);
                after = add_days(week, if last { -7 } else { 0 });
                before = last.then_some(week);
            }
            "month" => {
                let (y, m) = if last { month_before(today.0, today.1) } else { (today.0, today.1) };
                after = (y, m, 1);
                before = last.then_some((today.0, today.1, 1));
            }
            "year" => {
                after = (if last { today.0 - 1 } else { today.0 }, 1, 1);
                before = last.then_some((today.0, 1, 1));
            }
            _ => return None,
        }
        return Some((Some(after), before, 2));
    }
    // A month after in, during, from, since, before or after, or with its year anywhere: "in
    // october", "since september 2025", "march 2026".
    let lead = matches!(at(w, i), "in" | "during" | "from" | "since" | "before" | "after");
    let k = if lead { i + 1 } else { i };
    let m = month(at(w, k))?;
    let year = year_of(at(w, k + 1));
    // A month on its own is a plain word ("december book club").
    if !lead && year.is_none() {
        return None;
    }
    let n = if year.is_some() { k + 2 - i } else { k + 1 - i };
    let y = year.unwrap_or_else(|| month_year(m, today));
    let next = next_month(y, m);
    Some(match at(w, i) {
        "since" => (Some((y, m, 1)), None, n),
        "before" => (None, Some((y, m, 1)), n),
        "after" => (Some(next), None, n),
        _ => (Some((y, m, 1)), Some(next), n),
    })
}

/// The age the words at i name ("the last 3 days"): its operator, and how many words it took.
fn age_of(w: &[Word], i: usize) -> Option<(String, usize)> {
    let (older, k) = if at(w, i) == "older" && at(w, i + 1) == "than" {
        (true, i + 2)
    } else {
        let k = match (at(w, i), at(w, i + 1), at(w, i + 2)) {
            ("in", "the", "last" | "past") => i + 3,
            ("the", "past", _) => i + 2,
            ("last" | "past", _, _) => i + 1,
            _ => return None,
        };
        (false, k)
    };
    let count = count(at(w, k))?;
    let unit = unit(at(w, k + 1))?;
    Some((format!("{}_than:{count}{unit}", if older { "older" } else { "newer" }), k + 2 - i))
}

/// The words for the person's own sent mail ("i sent", "from me", "sent by me"), and how many
/// they take.
fn own(w: &[Word], i: usize) -> Option<usize> {
    match (at(w, i), at(w, i + 1), at(w, i + 2)) {
        ("sent", "by", "me") | ("that", "i", "sent") => Some(3),
        ("from" | "by", "me", _) | ("i" | "my", "sent", _) => Some(2),
        _ => None,
    }
}

/// The place the words at i name ("in sent", "sent mail", "spam"), and how many they take.
fn placed(w: &[Word], i: usize) -> Option<(&'static str, usize)> {
    if at(w, i) == "in" {
        return Some((
            match at(w, i + 1) {
                "sent" => "sent",
                "trash" => "trash",
                "spam" => "spam",
                "drafts" => "drafts",
                "archive" => "archive",
                _ => return None,
            },
            2,
        ));
    }
    match at(w, i) {
        "sent" if matches!(at(w, i + 1), "mail" | "messages" | "emails") => Some(("sent", 2)),
        "spam" => Some(("spam", 1)),
        "drafts" => Some(("drafts", 1)),
        "archived" => Some(("archive", 1)),
        _ => None,
    }
}

/// The name a from, by, with or to word takes: the next word, and the one after it when both
/// start with a capital letter. Lowercased, and how many words it took.
fn person(w: &[Word], i: usize) -> Option<(String, usize)> {
    let first = w.get(i)?;
    if taken(&first.lower) || is_or(first) {
        return None;
    }
    if let Some(second) = w.get(i + 1)
        && starts_capital(first)
        && starts_capital(second)
        && !taken(&second.lower)
        && !is_or(second)
    {
        return Some((format!("{} {}", first.lower, second.lower), 2));
    }
    Some((first.lower.clone(), 1))
}

/// Whether the word is the search's own OR: upper case, unquoted, exactly "OR".
fn is_or(w: &Word) -> bool {
    !w.quoted && w.text == "OR"
}

/// Whether the word was typed with a capital letter first.
fn starts_capital(w: &Word) -> bool {
    w.text.chars().next().is_some_and(|c| c.is_uppercase())
}

/// Whether a word belongs to a rule, so a name can't be it: a file kind, a date word, a filler
/// word, an operator's own word or a number.
fn taken(w: &str) -> bool {
    filler(w)
        || file_kind(w).is_some()
        || number(w)
        || month(w).is_some()
        || matches!(
            w,
            "from" | "to" | "by" | "with" | "in" | "during" | "since" | "before" | "after" | "than" | "older" | "newer" | "past" | "last" | "this" | "week" | "weeks" | "month" | "months" | "year" | "years" | "day" | "days" | "today" | "yesterday" | "unread" | "starred" | "sent" | "trash" | "spam" | "drafts" | "archive" | "archived"
        )
}

/// The filename: a file kind names, and whether the words are a file kind at all (None for mail
/// with attachments, which has no kind of its own).
fn file_kind(w: &str) -> Option<Option<&'static str>> {
    Some(match w {
        "pdf" | "pdfs" => Some("pdf"),
        "doc" | "docs" | "docx" | "word" | "document" | "documents" => Some("doc"),
        "spreadsheet" | "spreadsheets" | "sheet" | "sheets" | "excel" | "xls" | "xlsx" => Some("xls"),
        "csv" => Some("csv"),
        "image" | "images" | "photo" | "photos" | "picture" | "pictures" | "pic" | "pics" | "jpg" | "jpeg" => Some("jpg"),
        "png" => Some("png"),
        "slides" | "deck" | "decks" | "presentation" | "presentations" | "ppt" | "pptx" | "keynote" => Some("ppt"),
        "zip" | "zips" => Some("zip"),
        "attachment" | "attachments" | "attached" | "file" | "files" => None,
        _ => return None,
    })
}

/// Words the search's sentences use up, which make nothing on their own.
fn filler(w: &str) -> bool {
    matches!(
        w,
        "email" | "emails" | "mail" | "mails" | "message" | "messages" | "show" | "me" | "find" | "all" | "my" | "the" | "a" | "an" | "any" | "some" | "that" | "which" | "about" | "regarding" | "re" | "of" | "for" | "with" | "please" | "search" | "look" | "looking" | "i" | "i'm" | "and"
    )
}

/// The month a word names: its full name or its three letters, 1 through 12.
fn month(w: &str) -> Option<u32> {
    Some(match w {
        "january" | "jan" => 1,
        "february" | "feb" => 2,
        "march" | "mar" => 3,
        "april" | "apr" => 4,
        "may" => 5,
        "june" | "jun" => 6,
        "july" | "jul" => 7,
        "august" | "aug" => 8,
        "september" | "sep" => 9,
        "october" | "oct" => 10,
        "november" | "nov" => 11,
        "december" | "dec" => 12,
        _ => return None,
    })
}

/// A four-digit year.
fn year_of(w: &str) -> Option<i32> {
    if w.len() == 4 && w.chars().all(|c| c.is_ascii_digit()) {
        w.parse().ok()
    } else {
        None
    }
}

/// The year a month named without one means: this year's, unless it's still to come, then last
/// year's.
fn month_year(m: u32, today: Day) -> i32 {
    if m > today.1 { today.0 - 1 } else { today.0 }
}

/// The first of the month after y-m.
fn next_month(y: i32, m: u32) -> Day {
    if m == 12 { (y + 1, 1, 1) } else { (y, m + 1, 1) }
}

/// The year and month before y-m.
fn month_before(y: i32, m: u32) -> (i32, u32) {
    if m == 1 { (y - 1, 12) } else { (y, m - 1) }
}

/// A small number: its digits, or the word for it up to twelve.
fn count(w: &str) -> Option<u32> {
    if !w.is_empty() && w.chars().all(|c| c.is_ascii_digit()) {
        return w.parse().ok();
    }
    Some(match w {
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        _ => return None,
    })
}

/// Whether a word is a number: its digits, or the word for a small one.
fn number(w: &str) -> bool {
    !w.is_empty() && (w.chars().all(|c| c.is_ascii_digit()) || count(w).is_some())
}

/// The unit an age's number counts: days, weeks, months or years.
fn unit(w: &str) -> Option<char> {
    Some(match w {
        "day" | "days" => 'd',
        "week" | "weeks" => 'w',
        "month" | "months" => 'm',
        "year" | "years" => 'y',
        _ => return None,
    })
}

/// A day as the search writes it.
fn stamp(d: Day) -> String {
    format!("{:04}-{:02}-{:02}", d.0, d.1, d.2)
}

/// The day n days after d (before it, when n is negative).
fn add_days(d: Day, n: i64) -> Day {
    civil(days(d) + n)
}

/// The Monday of d's week.
fn monday(d: Day) -> Day {
    add_days(d, -weekday(d))
}

/// The day of the week, Monday 0 through Sunday 6.
fn weekday(d: Day) -> i64 {
    (days(d) + 3).rem_euclid(7)
}

/// The days from 1970-01-01 to this day (Howard Hinnant's calendar).
fn days(day: Day) -> i64 {
    let (mut y, m, d) = (day.0 as i64, day.1 as i64, day.2 as i64);
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The day that many days after 1970-01-01 (Howard Hinnant's calendar).
fn civil(z: i64) -> Day {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((if m <= 2 { y + 1 } else { y }) as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sunday 29 November 2026: this week's Monday is the 23rd.
    const TODAY: Day = (2026, 11, 29);

    /// What the field would offer under these words today.
    fn suggest(text: &str) -> Option<String> {
        read(text, TODAY)
    }

    #[test]
    fn files_people_flags_and_places() {
        assert_eq!(suggest("pdfs from Dana last month").as_deref(), Some("from:dana has:attachment filename:pdf after:2026-10-01 before:2026-11-01"));
        assert_eq!(suggest("photos from maya").as_deref(), Some("from:maya has:attachment filename:jpg"));
        assert_eq!(suggest("unread from priya this week").as_deref(), Some("from:priya is:unread after:2026-11-23"));
        assert_eq!(suggest("invoices from amara in october").as_deref(), Some("from:amara invoices after:2026-10-01 before:2026-11-01"));
        assert_eq!(suggest("emails i sent yesterday").as_deref(), Some("in:sent after:2026-11-28 before:2026-11-29"));
        assert_eq!(suggest("spreadsheets from kemi").as_deref(), Some("from:kemi has:attachment filename:xls"));
        assert_eq!(suggest("starred mail from mum").as_deref(), Some("from:mum is:starred"));
        assert_eq!(suggest("messages to sasha last week").as_deref(), Some("to:sasha after:2026-11-16 before:2026-11-23"));
        assert_eq!(suggest("attachments from the last 3 days").as_deref(), Some("has:attachment newer_than:3d"));
        assert_eq!(suggest("receipts since september").as_deref(), Some("receipts after:2026-09-01"));
        assert_eq!(suggest("from Dana Ruiz about the lease").as_deref(), Some("from:\"dana ruiz\" lease"));
        assert_eq!(suggest("in december").as_deref(), Some("after:2025-12-01 before:2026-01-01"));
        assert_eq!(suggest("march 2026 planning").as_deref(), Some("planning after:2026-03-01 before:2026-04-01"));
        assert_eq!(suggest("pdfs").as_deref(), Some("has:attachment filename:pdf"));
    }

    #[test]
    fn ages_places_and_own_mail() {
        assert_eq!(suggest("sent by me").as_deref(), Some("in:sent"));
        assert_eq!(suggest("from me").as_deref(), Some("in:sent"));
        assert_eq!(suggest("by me").as_deref(), Some("in:sent"));
        assert_eq!(suggest("that i sent").as_deref(), Some("in:sent"));
        assert_eq!(suggest("sent mail").as_deref(), Some("in:sent"));
        assert_eq!(suggest("in spam").as_deref(), Some("in:spam"));
        assert_eq!(suggest("archived").as_deref(), Some("in:archive"));
        assert_eq!(suggest("drafts").as_deref(), Some("in:drafts"));
        assert_eq!(suggest("older than 2 weeks").as_deref(), Some("older_than:2w"));
        assert_eq!(suggest("the past two days").as_deref(), Some("newer_than:2d"));
        assert_eq!(suggest("in the last six months").as_deref(), Some("newer_than:6m"));
    }

    #[test]
    fn names_and_quoted_phrases() {
        assert_eq!(suggest("from \"Dana Ruiz\"").as_deref(), Some("from:\"dana ruiz\""));
        assert_eq!(suggest("\"Book Club\" from Dana").as_deref(), Some("from:dana \"Book Club\""));
        assert_eq!(suggest("to sasha").as_deref(), Some("to:sasha"));
    }

    #[test]
    fn the_calendar_around_the_new_year() {
        assert_eq!(read("today", (2026, 1, 1)).as_deref(), Some("after:2026-01-01"));
        assert_eq!(read("yesterday", (2026, 1, 1)).as_deref(), Some("after:2025-12-31 before:2026-01-01"));
        assert_eq!(read("last month", (2026, 1, 15)).as_deref(), Some("after:2025-12-01 before:2026-01-01"));
        assert_eq!(read("last week", (2026, 3, 2)).as_deref(), Some("after:2026-02-23 before:2026-03-02"));
        assert_eq!(read("last week", (2026, 1, 1)).as_deref(), Some("after:2025-12-22 before:2025-12-29"));
        assert_eq!(read("this month", (2026, 1, 15)).as_deref(), Some("after:2026-01-01"));
        assert_eq!(read("this year", (2026, 1, 1)).as_deref(), Some("after:2026-01-01"));
        assert_eq!(read("last year", (2026, 1, 1)).as_deref(), Some("after:2025-01-01 before:2026-01-01"));
        assert_eq!(read("in february", (2024, 3, 15)).as_deref(), Some("after:2024-02-01 before:2024-03-01"));
    }

    #[test]
    fn words_alone_are_no_suggestion() {
        for text in ["lease", "dana", "december book club", "from:dana pdf", "", "the", "!!! ??? ..."] {
            assert_eq!(suggest(text).as_deref(), None, "{text}");
        }
    }

    #[test]
    fn nothing_typed_takes_the_app_down() {
        for text in ["🙂", "日本語", "from", "to", "in", "last", "before", ":"] {
            let _ = suggest(text);
        }
        assert_eq!(suggest(&"pdf ".repeat(10_000)).as_deref(), Some("has:attachment filename:pdf"));
        assert_eq!(suggest(&" ".repeat(10_000)).as_deref(), None);
    }
}
