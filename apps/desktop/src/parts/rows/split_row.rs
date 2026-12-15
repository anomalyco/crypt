//! Split view's rows (shell/split.rs): two lines a conversation in the list's column. Who it's
//! from and when on the first, with its quiet marks between; the subject and the start of the
//! newest message on the second, on one line that fades at the column's edge. Unread is the dot
//! and the sender's weight, as on the full-width list. The row whose conversation reads beside
//! the list keeps a fill of its own (`Ink::selection`), a clear step past the cursor's, so the
//! pointer and the keys can be on another row without losing which one is open.
//!
//! The row is the tray's own (Detent × Strata): the measures are the frame's (`theme::frame`),
//! its corners concentric with the tray's (`theme::depth::row`), the row under the hand lifted
//! a hair (`theme::craft::lift`), a picked one latched flat, the type the list's own
//! (`column::ROW_TEXT`, `theme::ty`) and every colour the theme's (`theme::ink`).

use inbox_api::Summary;
use inbox_core::Density;
use rune::{El, col, row, text};
use rune_kit::Kit;

use super::column::{self, ROW_TEXT, SENDER_READ, SENDER_UNREAD};
use super::{RowLook, RowState, dot, snippet, thread_label};
use crate::host::Host;
use crate::mail::Mail;
use crate::theme::{self, frame as f, ty, weight};

/// A row's two lines, and the air between them.
const LINE: f32 = 19.0;
const LINES_GAP: f32 = 1.0;
/// How far the row's fill stands in from its pitch, top and bottom.
const FILL_INSET: f32 = 2.0;
/// The most of a preview a row's one line can show.
const PREVIEW_CHARS: usize = 120;

/// A row's height: 56 points (52 compact, 62 roomy), the two-line row's on a phone's width.
pub fn row_height(d: Density) -> f32 {
    column::row_height(d, true)
}

/// The row's surface, as the full-width list's rows have theirs (column.rs `frame`): the row
/// under the hand lifted a hair off the tray, a picked one latched flat into it, nothing at
/// rest. The conversation beside the list keeps the clearest step of ink (`Ink::selection`),
/// flat while the hand is on another row and lifted with it while it's on this one.
fn surface(k: &Kit, inner: El, state: RowState, beside: bool) -> El {
    let i = theme::ink(k.dark);
    match (beside, state) {
        (true, RowState::Focused) => theme::craft::lift(inner, k.dark, i.selection),
        (true, _) => inner.fill(i.selection),
        (false, RowState::Focused) => theme::craft::lift(inner, k.dark, i.list_cursor),
        (false, RowState::Selected) => inner.fill(i.selected),
        (false, RowState::Rest) => inner,
    }
}

/// The unread dot's column, or a pick's check in its place.
fn lead(k: &Kit, picked: bool, unread: bool) -> El {
    if picked {
        let i = theme::ink(k.dark);
        return row().key("dot").w(f::dot()).min_w(f::dot()).h(LINE).center().a11y_hidden().child(rune::icon(&rune_kit::glyphs::CHECK_SMALL, 14.0).key("pick-check").color(i.accent).transition(rune::Transition::none()));
    }
    dot(k, unread, [f::dot(), LINE], 7.0)
}

/// A sender's name's width at the unread weight, kept by name: one shaping a name, not one a
/// row a frame.
fn name_room(words: &str) -> f32 {
    thread_local! {
        static ROOMS: std::cell::RefCell<std::collections::HashMap<String, f32>> = std::cell::RefCell::new(std::collections::HashMap::new());
    }
    ROOMS.with_borrow_mut(|rooms| {
        if let Some(w) = rooms.get(words) {
            return *w;
        }
        let w = rune::text::measure(words, &[], weight(ROW_TEXT, SENDER_UNREAD), None).0.ceil();
        if rooms.len() > 2048 {
            rooms.clear();
        }
        rooms.insert(words.to_owned(), w);
        w
    })
}

/// Who it's from, and how many messages it holds (or how many of them are new).
fn sender(k: &Kit, t: &Summary, sent: bool) -> El {
    let i = theme::ink(k.dark);
    let (words, address) = if sent { super::sent_to(t) } else { super::who(t) };
    let unread = t.facts.unread && !sent;
    // The name's room is its width at the unread weight, read or not: the list stays on screen
    // while its conversation is read beside it, and the count after the name mustn't step
    // sideways as the weight eases between read and unread.
    let room = if sent { None } else { Some(name_room(&words)) };
    let mut name = text(words).key("sender-name").font(weight(ROW_TEXT, if unread { SENDER_UNREAD } else { SENDER_READ })).color(i.text).truncate().shrink().min_w(0.0);
    if let Some(a) = address {
        name = name.help(a);
    }
    // (The name's own box is the room's too, so nothing about it changes but its weight.)
    let name = match room {
        Some(w) => name.w(w),
        None => name,
    };
    let n = t.facts.messages;
    let count = if t.facts.unread_count > 1 && !sent {
        Some(text(format!("{} new", t.facts.unread_count)).font(weight(ty::META, 520.0)).color(i.muted))
    } else {
        (n > 1).then(|| text(n.to_string()).font(ty::META).color(i.faint))
    };
    row().key("sender").gap(6.0).center_y().min_w(0.0).grow(1.0).shrink().child(name).children(count).children(super::filing_reason(k, t))
}

/// A conversation's row in Split view. `beside`: its conversation is the one the reader shows.
pub fn thread_row<S: Host>(k: &Kit, mail: &Mail, t: &Summary, look: RowLook, state: RowState, beside: bool) -> El {
    let i = theme::ink(k.dark);
    let sent = mail.in_sent();
    // Sent counts nothing as unread (W6).
    let unread = t.facts.unread && !sent;
    let subject = column::clean_preview(&crate::words::subject(&t.facts.subject)).into_owned();
    let preview = {
        let s = snippet(t);
        let mut end = s.len().min(PREVIEW_CHARS);
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        column::clean_preview(&s[..end]).into_owned()
    };
    let height = row_height(look.density);
    // Its account's word where several are in view, its marks, then when: all of them quiet,
    // none kept room for on a row without them.
    let word = column::account_word(mail, t, look.marks).map(|w| text(w).key("account-word").font(ty::META).color(i.muted).a11y_hidden());
    let when = text(column::row_date(mail.clock(), t.facts.date)).key("time").font(ty::META).color(i.faint).a11y_hidden();
    let end = row().key("meta").gap(8.0).center_y().children(word).children(column::marks::<S>(k, mail, t)).child(when);
    let top = row().key("top").w_full().h(LINE).gap(10.0).center_y().child(sender(k, t, sent)).child(end);
    let line = row()
        .key("line")
        .w_full()
        .h(LINE)
        .gap(8.0)
        .center_y()
        .child(text(subject).key("subject").font(ROW_TEXT).color(if unread { i.text } else { i.body }).truncate().shrink().min_w(0.0))
        .child(text(preview).key("snippet").font(ROW_TEXT).color(i.faint).truncate_fade().grow(1.0).shrink().min_w(0.0));
    // Clipped, so nothing in a line reaches past the column's edge.
    let words = col().key("text").grow(1.0).min_w(0.0).clip_rounded(0.0).gap(LINES_GAP).child(top).child(line);
    let inner_h = height - 2.0 * FILL_INSET;
    let content = row().key("body").w_full().h_full().pt(((inner_h - 2.0 * LINE - LINES_GAP) / 2.0).floor()).items_start().child(lead(k, mail.is_picked(&t.key), unread)).child(words);
    let inner = row().key("row").w_full().h(inner_h).pl(f::pad()).pr(f::end() - f::inset()).radius(theme::depth::row()).cursor(rune::Cursor::Pointer).child(content.a11y_hidden());
    let inner = surface(k, inner, state, beside);
    // A row that leaves slides out as the full-width list's do, then its room closes.
    col()
        .w_full()
        .px(f::inset())
        .py(FILL_INSET)
        .child(inner)
        .arrives_whole()
        .transition(crate::shell::turn::row())
        .role("option")
        .label(thread_label(mail, t, look.marks))
        .description(super::thread_description(t))
}

/// A repeated-sender group row in Split view's two-line list column.
pub fn feed_group_row(k: &Kit, mail: &Mail, g: &crate::mail::feed_groups::SenderGroup, look: RowLook, state: RowState) -> El {
    let i = theme::ink(k.dark);
    let unread = g.unread > 0;
    let height = row_height(look.density);
    let when = mail.clock().list_date(g.newest_ms);
    let chevron = if g.expanded { &crate::icons::CHEVRON_DOWN } else { &crate::icons::CHEVRON_RIGHT };
    let sender = row()
        .key("sender")
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .grow(1.0)
        .shrink()
        .child(text(g.name.clone()).font(weight(ROW_TEXT, if unread { SENDER_UNREAD } else { SENDER_READ })).color(i.text).truncate().shrink().min_w(0.0))
        .child(text(g.total.to_string()).font(ty::META).color(if g.expanded { i.muted } else { i.faint }))
        .child(rune::icon(chevron, 12.0).color(if g.expanded { i.text } else { i.muted }));
    let top = row()
        .key("top")
        .w_full()
        .h(LINE)
        .gap(10.0)
        .center_y()
        .child(sender)
        .child(text(when.clone()).key("time").font(ty::META).color(i.faint).a11y_hidden());
    let sub = if g.expanded {
        if g.unread == g.total {
            format!("{} unread", g.unread)
        } else if g.unread > 0 {
            format!("{} unread · {} total", g.unread, g.total)
        } else {
            format!("{} read", g.total)
        }
    } else {
        g.latest_subject.clone()
    };
    let line = row()
        .key("line")
        .w_full()
        .h(LINE)
        .center_y()
        .child(text(sub).key("subject").font(ROW_TEXT).color(if g.expanded { i.faint } else if unread { i.text } else { i.body }).truncate_fade().grow(1.0).shrink().min_w(0.0));
    let words = col().key("text").grow(1.0).min_w(0.0).clip_rounded(0.0).gap(LINES_GAP).child(top).child(line);
    let inner_h = height - 2.0 * FILL_INSET;
    let content = row().key("body").w_full().h_full().pt(((inner_h - 2.0 * LINE - LINES_GAP) / 2.0).floor()).items_start().child(dot(k, unread, [f::dot(), LINE], 7.0)).child(words);
    let inner = row().key("row").w_full().h(inner_h).pl(f::pad()).pr(f::end() - f::inset()).radius(theme::depth::row()).cursor(rune::Cursor::Pointer).child(content.a11y_hidden());
    let inner = surface(k, inner, state, false);
    let state_word = if g.expanded { "expanded" } else { "collapsed" };
    let label = format!("{}, {} conversations, {} unread, {state_word}, newest {}, {when}", g.name, g.total, g.unread, g.latest_subject);
    col().w_full().px(f::inset()).py(FILL_INSET).child(inner).arrives_whole().transition(rune::Transition::none()).role("option").label(label)
}
