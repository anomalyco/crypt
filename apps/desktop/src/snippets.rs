//! Snippets: saved replies the person inserts while writing. Typing ";" and the start of a
//! snippet's name offers it; Tab puts it in, its fill-ins filled for the first To recipient, in
//! place of the trigger as one step of the message's undo.

use inbox_core::Snippet;

use crate::compose::{self, Composer, Field};

/// What the composer's snippet list knows: which one is highlighted, and whether Escape put the
/// list away for the trigger being typed (it comes back at the next ";").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pick {
    /// Which of the matches the list highlights.
    pub at: usize,
    /// The byte offset of the ";" whose list Escape put away.
    pub hidden: Option<usize>,
}

/// A trigger being typed in the message: the ";" at `start` (a byte offset) and the letters after
/// it up to the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub start: usize,
    pub typed: String,
}

/// Whether `c` is one of the characters a snippet's name is typed with.
fn named(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_')
}

/// The trigger the caret is at the end of, in `text` with the caret at byte `caret`.
pub fn trigger(text: &str, caret: usize) -> Option<Trigger> {
    let before = text.get(..caret)?;
    if text[caret..].chars().next().is_some_and(named) {
        return None;
    }
    let head = before.trim_end_matches(named).strip_suffix(';')?;
    if head.chars().next_back().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    Some(Trigger { start: head.len(), typed: before[head.len() + 1..].to_owned() })
}

/// The most snippets a trigger offers at once.
pub const MATCHES: usize = 3;

/// The snippets a trigger offers, in the person's order: those whose name starts with `typed`
/// (case-insensitively; every one for an empty `typed`), at most `MATCHES` of them, as indexes into `all`.
pub fn matches(all: &[Snippet], typed: &str) -> Vec<usize> {
    let typed = typed.to_lowercase();
    let mut out = Vec::new();
    for (i, s) in all.iter().enumerate() {
        if !typed.is_empty() && s.name.is_empty() {
            continue;
        }
        if s.name.to_lowercase().starts_with(&typed) {
            out.push(i);
            if out.len() == MATCHES {
                break;
            }
        }
    }
    out
}

/// The name a snippet's fill-ins use: the token's display name, else its address's part before
/// "@" as words.
fn recipient_name(to: Option<&str>) -> Option<String> {
    let token = to?.trim();
    if token.is_empty() {
        return None;
    }
    if let Some(name) = compose::display_name(token) {
        return Some(name);
    }
    let local = compose::address_of(token).split('@').next().unwrap_or_default();
    let words: Vec<String> = local.split(['.', '_', '-', '+']).filter(|w| !w.is_empty()).map(upper_first).collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// `word` with its first letter upper and the rest as written.
fn upper_first(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// A name's first word.
fn first_word(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or("")
}

/// The snippet's text with its fill-ins filled for a message to `to` (the first To token as the
/// composer keeps it: "Name <address>" or a bare address; None when there is none).
pub fn fill(text: &str, to: Option<&str>) -> String {
    let name = recipient_name(to);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut removed = false;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|i| i + open) else { break };
        let key = rest[open + 1..close].split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let filled = match (key.as_str(), name.as_deref()) {
            ("first name", Some(n)) => Some(first_word(n).to_owned()),
            ("name", Some(n)) => Some(n.to_owned()),
            ("first name" | "name", None) => None,
            _ => {
                out.push_str(&rest[..=close]);
                rest = &rest[close + 1..];
                continue;
            }
        };
        out.push_str(&rest[..open]);
        match filled {
            Some(f) => out.push_str(&f),
            None => {
                removed = true;
                // A fill-in with nothing to fill leaves no space before punctuation or a line's end,
                // and no comma it stood after is left stranded there either.
                if rest[close + 1..].chars().next().is_none_or(|c| c == '\n' || c.is_ascii_punctuation()) {
                    let end = out.trim_end_matches(' ').len();
                    out.truncate(end);
                    if out.ends_with(',') {
                        let end = out[..out.len() - 1].trim_end_matches(' ').len();
                        out.truncate(end);
                    }
                }
            }
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    // With no recipient, a fill-in at the start of the text leaves the space after it.
    if removed && out.starts_with(' ') {
        out = out.trim_start_matches(' ').to_owned();
    }
    out
}

/// The open message's offer now: its trigger and the snippets it matches (empty when none, or when
/// Escape put this trigger's list away). Reads `c.body` (caret = `c.body.focus` when there is no
/// selection; with a selection there is no trigger).
pub fn offer(c: &Composer, all: &[Snippet], pick: &Pick) -> Option<(Trigger, Vec<usize>)> {
    let (anchor, focus) = c.body.range();
    if anchor != focus {
        return None;
    }
    let t = trigger(&c.body.text, focus)?;
    if pick.hidden == Some(t.start) {
        return None;
    }
    let found = matches(all, &t.typed);
    (!found.is_empty()).then_some((t, found))
}

/// Put snippet `s` in the open message: in place of the trigger when there is one at the caret,
/// else at the caret (replacing a selection). Filled for the first To recipient, one step of the
/// message's undo, the caret after it; then `c.edited(Field::Body)`. Returns whether it changed.
pub fn insert(c: &mut Composer, s: &Snippet) -> bool {
    if c.draft.is_none() {
        return false;
    }
    let at = trigger(&c.body.text, c.body.focus);
    let (start, end) = at.as_ref().map_or_else(|| c.body.range(), |t| (t.start, c.body.focus));
    let filled = fill(&s.text, c.tokens(Field::To).first().map(String::as_str));
    // An empty fill still takes the trigger away (a snippet with a name and no text).
    if filled.is_empty() && at.is_none() {
        return false;
    }
    c.body.undo_group(|e| {
        e.set_selection(start, end);
        e.insert(&filled);
    });
    c.body.set_caret(start + filled.len());
    c.edited(Field::Body);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(name: &str) -> Snippet {
        Snippet { name: name.to_owned(), text: String::new() }
    }

    #[test]
    fn trigger_is_a_semicolon_at_the_start_of_a_word() {
        assert_eq!(trigger("Hi ;tha", 7), Some(Trigger { start: 3, typed: "tha".to_owned() }));
        assert_eq!(trigger(";", 1), Some(Trigger { start: 0, typed: String::new() }));
        assert_eq!(trigger("Hi ;", 4), Some(Trigger { start: 3, typed: String::new() }));
        assert_eq!(trigger("Hi ;a-b_2", 9), Some(Trigger { start: 3, typed: "a-b_2".to_owned() }));
        assert_eq!(trigger("Hi;tha", 6), None);
        assert_eq!(trigger("Hi ;tha x", 9), None);
        assert_eq!(trigger("Hi ;tha", 6), None);
        assert_eq!(trigger("Hi ;tha x", 7), Some(Trigger { start: 3, typed: "tha".to_owned() }));
    }

    #[test]
    fn matches_are_in_the_persons_order() {
        let all = [snippet("Thanks"), snippet("thanks again"), snippet("Intro"), snippet("Thanks a lot")];
        assert_eq!(matches(&all, "THA"), vec![0, 1, 3]);
        assert_eq!(matches(&all, ""), vec![0, 1, 2]);
        assert_eq!(matches(&all, "nope"), Vec::<usize>::new());
        let unnamed = [snippet(""), snippet("Hi")];
        assert_eq!(matches(&unnamed, ""), vec![0, 1]);
        assert_eq!(matches(&unnamed, "h"), vec![1]);
    }

    #[test]
    fn fill_uses_the_recipients_name() {
        let to = Some("Ana Ruiz <ana.ruiz@example.com>");
        assert_eq!(fill("Hi {first name},", to), "Hi Ana,");
        assert_eq!(fill("{ Name } said", to), "Ana Ruiz said");
        assert_eq!(fill("{ FIRST  NAME }", to), "Ana");
        assert_eq!(fill("{name}", Some("ana.ruiz@example.com")), "Ana Ruiz");
        assert_eq!(fill("{name}", Some("ana_ruiz+news@example.com")), "Ana Ruiz News");
        assert_eq!(fill("Hi {name}", Some("ana.ruiz@example.com")), "Hi Ana Ruiz");
    }

    #[test]
    fn fill_without_a_recipient_takes_the_fill_in_and_its_space() {
        assert_eq!(fill("Hi {first name},", None), "Hi,");
        assert_eq!(fill("Thanks {first name}!", None), "Thanks!");
        assert_eq!(fill("{first name} said", None), "said");
        assert_eq!(fill("Hi, {first name}", None), "Hi");
        assert_eq!(fill("Thanks, {first name}!", None), "Thanks!");
        assert_eq!(fill("Thanks for thinking of me, {first name}. I can't", None), "Thanks for thinking of me. I can't");
        assert_eq!(fill("{first name}", None), "");
        assert_eq!(fill("Hi {first name},", Some("")), "Hi,");
    }

    #[test]
    fn fill_leaves_other_braces_as_they_are() {
        assert_eq!(fill("Dear {someone}, {first name}", None), "Dear {someone}");
        assert_eq!(fill("Hi {someone}", Some("ana.ruiz@example.com")), "Hi {someone}");
        assert_eq!(fill("Hi {first name", None), "Hi {first name");
    }
}
