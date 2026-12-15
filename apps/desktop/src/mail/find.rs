//! Search's words, read the way the engine reads them (inbox_store::search::parse), so the
//! field can help while the person types: what an operator expects next, which tokens the
//! engine would quietly ignore and why, and the quiet filter chips under the field.
//!
//! The engine accepts every query: a value it can't use (before:soon, is:urgent, a label that
//! isn't there) is dropped without a word. These checks say so in place instead.

use std::cell::RefCell;
use std::ops::Range;

thread_local! {
    /// Addresses for from:me and recipient OR chains (`set_me`).
    static ME: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Addresses known to the directory. The store also knows the account's aliases.
pub fn set_me(addresses: Vec<String>) {
    let mut out: Vec<String> = Vec::new();
    for a in addresses.into_iter().map(|a| a.trim().to_lowercase()).filter(|a| a.contains('@')) {
        if !out.contains(&a) {
            out.push(a);
        }
    }
    ME.with_borrow_mut(|me| *me = out);
}

/// Tokens the engine would ignore: their bytes and why.
pub type Problems = Vec<(Range<usize>, String)>;
/// What the token being typed could become: its bytes, and choices as (shown, inserted).
pub type Suggestions = (Range<usize>, Vec<(String, String)>);

pub use inbox_core::search_text::{Token, tokens, HAS_VALUES, IS_VALUES, left_out};
use inbox_api::{DateOrder, GmailCategory, RecipientFilter};

/// The filters ⇧U and ⇧S put in the words (`Event::Filter`), as the chips do.
pub const UNREAD: &str = "is:unread";
pub const STARRED: &str = "is:starred";
pub const DIRECT: &str = "is:direct";

pub const RECIPIENTS: [RecipientFilter; 4] = [RecipientFilter::Direct, RecipientFilter::Group, RecipientFilter::To, RecipientFilter::Cc];

pub fn recipient_name(filter: RecipientFilter) -> &'static str {
    match filter {
        RecipientFilter::Direct => "Just me",
        RecipientFilter::Group => "Me and others",
        RecipientFilter::To => "To me",
        RecipientFilter::Cc => "Cc’d to me",
    }
}

fn recipient(t: &Token) -> Option<RecipientFilter> {
    RecipientFilter::of(t.op.as_deref()?, &t.value)
}

pub fn with_recipient(q: &str, choice: Option<RecipientFilter>) -> String {
    replace_filter(q, |t| recipient(t).is_some(), choice.map(|r| r.token().to_owned()))
}

/// The role words in: takes besides a label's name.
pub const ROLE_WORDS: &[&str] = &["inbox", "sent", "drafts", "starred", "trash", "spam", "archive", "all"];

const DUE: &[&str] = &["today", "tomorrow", "overdue"];

/// A date filter the engine takes (before:, after:, older_than:, newer_than: with a value it
/// reads): only these count as a filter that's on.
pub fn date_filter_ok(t: &Token) -> bool {
    match t.op.as_deref() {
        Some("before" | "after") => date_ok(&t.value),
        Some("older_than" | "newer_than") => age_ok(&t.value),
        _ => false,
    }
}

fn date_ok(v: &str) -> bool {
    let parts: Vec<&str> = v.split(['-', '/']).collect();
    let [y, m, d] = parts.as_slice() else { return false };
    matches!((y.parse::<i64>(), m.parse::<i64>(), d.parse::<i64>()), (Ok(y), Ok(m), Ok(d)) if (1900..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d))
}

fn age_ok(v: &str) -> bool {
    let Some(at) = v.find(|c: char| !c.is_ascii_digit()) else { return false };
    at > 0 && matches!(&v[at..], "d" | "w" | "m" | "y" | "h")
}

/// What's wrong with each token the engine would ignore, as the field says it. labels are the
/// names in: can take (lowercased). The token being typed (no space after it yet) isn't judged
/// until the person moves on.
pub fn problems(q: &str, labels: &[String]) -> Problems {
    let toks = tokens(q);
    let typing = !q.ends_with(char::is_whitespace);
    let mut out = Vec::new();
    for (n, t) in toks.iter().enumerate() {
        // OR joins words, phrases, from:, to: and subject: (the engine's round 4); beside any
        // other filter it's refused (orNeedsText).
        if t.op.is_none() && &q[t.range.clone()] == "OR" {
            let joins = |x: Option<&Token>| x.is_none_or(|x| x.op.as_deref().is_none_or(|o| matches!(o, "from" | "to" | "cc" | "subject")));
            if !joins(n.checked_sub(1).and_then(|p| toks.get(p))) || !joins(toks.get(n + 1)) {
                out.push((t.range.clone(), "OR joins words, names and subjects, not other filters.".to_owned()));
            }
            continue;
        }
        if left_out(&q[t.range.clone()]) {
            out.push((t.range.clone(), format!("Crypt can't leave words out yet: “{}” isn't searched.", &q[t.range.clone()])));
            continue;
        }
        let Some(op) = &t.op else { continue };
        let v = t.value.to_lowercase();
        // The word being typed is let be while it can still become something valid; one that
        // can't (is:nonsense) is marked at once (3R1).
        if typing && n + 1 == toks.len() && could_become(op, &v, labels) {
            continue;
        }
        let why = match op.as_str() {
            "from" | "to" | "cc" if v == "me" && ME.with_borrow(Vec::is_empty) => Some(format!("{op}:me needs an account of your own.")),
            "from" | "to" | "cc" | "subject" | "filename" | "attachment" | "task" => None,
            "sort" if DateOrder::of(&v).is_none() => Some("Use sort:newest or sort:oldest.".to_owned()),
            "category" if GmailCategory::of(&v).is_none() => Some("Use primary, promotions, social, updates or forums.".to_owned()),
            "due" if !DUE.contains(&v.as_str()) && inbox_api::task_date(&v).is_none() => Some("Try due:today or due:YYYY-MM-DD.".to_owned()),
            "is" if !IS_VALUES.contains(&v.as_str()) => Some(format!("is: takes {}.", IS_VALUES.join(", "))),
            "has" if !HAS_VALUES.contains(&v.as_str()) => Some("has: takes attachment.".to_owned()),
            "before" | "after" if !date_ok(&v) => Some(format!("{op}: takes a date like 2026-11-01.")),
            "older_than" | "newer_than" if !age_ok(&v) => Some(format!("{op}: takes an age like 7d, 2w, 3m or 1y.")),
            "in" | "label" if !ROLE_WORDS.contains(&v.as_str()) && !labels.contains(&v) && GmailCategory::of(&v).is_none() => Some(format!("There's no label called “{}”.", t.value)),
            "is" | "has" | "before" | "after" | "older_than" | "newer_than" | "in" | "label" | "category" | "sort" | "due" => None,
            _ => Some(format!("{op}: isn't a filter; it's searched as words.")),
        };
        if let Some(why) = why {
            out.push((t.range.clone(), why));
        }
    }
    out
}

/// What the token being typed could become: the bytes it covers, and choices as (shown,
/// inserted). After from: or to:, people; after in:, labels; after is: and has:, their values.
pub fn suggestions(q: &str, people: &[(String, String)], labels: &[String]) -> Option<Suggestions> {
    if q.ends_with(char::is_whitespace) {
        return None;
    }
    let t = tokens(q).pop()?;
    let op = t.op.clone()?;
    let typed = t.value.to_lowercase();
    let pick = |all: Vec<(String, String)>| -> Vec<(String, String)> { all.into_iter().filter(|(shown, ins)| typed.is_empty() || shown.to_lowercase().contains(&typed) || ins.to_lowercase().contains(&typed)).take(6).collect() };
    let choices = match op.as_str() {
        "from" | "to" => pick(
            ME.with_borrow(|me| (!me.is_empty()).then(|| ("me".to_owned(), format!("{op}:me "))))
                .into_iter()
                .chain(people.iter().map(|(name, address)| {
                    let shown = if name.is_empty() || name == address { address.clone() } else { format!("{name} · {address}") };
                    (shown, format!("{op}:{} ", quote(address)))
                }))
                .collect(),
        ),
        "in" | "label" => pick(ROLE_WORDS.iter().map(|w| (w.to_string(), format!("in:{w} "))).chain(labels.iter().map(|l| (l.clone(), format!("in:{} ", quote(l))))).collect()),
        "sort" => pick(ORDERS.iter().map(|&o| (order_label(o).to_owned(), format!("{} ", o.token()))).collect()),
        "category" => pick(GmailCategory::ALL.iter().map(|c| (c.name.to_owned(), format!("{} ", c.token()))).collect()),
        "is" => pick(IS_VALUES.iter().map(|v| (v.to_string(), format!("is:{v} "))).collect()),
        "cc" => pick(vec![("me".to_owned(), "cc:me ".to_owned())]),
        "due" => pick(DUE.iter().map(|v| (v.to_string(), format!("due:{v} "))).collect()),
        "has" => pick(HAS_VALUES.iter().map(|v| (v.to_string(), format!("has:{v} "))).collect()),
        _ => return None,
    };
    // Nothing to offer once the value is exactly the one choice.
    let typed_tok = &q[t.range.clone()];
    if choices.is_empty() || (choices.len() == 1 && choices[0].1.trim().eq_ignore_ascii_case(typed_tok)) {
        return None;
    }
    Some((t.range, choices))
}

/// The words with an entity chosen (Enter or Tab on it, or a click): its plain words give way
/// to `from:VALUE`, put first, and every operator stays as typed ("cyber is:unread" with
/// "example.org" → "from:example.org is:unread "). Ends with a space, so the next word typed
/// is a word of its own.
pub fn scope_to(q: &str, value: &str) -> String {
    let mut out = format!("from:{}", quote(value));
    for t in tokens(q) {
        if t.op.is_some() {
            out.push(' ');
            out.push_str(&q[t.range.clone()]);
        }
    }
    out.push(' ');
    out
}

/// The query with choice in place of the bytes range.
pub fn replace(q: &str, range: Range<usize>, choice: &str) -> String {
    format!("{}{}{}", &q[..range.start], choice, q[range.end..].trim_start())
}

/// Whether the query holds this filter (its chip is on).
pub fn has(q: &str, filter: &str) -> bool {
    match filter {
        UNREAD => active(q).unread,
        STARRED => active(q).starred,
        DIRECT => active(q).recipient == Some(RecipientFilter::Direct),
        "has:attachment" => active(q).attachment,
        _ => tokens(q).iter().any(|t| q[t.range.clone()].eq_ignore_ascii_case(filter)),
    }
}

/// The picker showing under the search field. Its choices edit the same query as typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Account,
    From,
    Recipient,
    Folder,
    Category,
    Date,
    Filters,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filter {
    Scope(bool),
    Account(Option<String>),
    Toggle(&'static str),
    From(Option<String>),
    Recipient(Option<RecipientFilter>),
    Folder(Option<String>),
    Category(Option<GmailCategory>),
    Date(Option<String>),
    Sort(Option<DateOrder>),
    Reset,
}

pub const ORDERS: [DateOrder; 2] = [DateOrder::Newest, DateOrder::Oldest];

pub fn order_label(order: DateOrder) -> &'static str {
    match order {
        DateOrder::Newest => "Newest first",
        DateOrder::Oldest => "Oldest first",
    }
}

pub const DATE_PRESETS: &[(&str, &str)] = &[
    ("newer_than:7d", "Last 7 days"),
    ("newer_than:1m", "Last month"),
    ("newer_than:1y", "Last year"),
    ("older_than:1y", "Older than a year"),
];

pub fn date_label(token: &str) -> String {
    if let Some((_, name)) = DATE_PRESETS.iter().find(|(t, _)| t.eq_ignore_ascii_case(token)) {
        return (*name).to_owned();
    }
    match token.split_once(':') {
        Some(("newer_than", age)) => format!("Last {age}"),
        Some(("older_than", age)) => format!("Older than {age}"),
        Some(("after", date)) => format!("After {date}"),
        Some(("before", date)) => format!("Before {date}"),
        _ => token.to_owned(),
    }
}

/// Values to reflect in the controls, whether typed, picked or recalled.
#[derive(Default)]
pub struct Active {
    pub resettable: bool,
    pub unread: bool,
    pub starred: bool,
    pub attachment: bool,
    pub recipient: Option<RecipientFilter>,
    pub from: Option<String>,
    pub folder: Option<String>,
    pub category: Option<GmailCategory>,
    pub date: Option<String>,
    pub sort: Option<DateOrder>,
}

pub fn active(q: &str) -> Active {
    let mut a = Active::default();
    for t in tokens(q).into_iter().filter(|t| !t.value.is_empty()) {
        a.resettable |= resettable(&t);
        if let Some(choice) = recipient(&t) {
            a.recipient = Some(choice);
        }
        match t.op.as_deref() {
            Some("is") => match t.value.to_ascii_lowercase().as_str() {
                "unread" => a.unread = true,
                "read" => a.unread = false,
                "starred" => a.starred = true,
                "unstarred" => a.starred = false,
                _ => {}
            },
            Some("has") if HAS_VALUES.contains(&t.value.to_ascii_lowercase().as_str()) => a.attachment = true,
            Some("from") => a.from = Some(t.value),
            Some("in" | "label") => a.folder = Some(t.value),
            Some("category") => a.category = GmailCategory::of(&t.value),
            Some("sort") => a.sort = DateOrder::of(&t.value),
            Some(op) if date_filter_ok(&t) => a.date = Some(format!("{op}:{}", t.value)),
            _ => {}
        }
    }
    a
}

pub fn quote(v: &str) -> String {
    if v.contains(char::is_whitespace) { format!("\"{v}\"") } else { v.to_owned() }
}

/// Replace a group of filters without splitting quoted terms or leaving an orphaned OR.
pub fn replace_filter(q: &str, remove: impl Fn(&Token) -> bool, next: Option<String>) -> String {
    let mut kept = Vec::new();
    let mut removed = false;
    for t in tokens(q) {
        if remove(&t) {
            if kept.last() == Some(&"OR") {
                kept.pop();
            }
            removed = true;
        } else if !removed || &q[t.range.clone()] != "OR" {
            kept.push(&q[t.range]);
            removed = false;
        }
    }
    if let Some(value) = &next {
        kept.push(value);
    }
    let mut text = kept.join(" ");
    if !text.is_empty() && !text.ends_with(':') {
        text.push(' ');
    }
    text
}

pub fn resettable(t: &Token) -> bool {
    match t.op.as_deref() {
        Some("is") => IS_VALUES.contains(&t.value.to_ascii_lowercase().as_str()),
        Some("has") => HAS_VALUES.contains(&t.value.to_ascii_lowercase().as_str()),
        Some("from" | "to" | "cc" | "in" | "label" | "category" | "sort" | "filename" | "attachment" | "task" | "due") => true,
        _ => date_filter_ok(t),
    }
}

/// A chip pressed: its filter added at the end, or taken out if it was there. The engine
/// takes the last read/starred condition, and accepts both spellings of has:attachment.
pub fn toggle(q: &str, filter: &str) -> String {
    let on = active(q);
    let (selected, op, values): (_, _, &[&str]) = match filter {
        UNREAD => (on.unread, "is", &["read", "unread"]),
        STARRED => (on.starred, "is", &["starred", "unstarred"]),
        DIRECT => return with_recipient(q, (on.recipient != Some(RecipientFilter::Direct)).then_some(RecipientFilter::Direct)),
        "has:attachment" => (on.attachment, "has", HAS_VALUES),
        _ => return replace_filter(q, |t| q[t.range.clone()].eq_ignore_ascii_case(filter), (!has(q, filter)).then(|| filter.to_owned())),
    };
    replace_filter(q, |t| t.op.as_deref() == Some(op) && values.contains(&t.value.to_ascii_lowercase().as_str()), (!selected).then(|| filter.to_owned()))
}

/// The plain words, for marking matches where the engine gave no ranges.
pub fn words(q: &str) -> Vec<String> {
    tokens(q).into_iter().filter(|t| t.op.is_none() || t.op.as_deref() == Some("subject")).map(|t| t.value.to_lowercase()).filter(|w| !w.is_empty()).collect()
}

pub fn engine_text(q: &str) -> String {
    ME.with_borrow(|me| inbox_core::search_text::engine_text(q, me))
}

/// Whether the operator being typed could still become valid as it's finished.
fn could_become(op: &str, v: &str, labels: &[String]) -> bool {
    match op {
        "is" => IS_VALUES.iter().any(|x| x.starts_with(v)),
        "sort" => ORDERS.iter().any(|o| o.token().trim_start_matches("sort:").starts_with(v)),
        "category" => GmailCategory::ALL.iter().any(|c| c.name.to_ascii_lowercase().starts_with(v)),
        "has" => HAS_VALUES.iter().any(|x| x.starts_with(v)),
        "in" | "label" => ROLE_WORDS.iter().any(|x| x.starts_with(v)) || labels.iter().any(|l| l.starts_with(v)),
        "due" => DUE.iter().any(|d| d.starts_with(v)) || (v.len() < 10 && v.chars().all(|c| c.is_ascii_digit() || c == '-')),
        "before" | "after" | "older_than" | "newer_than" | "from" | "to" | "cc" | "subject" | "filename" | "attachment" | "task" => true,
        _ => false,
    }
}
