//! Sign-in mail where the person is looking (mail/signin.rs finds it). One fresh sign-in is a
//! strip over the list, on every tab, with its one action; several are a strip that counts them
//! and names the newest, while each one's row shows its own action on the tab that holds it.
//! The keys reach them anywhere outside the composer: ⇧⌘C copies the newest code, ⇧⌘O opens the
//! newest link, and ⌘K lists every one. Used, put away or past its time, it goes.
//!
//! Set like the list it sits in: a 36 pt line on the list's edges, its words on the rows' text
//! edge, the card's fill at radius 4 with no edge (Superhuman's notice card); its actions are
//! words in the link colour, each followed by its keycaps; no glyphs.

use inbox_api::Summary;
use inbox_core::Hotkey;
use inbox_core::signin as words;
use rune::{El, TextStyle, Tx, icon, row, text};
use rune_kit::{Kit, glyphs};

use crate::app::App;
use crate::host::Host;
use crate::mail::signin::{Found, Kind, SignIn, when_words};
use crate::mail::smart::Act;
use crate::mail::{Event, Mail};
use crate::parts::keycap;
use crate::theme::{self, frame as f, ty};

/// A code in the strip's and the rows' 12/16 at 600: figures of one width, a little apart.
const CODE: TextStyle = ty::UI_MEDIUM.features("'tnum' 1").tracking(0.3);
/// The strip's line (36, as a list row).
const LINE: f32 = 36.0;
/// Between an action's word and its keycaps, and between two keycaps (spec-gaps §4.2: 5).
const KEY_GAP: f32 = 5.0;
/// Between the strip's actions (the composer's word actions: 22).
const ACTION_GAP: f32 = 22.0;

/// A key chord as the menu shows it: "⇧⌘C".
fn caps(h: &Hotkey) -> String {
    crate::keys::keycaps(h).join(if crate::keys::mac() { "" } else { " " })
}

/// A code spoken one character at a time: "7 0 5 2 1 8".
fn spoken(code: &str) -> String {
    code.chars().filter(|c| *c != '-').map(String::from).collect::<Vec<_>>().join(" ")
}

/// What the sign-in is called on one line: "Sign in to Harbor", "Kestrel Bank".
fn title(s: &SignIn) -> String {
    match s.kind {
        Kind::Link => format!("Sign in to {}", s.service),
        _ => s.service.clone(),
    }
}

/// Its quiet line: "harbor.example · expires in 14 min", "Device code · expires in 8 min".
fn detail(mail: &Mail, f: &Found) -> String {
    detail_parts(mail, f).join(" · ")
}

/// The quiet line's parts, for the eye (joined by dots) and the ear (by commas).
fn detail_parts(mail: &Mail, f: &Found) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    match f.sign.kind {
        Kind::Device => parts.push("Device code".to_owned()),
        Kind::Link => parts.extend(f.sign.link.as_deref().and_then(words::host).map(str::to_owned)),
        Kind::Code => {}
    }
    parts.push(when_words(&f.sign, f.date_ms, mail.clock().now_ms));
    parts
}

/// What it's called to a screen reader: "Kestrel Bank, sign-in code 7 0 5 2 1 8, expires in 6
/// min".
pub fn spoken_label(mail: &Mail, f: &Found) -> String {
    let what = match (&f.sign.code, f.sign.kind) {
        (Some(c), Kind::Device) => format!("device code {}", spoken(c)),
        (Some(c), _) => format!("sign-in code {}", spoken(c)),
        (None, _) => "sign-in link".to_owned(),
    };
    format!("{}, {what}, {}", title(&f.sign), detail_parts(mail, f).join(", "))
}

/// An action: its word in the link colour, 12/16 at 600, then its keys as keycaps (none under a
/// finger); no fill, no edge.
fn button<S: Host>(k: &Kit, key: &str, words: &str, spoken: String, keys: Option<&Hotkey>, event: Event) -> El {
    let i = theme::ink(k.dark);
    let help = match keys {
        Some(h) => format!("{spoken} ({})", caps(h)),
        None => spoken.clone(),
    };
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(spoken)
        .help(help)
        .h(24.0)
        .gap(KEY_GAP)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .cursor(rune::Cursor::Pointer)
        .child(text(words.to_owned()).font(ty::UI_MEDIUM).color(i.link).a11y_hidden());
    if let Some(h) = keys.filter(|_| !f::touch()) {
        b = b.child(row().gap(KEY_GAP).center_y().children(crate::keys::keycaps(h).iter().map(|c| keycap::chip(k, c))).a11y_hidden());
    }
    k.interactive(b.on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(event.clone(), tx)))
}

fn copy_event(f: &Found) -> Option<Event> {
    f.sign.code.clone().map(|c| Event::Glance(Act::CopyCode(f.key.clone(), c)))
}

fn open_event(f: &Found) -> Event {
    Event::Glance(Act::SignIn(f.key.clone(), f.sign.link.clone()))
}

/// The newest sign-in's actions: Copy code, Open link (or its email, where the engine found no
/// link), a device code's page. The first carries the key that reaches it from anywhere: the
/// newest is the newest code and the newest link both.
fn actions<S: Host>(k: &Kit, f: &Found) -> Vec<El> {
    let who = &f.sign.service;
    let mut out = Vec::new();
    if let Some(ev) = copy_event(f) {
        out.push(button::<S>(k, "signin-copy", "Copy code", format!("Copy {who}'s code"), Some(&crate::mail::commands::SIGNIN_COPY[0]), ev));
    }
    match (f.sign.kind, &f.sign.link) {
        (Kind::Link, Some(_)) => out.push(button::<S>(k, "signin-open", "Open link", format!("Open {who}'s sign-in link in the browser"), Some(&crate::mail::commands::SIGNIN_OPEN[0]), open_event(f))),
        (Kind::Link, None) => out.push(button::<S>(k, "signin-open", "Open email", format!("Open {who}'s sign-in email"), Some(&crate::mail::commands::SIGNIN_OPEN[0]), open_event(f))),
        (Kind::Device, Some(_)) => out.push(button::<S>(k, "signin-page", "Open page", format!("Open {who}'s device page in the browser"), None, open_event(f))),
        _ => {}
    }
    out
}

/// A sign-in in the side pane's Needs you (shell/aside.rs): its first line ("Harbor · sign-in
/// link", "Kestrel Bank · code 705 218"), its second (the sender's domain and when it expires),
/// what's said for it, and what pressing it does: the strip's own first action (copy the code,
/// else open the link, or its email).
pub fn pane_item(mail: &Mail, f: &Found) -> (String, String, String, Event) {
    let what = match (&f.sign.code, f.sign.kind) {
        (Some(c), Kind::Device) => format!("device code {}", words::shown(c)),
        (Some(c), _) => format!("code {}", words::shown(c)),
        (None, Kind::Device) => "device page".to_owned(),
        (None, _) => "sign-in link".to_owned(),
    };
    let domain = mail
        .summary(&f.key)
        .and_then(|s| s.facts.sender_address.as_deref().and_then(|a| a.rsplit_once('@')).map(|(_, d)| d.to_ascii_lowercase()))
        .or_else(|| f.sign.link.as_deref().and_then(words::host).map(str::to_owned));
    let second = domain.into_iter().chain([when_words(&f.sign, f.date_ms, mail.clock().now_ms)]).collect::<Vec<_>>().join(" · ");
    (format!("{} · {what}", f.sign.service), second, spoken_label(mail, f), copy_event(f).unwrap_or_else(|| open_event(f)))
}

/// Over the list, on every tab: the newest fresh sign-in with its action, and how many there are
/// when there's more than one. Not while picking, searching or browsing files, nor while the side
/// pane lists them (Needs you).
pub fn strip(s: &App, k: &Kit) -> Option<El> {
    let mail = &s.mail;
    if mail.picking() || mail.finder().is_some() || mail.browse_place().is_some() || crate::shell::aside::lists_signins(s) {
        return None;
    }
    let all = mail.signins();
    let f = all.first()?;
    let i = theme::ink(k.dark);
    let many = all.len() > 1;
    // The card's fill on the list's edges (6 in), its words on the rows' text edge, its last on
    // theirs: a 36 pt line as a row.
    let mut line = row()
        .key("signin-strip-line")
        .w_full()
        .h(LINE)
        .pl(f::text_x() - f::inset())
        .pr(f::end() - f::inset() - (28.0 - 12.0) / 2.0)
        .gap(10.0)
        .center_y()
        .radius(theme::radius::CARD)
        .fill(i.card);
    if many {
        line = line.child(
            row()
                .key("signin-count")
                .gap(6.0)
                .center_y()
                .a11y_hidden()
                .child(text(format!("{} sign-ins", all.len())).font(ty::UI_MEDIUM).color(i.text))
                .child(text("· newest:").font(ty::UI).color(i.faint)),
        );
    }
    line = line.child(text(title(&f.sign)).key("signin-title").font(if many { ty::UI } else { ty::UI_MEDIUM }).color(i.text).truncate().shrink().min_w(0.0).a11y_hidden());
    if let Some(code) = &f.sign.code {
        line = line.child(text(words::shown(code)).key("signin-code").font(CODE).color(i.text).a11y_hidden());
    }
    line = line.child(text(detail(mail, f)).key("signin-detail").font(ty::UI).color(i.faint).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden());
    line = line.child(row().key("signin-actions").gap(ACTION_GAP).center_y().children(actions::<App>(k, f)));
    let keys: Vec<inbox_api::Key> = all.iter().map(|f| f.key.clone()).collect();
    let (put_away, label) = if many {
        ("Put these sign-ins away".to_owned(), format!("{} sign-ins. Newest: {}", all.len(), spoken_label(mail, f)))
    } else {
        ("Put this sign-in away".to_owned(), format!("Sign-in: {}", spoken_label(mail, f)))
    };
    line = line.child(close(k, put_away, keys));
    Some(row().key("signin-strip").role("region").label(label).w_full().px(f::inset()).pb(8.0).child(line).transition(rune::Transition::none()))
}

/// Puts the strip's sign-ins away: their mail stays where it is.
fn close(k: &Kit, label: String, keys: Vec<inbox_api::Key>) -> El {
    let i = theme::ink(k.dark);
    let ev = Event::Glance(Act::PutAway(keys));
    k.interactive(
        row()
            .key("signin-close")
            .role("button")
            .label(label.clone())
            .help(label)
            .size(28.0, 28.0)
            .center()
            .radius(28.0 / 2.0)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover_group()
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .child(icon(&glyphs::CLOSE, 12.0).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(ev.clone(), tx)),
    )
}

/// A row's own action while two or more sign-ins are fresh: "705 218 Copy", "Open link".
pub fn row_action<S: Host>(k: &Kit, mail: &Mail, t: &Summary) -> Option<El> {
    let f = mail.signin_of_row(&t.key)?;
    let i = theme::ink(k.dark);
    let (parts, ev, label): (Vec<El>, Event, String) = match &f.sign.code {
        Some(code) => (vec![text(words::shown(code)).font(CODE).color(i.text), text("Copy").font(ty::UI).color(i.name)], copy_event(&f)?, format!("Copy {}'s code", f.sign.service)),
        None => {
            let words = if f.sign.link.is_some() { "Open link" } else { "Open email" };
            (vec![text(words).font(ty::UI_MEDIUM).color(i.text)], open_event(&f), format!("{words}: {}", title(&f.sign)))
        }
    };
    Some(k.interactive(
        row()
            .key("signin-row")
            .role("button")
            .label(label.clone())
            .help(label)
            // A smart card in the list: 12/16 on the chip's fill at radius 4, no edge.
            .h(20.0)
            .px(6.0)
            .gap(6.0)
            .center_y()
            .radius(theme::radius::CARD)
            .fill(i.chip)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .children(parts)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(ev.clone(), tx)),
    ))
}

