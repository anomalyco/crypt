//! A long conversation's gist: one quiet line under its byline, made here by plain rules from
//! what the page already holds, so it lands with the messages and moves nothing. Who's waiting on
//! whom and the latest ask, how many came since the person last read, and the dates and amounts
//! the new messages name. Short conversations, and ones with nothing to say, have none.

use inbox_api::{ReaderMessage, ReaderPage};
use inbox_core::know_text;
use rune::{El, text};
use rune_kit::Kit;

use crate::mail::Mail;
use crate::theme::{self, ty};

/// Conversations shorter than this read faster than a line about them.
const LONG: usize = 3;
/// Dates and amounts named, at most.
const FACTS: usize = 2;

/// A name as a person is called in passing: the first word of their name, else their address's
/// part before the @.
fn first_name(name: &str, address: Option<&str>) -> String {
    let n = name.trim().trim_matches('"');
    match n.split_whitespace().next() {
        Some(first) if !first.contains('@') => first.trim_end_matches(',').to_owned(),
        _ => address.or(Some(n)).map(|a| a.split('@').next().unwrap_or(a).to_owned()).unwrap_or_default(),
    }
}

/// How much of a message's text the rules read: its start, where the ask and the dates are.
const READ: usize = 4000;

/// A message's own words: the start of its text when it's here, else its preview.
fn own(m: &ReaderMessage) -> String {
    let text = m.header.text.as_deref().unwrap_or(&m.header.preview);
    let cut = text.char_indices().nth(READ).map_or(text.len(), |(i, _)| i);
    know_text::own_text(&text[..cut])
}

/// The gist of a conversation's page, or None when it's short or there's nothing worth a line.
pub fn of(mail: &Mail, page: &ReaderPage) -> Option<String> {
    let messages = &page.messages;
    if messages.len() < LONG || page.total < LONG {
        return None;
    }
    let newest = messages.last()?;
    let mut parts: Vec<String> = vec![];
    // Who's waiting on whom: the newest message asks something.
    let words = own(newest);
    if !newest.from_me {
        if let Some(ask) = know_text::last_ask(&words) {
            let who = first_name(&newest.header.from.name, newest.header.from.address.as_deref());
            parts.push(format!("{who} asks “{ask}”"));
        }
    } else if know_text::asks(&words)
        && let Some(to) = newest.header.to.iter().chain(&newest.header.cc).find(|p| p.address.as_deref().is_none_or(|a| !mail.is_mine(a)))
    {
        let who = first_name(&to.name, to.address.as_deref());
        parts.push(format!("Waiting on {who} since {}", mail.clock().list_date(newest.header.date)));
    }
    // What came since the person last read it (not when all of it is new), read as the reader
    // marks them New: unread now, or when this conversation opened.
    let new: Vec<&ReaderMessage> = messages.iter().filter(|m| mail.was_unread(m) && !m.from_me).collect();
    if new.len() >= 2 && new.len() < messages.len() {
        parts.insert(0, format!("{} new since you last read", new.len()));
    }
    // The dates and amounts the new messages name (the newest's when none is new).
    let from: Vec<&ReaderMessage> = if new.is_empty() { vec![newest] } else { new };
    let mut facts: Vec<String> = vec![];
    for m in from {
        for f in know_text::facts(&own(m)) {
            // Not one the subject or the ask already says.
            let said = |s: &str| s.to_lowercase().contains(&f.to_lowercase());
            if facts.len() < FACTS && !facts.iter().any(|x| x.eq_ignore_ascii_case(&f)) && !parts.iter().any(|p| said(p)) && !said(&page.title) {
                facts.push(f);
            }
        }
    }
    parts.extend(facts);
    (!parts.is_empty()).then(|| parts.join("  ·  "))
}

/// The gist's line, in the status line's type (Superhuman's, 12/16 at 600 in the quiet tone): one
/// line, the whole of it under the pointer.
pub fn line(k: &Kit, gist: String) -> El {
    let i = theme::ink(k.dark);
    text(gist.clone()).key("gist").font(ty::HEADING).color(i.faint).truncate().help(gist.clone()).role("note").label(gist.replace("  ·  ", ", "))
}
