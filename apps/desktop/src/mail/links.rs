//! A message's links, to copy or open by hand: the context menu on a link (right-click, or the
//! Menu key with the keys on it) and the command menu's Copy link / Open link for the link under
//! the pointer or with the keys, or Copy link… to pick one of the message's links. What's copied
//! is where the link really goes, as the reader's foot shows it and a click opens it: a known
//! redirector's link at the address it names (`trackers::unwrap`), nothing else changed.

use inbox_core::{Group, Hotkey};
use rune::{PopupItem, PopupMenu};

use super::{Command, Effect, Effects, Event, Mail, NoticeKind, UndoRef};

/// What the command menu's links rows do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Put this address on the clipboard; the notice says "Link copied" (`what`: "Link",
    /// "Address", "Text").
    Copy(String, &'static str),
    /// Open the link as a click on it would (the address as the message wrote it): a link whose
    /// words name another address asks first.
    Open(String),
}

/// One of the message's links: where it goes (`destination`), as written, and its words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub href: String,
    pub words: String,
}

impl Link {
    /// Where it really goes: a known redirector's link at the address it names.
    pub fn destination(&self) -> String {
        destination(&self.href)
    }
}

/// The links the app saw when the command menu opened (`Mail::set_links`).
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// Under the pointer, or with the keys.
    pub at: Option<Link>,
    /// The reader's message's, each address once.
    pub all: Vec<Link>,
}

/// "Copy link…": the words before the command field while picking one of the message's links.
pub const PICK_VERB: &str = "Copy link: ";
pub const COPY_LINK: &str = "Copy link";
pub const OPEN_LINK: &str = "Open link";

/// Where `href` really goes: a known redirector's link at the address it names.
pub fn destination(href: &str) -> String {
    super::trackers::unwrap(href).unwrap_or_else(|| href.to_owned())
}

/// A link's host as the reader's foot names it (an address for mail), or the address itself.
pub fn host(href: &str) -> String {
    inbox_html::check_link("", href).map_or_else(|| href.to_owned(), |c| c.host)
}

/// The words of a link worth copying: none when they are the address itself, or the reader's
/// own name for a link with no words ("Link to example.com", "Image link").
fn own_words<'a>(words: &'a str, href: &str) -> Option<&'a str> {
    let w = words.trim();
    let bare = |u: &str| u.trim_end_matches('/').to_ascii_lowercase();
    let unnamed = w == "Image link" || w.strip_prefix("Link to ").is_some_and(|h| href.contains(h));
    (!w.is_empty() && !unnamed && bare(w) != bare(href) && bare(w) != bare(href.strip_prefix("mailto:").unwrap_or(href))).then_some(w)
}

/// The context menu for a link (`href` as written, with its words) and, with text selected, Copy:
/// as Mail's. None when there's nothing to offer.
pub fn menu(href: Option<&str>, words: &str, selection: bool) -> Option<PopupMenu> {
    let mut menu = PopupMenu::new();
    let mut any = false;
    if let Some(href) = href {
        let to = destination(href);
        if to.to_ascii_lowercase().starts_with("mailto:") {
            menu = menu.item(PopupItem::new("open", "New Message")).item(PopupItem::new("copy-address", "Copy Address"));
        } else {
            let opens = inbox_html::link_opens(href) != inbox_html::LinkOpen::Never;
            menu = menu.item(PopupItem::new("open", "Open Link").enabled(opens)).item(PopupItem::new("copy-link", "Copy Link"));
        }
        if own_words(words, &to).is_some() {
            menu = menu.item(PopupItem::new("copy-text", "Copy Link Text"));
        }
        any = true;
    }
    if selection {
        if any {
            menu = menu.separator();
        }
        menu = menu.item(PopupItem::new("copy", "Copy"));
        any = true;
    }
    any.then_some(menu)
}

/// What a pick in `menu` does to the link: the event to send (None for Copy, which the caller
/// does with the selection, and for a dismissed menu).
pub fn picked(id: &str, href: &str, words: &str) -> Option<Event> {
    let to = destination(href);
    Some(Event::Link(match id {
        "open" => Act::Open(href.to_owned()),
        "copy-link" => Act::Copy(to, "Link"),
        "copy-address" => Act::Copy(address(&to), "Address"),
        "copy-text" => Act::Copy(own_words(words, &to)?.to_owned(), "Text"),
        _ => return None,
    }))
}

/// A mail link's address, without "mailto:" and what follows "?".
fn address(href: &str) -> String {
    let rest = href.get(7..).unwrap_or("");
    rest.split('?').next().unwrap_or("").to_owned()
}

/// The words a link is listed by in Copy link…: its own words, else its host.
fn label(l: &Link) -> String {
    let to = l.destination();
    let host = host(&to);
    match own_words(&l.words, &to) {
        Some(w) => {
            let w: String = if w.chars().count() > 60 { format!("{}…", w.chars().take(59).collect::<String>().trim_end()) } else { w.to_owned() };
            format!("{w} · {host}")
        }
        None => host,
    }
}

/// The command menu's link rows, first in the conversation's: Copy link and Open link for the
/// link at hand, else Copy link… while the message has any.
pub(super) fn commands(s: &Mail, out: &mut Vec<Command>) {
    if s.reader().page.is_none() || !matches!(s.selection(), super::Selection::Reading { .. }) {
        return;
    }
    let here = &s.links;
    match &here.at {
        Some(l) => {
            let to = l.destination();
            let host = host(&to);
            out.push(row(format!("{COPY_LINK} · {host}"), Event::Link(Act::Copy(to, "Link"))));
            out.push(row(format!("{OPEN_LINK} · {host}"), Event::Link(Act::Open(l.href.clone()))));
        }
        None if !here.all.is_empty() => out.push(row(format!("{COPY_LINK}…"), Event::CommandsWith(PICK_VERB.to_owned()))),
        None => {}
    }
}

fn row(label: String, event: Event) -> Command {
    const NONE: &[Hotkey] = &[];
    Command { group: Group::Conversation, label, event, keys: NONE, chord: None, checked: None }
}

/// Copy link…: the message's links whose words or host hold every word typed after the verb.
pub(super) fn matches(s: &Mail, query: &str) -> Option<Vec<Command>> {
    let rest = query.strip_prefix(PICK_VERB)?;
    let words: Vec<String> = rest.split_whitespace().map(str::to_lowercase).collect();
    Some(
        s.links
            .all
            .iter()
            .map(|l| (label(l), l))
            .filter(|(label, l)| {
                let hay = format!("{label} {}", l.destination()).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .map(|(label, l)| row(label, Event::Link(Act::Copy(l.destination(), "Link"))))
            .collect(),
    )
}

/// The reader's keyed message's links, each address once, in reading order: its formatted text's
/// as laid out, else its plain text's. The reader's own controls ("Show all N lines") aren't.
pub fn gather(html: &crate::html::Html, mail: &Mail) -> Vec<Link> {
    let Some(id) = mail.reader_keyed() else { return Vec::new() };
    let mut out: Vec<Link> = Vec::new();
    let mut add = |href: String, words: String| {
        let to = destination(&href);
        if href.starts_with(super::machine::show_code()) || super::machine::reader_own(&href) || out.iter().any(|l| l.destination() == to) {
            return;
        }
        out.push(Link { href, words });
    };
    match html.view(id).filter(|_| !mail.is_plain(id)) {
        Some(v) => {
            for n in v.accessible().iter().filter(|n| matches!(n.role, inbox_html::A11yRole::Link)) {
                if let Some(u) = &n.url {
                    add(u.clone(), n.text.clone());
                }
            }
        }
        None => {
            let text = mail.reader().page.as_ref().and_then(|p| p.messages.iter().find(|m| m.header.id == id)).and_then(|m| m.header.text.clone()).unwrap_or_default();
            let linked = super::quote::linkify(&text, &[]);
            for (r, u) in linked.links {
                let words = linked.text.get(r).unwrap_or("").to_owned();
                add(u, words);
            }
        }
    }
    out
}

/// What the command menu offers as it opens: the link under the pointer or with the keys (`at`,
/// an address as the foot has it), and the reader's message's links.
pub fn here(html: &crate::html::Html, mail: &Mail, at: Option<&str>) -> Here {
    let all = gather(html, mail);
    // The one written in the message (the foot holds a redirector's link unwrapped), else as given.
    let at = at.map(|a| all.iter().find(|l| l.href == a || l.destination() == a).cloned().unwrap_or_else(|| Link { href: a.to_owned(), words: String::new() }));
    Here { at, all }
}

impl Mail {
    /// The link at hand and the reader's message's links, as the app saw them as the command
    /// menu opened.
    pub fn set_links(&mut self, here: Here) {
        self.links = here;
    }

    pub(super) fn link_step(&mut self, act: Act, now: f64) -> Effects {
        let mut fx = Effects::new();
        match act {
            Act::Copy(text, what) => {
                fx.push(Effect::Copy(text));
                self.show_notice(NoticeKind::Info, format!("{what} copied"), None, UndoRef::None, now, &mut fx);
            }
            Act::Open(href) => fx.push(Effect::OpenMessageLink(href)),
        }
        fx
    }
}
