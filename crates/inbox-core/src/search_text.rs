//! Search field words shared by the desktop and readers of saved inbox splits.
use std::ops::Range;

/// One token of the query: its bytes, its operator (lowercased) and value when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub range: Range<usize>,
    pub op: Option<String>,
    pub value: String,
}

/// The query's tokens: whitespace-separated, a quoted run kept whole.
pub fn tokens(q: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = q.char_indices().collect();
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
        let end = chars.get(i).map_or(q.len(), |c| c.0);
        let text = &q[start..end];
        let (op, value) = match text.split_once(':') {
            Some((k, v)) if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic() || c == '_') && !text.starts_with('"') => (Some(k.to_ascii_lowercase()), v.trim_matches('"').to_owned()),
            _ => (None, text.trim_matches('"').to_owned()),
        };
        out.push(Token { range: start..end, op, value });
    }
    out
}

/// A message's visible addressing. A missing To header is not evidence of a blind copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipientFilter {
    Direct,
    Group,
    To,
    Cc,
}

impl RecipientFilter {
    pub fn of(op: &str, value: &str) -> Option<Self> {
        match op {
            "is" if value.eq_ignore_ascii_case("direct") => Some(Self::Direct),
            "is" if value.eq_ignore_ascii_case("group") => Some(Self::Group),
            "to" if value.eq_ignore_ascii_case("me") => Some(Self::To),
            "cc" if value.eq_ignore_ascii_case("me") => Some(Self::Cc),
            _ => None,
        }
    }
    pub fn token(self) -> &'static str {
        match self {
            Self::Direct => "is:direct",
            Self::Group => "is:group",
            Self::To => "to:me",
            Self::Cc => "cc:me",
        }
    }
}

/// An explicit chronological search. Without it, the engine ranks text
/// matches and shows filter-only searches newest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateOrder {
    Newest,
    Oldest,
}

impl DateOrder {
    pub fn of(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("newest") {
            Some(Self::Newest)
        } else if value.eq_ignore_ascii_case("oldest") {
            Some(Self::Oldest)
        } else {
            None
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Newest => "sort:newest",
            Self::Oldest => "sort:oldest",
        }
    }
}

/// A Gmail category is an explicit system label on a message. It isn't
/// Crypt's local filing of the conversation, or a user label of the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GmailCategory {
    pub name: &'static str,
    pub label: &'static str,
}

impl GmailCategory {
    pub const ALL: [Self; 5] = [
        Self { name: "Primary", label: "CATEGORY_PERSONAL" },
        Self { name: "Promotions", label: "CATEGORY_PROMOTIONS" },
        Self { name: "Social", label: "CATEGORY_SOCIAL" },
        Self { name: "Updates", label: "CATEGORY_UPDATES" },
        Self { name: "Forums", label: "CATEGORY_FORUMS" },
    ];

    pub fn of(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name.eq_ignore_ascii_case(value) || c.label.eq_ignore_ascii_case(value))
    }

    pub fn token(self) -> String {
        format!("category:{}", self.name.to_ascii_lowercase())
    }
}

/// A local conversation state, independent of the provider's flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadMark {
    Pinned,
    Watched,
    Muted,
}

impl ThreadMark {
    pub fn of(op: &str, value: &str) -> Option<Self> {
        if op != "is" {
            return None;
        }
        match value {
            v if v.eq_ignore_ascii_case("pinned") => Some(Self::Pinned),
            v if v.eq_ignore_ascii_case("watched") => Some(Self::Watched),
            v if v.eq_ignore_ascii_case("muted") => Some(Self::Muted),
            _ => None,
        }
    }

    pub fn in_query(self, query: &str) -> bool {
        tokens(query).iter().any(|t| Self::of(t.op.as_deref().unwrap_or_default(), &t.value) == Some(self))
    }
}

pub const IS_VALUES: &[&str] = &["unread", "read", "starred", "unstarred", "pinned", "watched", "muted", "unanswered", "waiting", "direct", "group", "task", "overdue", "sales", "expired"];
pub const HAS_VALUES: &[&str] = &["attachment", "attachments"];

pub fn asks_for_tasks(query: &str) -> bool {
    tokens(query).iter().any(|t| match t.op.as_deref() {
        Some("is") => t.value.eq_ignore_ascii_case("task") || t.value.eq_ignore_ascii_case("overdue"),
        Some("task" | "due") => !t.value.is_empty(),
        _ => false,
    })
}

/// A word with a minus before it, which other mail apps leave out of the results: the engine
/// can't, and would look for the word itself.
pub fn left_out(raw: &str) -> bool {
    raw.len() > 1 && raw.starts_with('-')
}

/// What goes to the engine: the words less any operator still waiting for its value ("from:"
/// as the person picks someone), which the engine would otherwise search for as a word.
pub fn engine_text(q: &str, addresses: &[String]) -> String {
    let parts = tokens(q);
    let or = |i: usize| parts.get(i).is_some_and(|t| &q[t.range.clone()] == "OR");
    parts.iter().enumerate()
        .filter(|(_, t)| !(t.op.is_some() && t.value.is_empty()) && !left_out(&q[t.range.clone()]))
        .map(|(i, t)| match t.op.as_deref() {
            // A standalone to:me or cc:me is a header check in the store (including
            // aliases). Preserve full-text OR chains, which join text terms only.
            Some(op @ ("from" | "to" | "cc")) if t.value.eq_ignore_ascii_case("me") && !addresses.is_empty()
                && (op == "from" || (i > 0 && or(i - 1)) || or(i + 1)) => addresses.iter().map(|a| format!("{op}:{a}")).collect::<Vec<_>>().join(" OR "),
            // A value is: or has: doesn't take would be ignored and match everything; it's
            // looked for as a word instead, as the field's mark says.
            Some("is") if !IS_VALUES.contains(&t.value.to_lowercase().as_str()) => t.value.clone(),
            Some("has") if !HAS_VALUES.contains(&t.value.to_lowercase().as_str()) => t.value.clone(),
            _ => q[t.range.clone()].to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a split's search asks for read mail: the engine keeps one `is:read`/`is:unread`
/// field and the last of the two wins, so a count asked with `is:unread` first would come back
/// as read mail's.
fn read_only(query: &str) -> bool {
    tokens(query)
        .into_iter()
        .rev()
        .find(|t| t.op.as_deref() == Some("is") && (t.value.eq_ignore_ascii_case("read") || t.value.eq_ignore_ascii_case("unread")))
        .is_some_and(|t| t.value.eq_ignore_ascii_case("read"))
}

/// The search command accepts at most 1,024 bytes after field normalization.
pub fn readable(text: &str) -> bool {
    !text.is_empty() && text.len() <= 1024
}

/// The unread tally is a separate saved search, prefixed so its last typed word
/// keeps its prefix match. A read-only or unreadable split has no unread tally.
pub fn unread_split_text(query: &str, text: &str) -> Option<String> {
    if !readable(text) || read_only(query) { return None; }
    let unread = format!("is:unread {text}");
    readable(&unread).then_some(unread)
}
