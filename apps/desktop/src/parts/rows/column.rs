//! The default layout's rows. A list with room sets each conversation on one line: the unread
//! dot, who it's from (and how many messages), the subject and the start of the newest message,
//! its marks and its time. A list beside a conversation sets three: who and when, the subject,
//! and the start of the message. Unread shows twice: the dot and heavier type. Days part the
//! list under quiet headings.

use inbox_core::Density;
use inbox_api::Summary;
use rune::{El, col, el, icon, row, text};
use rune_kit::{Kit, glyphs};

use super::{RowLook, RowState, dot, snippet, thread_label};
use crate::host::Host;
use crate::icons;
use crate::mail::{Item, Mail};
use crate::parts::actions::hover_actions;
use crate::theme::{self, frame as f, ty, weight};

/// The time's column on every row, so nothing before it moves with the time's width ("9:48 AM"
/// against "10:06 PM").
const TIME: f32 = 68.0;
/// A row's words (sender, subject, the message's start): Superhuman's proportions in Crypt's
/// type, 13.5 on 18 in a 36 point row (its 12 or 13 on 16 in 36 px).
pub const ROW_TEXT: rune::TextStyle = rune::TextStyle::new(13.5, 400.0).lh(18.0);
/// The sender's weight: the row's strongest words, a step heavier while unread (the dot says it too).
pub const SENDER_READ: f32 = 560.0;
pub const SENDER_UNREAD: f32 = 650.0;
/// A day's heading: small, heavy and quiet, as Superhuman's (12 on 16 at 700, its faintest ink).
const HEADING_TEXT: rune::TextStyle = rune::TextStyle::new(12.5, 620.0).lh(16.0);
/// Which of the person's addresses a conversation came to, before its time.
const ARRIVED: f32 = 116.0;
/// Between a one-line row's sender and its subject.
const GAP: f32 = 24.0;
/// Between the subject and the message's start (Superhuman's 15 to 20).
const SNIPPET_GAP: f32 = 14.0;

/// How far density moves a measure: `by` less when compact, more when roomy.
fn step(d: Density, by: f32) -> f32 {
    match d {
        Density::Compact => -by,
        Density::Default => 0.0,
        Density::Roomy => by,
    }
}

/// A conversation's row: one line in 36 points, Superhuman's rhythm (32 compact, 42 roomy); on a
/// phone's width two (who and when, then the subject and the message's start) in 56 (52, 62).
pub fn row_height(d: Density, two: bool) -> f32 {
    let by = match d {
        Density::Compact => -4.0,
        Density::Default => 0.0,
        Density::Roomy => 6.0,
    };
    if two { 56.0 + by } else { 36.0 + by }
}

thread_local! {
    static KEYS_DRIVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The keys are moving the cursor: rows built now show no hover (fill or quick actions), so a
/// still pointer's row doesn't look like a second cursor.
pub fn set_keys_driving(on: bool) {
    KEYS_DRIVING.with(|k| k.set(on));
}

thread_local! {
    static JOINED: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
}

/// The row being built is picked and so is the row above it, or below it: their fills meet as one
/// band (square corners where they touch), not a stack of separate pills. The list sets it for
/// each row it builds and puts it back after.
pub fn set_joined(above: bool, below: bool) {
    JOINED.with(|j| j.set((above, below)));
}

/// The row's surface: inset from the pane's edges, a faint fill on the cursor's row, a step
/// quieter while the keys are in the conversation beside it.
fn frame(k: &Kit, height: f32, state: RowState, content: El) -> El {
    let i = theme::ink(k.dark);
// The row's words are its label (thread_label); its parts, and the hover-only Archive and
    // Star, aren't read again one by one (appearance 42). The keys and the menu do what they do.
    let mut inner = row().key("row").w_full().h(height).pl(f::pad()).pr(f::end() - f::inset()).radius(8.0).cursor(rune::Cursor::Pointer).child(content.a11y_hidden());
    // The fill is the cursor's alone; under the pointer the quick actions still show, once it
    // has moved since the keys did.
    if !KEYS_DRIVING.with(std::cell::Cell::get) {
        inner = inner.hover_group().hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT);
    }
    inner = match state {
        RowState::Rest => inner,
        RowState::Selected => inner.fill(i.hover),
        RowState::Focused => inner.fill(i.list_cursor),
    };
    let (above, below) = JOINED.with(std::cell::Cell::get);
    if state != RowState::Rest && (above || below) {
        let (top, bottom) = (if above { 0.0 } else { 8.0 }, if below { 0.0 } else { 8.0 });
        inner = inner.corners([top, top, bottom, bottom]);
    }
    // Slide the removed row before its space closes; joined selection corners stay on the inner row.
    // Whole rows: their room opens and closes on the list's own quick spring, not paced as
    // streaming text is (acceptance S4).
    col().w_full().px(f::inset()).child(inner).arrives_whole().transition(crate::shell::turn::row())
}

/// A conversation's message in its hold: the seconds it has left, as its notice and its card
/// count them, or "Undoing…" (N1); None once it's going ("Sending…").
pub fn hold_words<'a>(mail: &'a Mail, key: &inbox_api::Key) -> Option<&'a str> {
    mail.sending().iter().find(|s| s.thread.as_ref() == Some(key) && s.state == crate::mail::SendingState::Holding).and_then(|s| s.waiting.as_deref()).filter(|w| crate::words::is_sends_in(w) || *w == crate::words::UNDOING)
}

/// A conversation's quiet marks: a draft waiting, an attachment, starred. No account letter, as
/// Superhuman's rows have none: where several accounts are in view the sender's tooltip and the
/// row's label name it, and the reader does (acceptance O2). Returns None when empty so ~85% of
/// rows avoid an empty flexbox node.
fn marks<S: Host>(k: &Kit, mail: &Mail, t: &Summary) -> Option<El> {
    let sending = mail.sending_in(&t.key);
    let draft = sending.is_none() && (t.facts.draft || mail.has_draft(&t.key));
    // A fresh sign-in's own action while several are (parts/signin.rs), in its code's place.
    let glance = crate::parts::signin::row_action::<S>(k, mail, t).or_else(|| crate::parts::glance::row_mark(k, mail, t));
    let back_at = mail.back_at(&t.key);
    if sending.is_none() && !draft && back_at.is_none() && glance.is_none() && !t.facts.attachment && !t.facts.starred {
        return None;
    }
    let i = theme::ink(k.dark);
    let mut r = row().key("marks").gap(8.0).center_y().a11y_hidden();
    match sending {
        Some(crate::mail::SendingState::Holding) => r = r.child(text(hold_words(mail, &t.key).unwrap_or("Sending…").to_owned()).key("sending").font(weight(ty::META, 520.0)).color(i.muted)),
        Some(crate::mail::SendingState::Waiting) => r = r.child(text("Waiting to send").key("sending").font(weight(ty::META, 520.0)).color(i.muted).help("It goes when the account can be reached. Open Sent to edit it.")),
        Some(crate::mail::SendingState::Scheduled) => r = r.child(text(crate::words::SCHEDULED).key("sending").font(weight(ty::META, 520.0)).color(i.muted).help(crate::words::SCHEDULED_MARK_HELP)),
        Some(_) => r = r.child(text("Not sure it was sent").key("sending").font(weight(ty::META, 560.0)).color(k.c.danger.fg).help("Check again from Drafts.")),
        None if draft => r = r.child(crate::parts::compose::draft_word(k)),
        None => {}
    }
    // Waiting in Reminders: when it comes back, as short as a date, the whole time on hover.
    if let Some(at) = back_at {
        let clock = mail.clock();
        r = r.child(row().key("back-at").gap(4.0).center_y().help(crate::words::comes_back(&clock.when(at))).child(icon(&icons::CLOCK, 13.0).color(i.faint)).child(text(back_date(clock, at)).font(ty::META).color(i.muted)));
    }
    // A fresh sign-in code, or a smart card's glyph (parts/glance.rs).
    r = r.children(glance);
    if t.facts.attachment {
        r = r.child(icon(&icons::PAPERCLIP, 14.0).color(i.faint));
    }
    if t.facts.starred {
        r = r.child(icon(&glyphs::STAR_FILLED, 13.0).color(i.muted));
    }
    Some(r)
}

/// When a waiting reminder comes back, as short as a row's date: the time today, "Tomorrow", the
/// weekday within the week, the date after that.
pub fn back_date(clock: &inbox_core::time::LocalClock, at: i64) -> String {
    // Whole days apart, rounded across a clock change (a 23 or 25 hour day).
    match (clock.day_start(at, 0) - clock.day_start(clock.now_ms, 0) + 43_200_000).div_euclid(86_400_000) {
        ..=0 => clock.time(at),
        1 => crate::words::TOMORROW.to_owned(),
        2..=6 => clock.render("EEE", at),
        _ => clock.list_date(at),
    }
}

/// Its time: the clock today, the weekday this week, the date before that. Never bold: unread
/// shows in the dot and the sender's weight alone.
/// `headed`: the row sits under a day heading (a mailbox's list, not search's results).
fn time(k: &Kit, mail: &Mail, t: &Summary, headed: bool) -> El {
    let i = theme::ink(k.dark);
    let words = if headed { row_date(mail.clock(), t.facts.date) } else { mail.clock().list_date(t.facts.date) };
    // The message's start's tone, as Superhuman sets its time (its 50%).
    text(words).key("time").font(ty::META).color(i.faint).a11y_hidden()
}

/// A row's date under its day heading: the time under a heading that names one day (Today,
/// Yesterday), a weekday or a date only under one that spans several ("Earlier this week", a
/// month): never a column of the same "Wed" (appearance 83). The same calendar days as the
/// headings (day_start), so it holds across midnight and a clock change.
pub fn row_date(clock: &inbox_core::time::LocalClock, date: i64) -> String {
    thread_local! {
        static BOUNDS: std::cell::Cell<(i64, i32, inbox_core::time::Zone, u64, i64, i64)> =
            const { std::cell::Cell::new((i64::MIN, 0, inbox_core::time::Zone::System, u64::MAX, 0, 0)) };
    }
    let epoch = inbox_core::time::generation();
    let (yesterday, today) = BOUNDS.with(|c| {
        let (now, off, zone, g, y, t) = c.get();
        if now == clock.now_ms && off == clock.offset_s && zone == clock.zone && g == epoch {
            (y, t)
        } else {
            let y = clock.day_start(clock.now_ms, -1);
            let t = clock.day_start(clock.now_ms, 0);
            c.set((clock.now_ms, clock.offset_s, clock.zone, epoch, y, t));
            (y, t)
        }
    });
    if date >= yesterday && date < today { clock.time(date) } else { clock.list_date(date) }
}

/// Who it's from (the whole address on hover, and the account it's in where several are in
/// view), with how many messages it holds, or how many of them are new where more than one is.
fn sender(k: &Kit, t: &Summary, marks: Marks, sent: bool, account: Option<&str>) -> El {
    let i = theme::ink(k.dark);
    let n = t.facts.messages;
    // The name always: a search that matched only an address says it where the preview is.
    let (words, address) = if sent { super::sent_to(t) } else { super::who(t) };
    // Only the engine's ranges, where the row shows the string they're into: from: marks the
    // sender and nothing else, and an operator still being typed marks nothing (appearance 54).
    let spans = match marks.matches {
        Some(m) if words == t.facts.sender => ranged(k, &words, &m.sender, 0),
        Some(m) if words == t.participants => ranged(k, &words, &m.participants, 0),
        _ => Vec::new(),
    };
    let mut name = text(words).spans(spans).font(weight(ROW_TEXT, if t.facts.unread && !sent { SENDER_UNREAD } else { SENDER_READ })).color(i.text).truncate().shrink();
    let tip = match (address, account) {
        (Some(a), Some(acct)) => Some(format!("{a}, {}", crate::words::in_account(acct))),
        (a, None) => a,
        (None, Some(acct)) => Some(crate::words::in_account(acct)),
    };
    if let Some(tip) = tip {
        name = name.help(tip);
    }
    let count = if t.facts.unread_count > 1 && !sent {
        Some(text(format!("{} new", t.facts.unread_count)).font(weight(ty::META, 520.0)).color(i.muted))
    } else {
        (n > 1).then(|| text(n.to_string()).font(ty::META).color(i.faint))
    };
    match count {
        Some(c) => row().key("sender").gap(6.0).center_y().min_w(0.0).child(name).child(c),
        None => name.key("sender").min_w(0.0),
    }
}

/// The time's column: the time, and in its place under the pointer Done and Remind me. Nothing
/// else in the row moves or goes. Not under a finger, which couldn't see what it pressed.
fn time_column<S: Host>(k: &Kit, mail: &Mail, t: &Summary, headed: bool, state: RowState) -> El {
    let slot = row().key("meta").w(TIME).h_full().center_y().justify_end();
    let time = time(k, mail, t, headed);
    // While keyboard-driving, `frame()` omits `.hover_group()`, and for any non-cursor Rest row
    // (when not multi-picking), moving the pointer onto the row fires `Event::Hover` -> `point()`
    // which promotes `state` to Focused/Selected in the same frame; skipping the hidden 8-node
    // hover-action subtree on Rest rows cuts virtual-list Taffy layout cost roughly in half.
    if f::touch() || KEYS_DRIVING.with(std::cell::Cell::get) || (state == RowState::Rest && !mail.picking()) {
        return slot.child(time);
    }
    let (done, remind) = (mail.rights(&t.key).archive, !mail.picking() && mail.can_remind(&t.key));
    // A fresh sign-in code's row offers Copy code in Remind me's place (parts/glance.rs).
    // Not where the row already shows its sign-in's action (parts/signin.rs).
    let copy = crate::parts::glance::copy_quick::<S>(k, mail, t).filter(|_| !mail.signin_row_state(&t.key).1);
    let remind = remind && copy.is_none();
    // Contributed commands shown under the pointer (contributed.rs), before Done and Remind me.
    let more = crate::parts::agents::hover_buttons::<S>(k, mail, &t.key);
    if !(done || remind || copy.is_some() || more.is_some()) {
        return slot.child(time);
    }
    let quick = hover_actions::<S>(k, &Item::Thread(t.key.clone()), done, remind);
    let quick = match copy {
        Some(c) => row().center_y().child(c).child(quick),
        None => quick,
    };
    let quick = crate::parts::agents::beside(k, more, quick, state).pin(None, Some(0.0), Some(-6.0), Some(0.0)).group_opacity(0.0, 1.0);
    slot.child(time.group_opacity(1.0, 0.0)).child(quick)
}

/// Whether the rows keep a column for which of the person's addresses mail came to: with room
/// for it, where an account in view has several.
pub fn arrival_column(mail: &Mail) -> bool {
    if f::width() < 1000.0 {
        return false;
    }
    let several = |a: &inbox_api::Account| a.identities.len() > 1;
    match mail.directory().account_of(&mail.route().scope) {
        Some(a) => several(a),
        None => mail.directory().accounts.iter().any(several),
    }
}

/// The room a one-line row's subject and preview share, from the list's width as last laid out
/// (0: not known yet). The dot, sender, gaps, marks and time take the rest.
pub fn one_line_room(arrival: bool) -> f32 {
    let arrival = if arrival { ARRIVED + 12.0 } else { 0.0 };
    f::width() - f::text_x() - f::sender() - GAP - 16.0 - TIME - 12.0 - 48.0 - arrival - f::end()
}

/// Returns `true` only when `subject` is strictly bounded to be narrower than `need_room` pt
/// across platform UI fonts (SF Pro, Segoe UI, Inter); returns `false` to fall back to exact
/// `rune::text::measure` for long subjects or scripts outside the bounded set.
fn subject_clearly_fits(subject: &str, sz: f32, need_room: f32) -> bool {
    let mut upper = 0.0f32;
    for ch in subject.chars() {
        let w = match ch {
            ' ' | 'i' | 'l' | 'j' | 't' | 'f' | 'r' | 'I' | '.' | ',' | ':' | ';' | '!' | '\'' | '|' => sz * 0.55,
            'a'..='z' if !matches!(ch, 'm' | 'w') => sz * 0.78,
            c if c.is_ascii() => sz * 1.10,
            c if matches!(c as u32, 0x00A0..=0x024F | 0x2000..=0x2BFF | 0x3000..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x1F300..=0x1FAFF) => sz * 1.45,
            _ => return false,
        };
        upper += w;
        if upper > need_room {
            return false;
        }
    }
    true
}

pub fn thread_row<S: Host>(k: &Kit, mail: &Mail, t: &Summary, look: RowLook, state: RowState) -> El {
    thread_row_marked::<S>(k, mail, t, look, state, Marks::default())
}

/// Where a search result is marked: the engine's match ranges, per field.
#[derive(Clone, Copy, Default)]
pub struct Marks<'a> {
    pub matches: Option<&'a inbox_api::Matches>,
}

/// The engine's byte ranges into `text` (less `shift` bytes trimmed off its start) as quiet
/// tinted spans, any that don't fall on characters left out.
pub fn ranged(k: &Kit, text: &str, ranges: &[(usize, usize)], shift: usize) -> Vec<rune::Span> {
    let tint = k.alpha(theme::ink(k.dark).accent, if k.dark { 0.28 } else { 0.18 });
    ranges
        .iter()
        .filter_map(|&(s, e)| {
            let (s, e) = (s.checked_sub(shift)?, e.checked_sub(shift)?.min(text.len()));
            (s < e && text.is_char_boundary(s) && text.is_char_boundary(e)).then(|| rune::Span { bg: Some(tint), bg_pad: 1.0, ..rune::Span::new(s, e) })
        })
        .collect()
}


/// A picked row's check where its unread dot would be.
fn pick_or_dot(k: &Kit, picked: bool, unread: bool) -> El {
    if picked {
        let i = theme::ink(k.dark);
        return row().key("dot").w(f::dot()).min_w(f::dot()).h(20.0).center().a11y_hidden().child(rune::icon(&rune_kit::glyphs::CHECK_SMALL, 14.0).key("pick-check").color(i.accent).transition(rune::Transition::none()));
    }
    if !unread {
        return el().key("dot").w(f::dot()).min_w(f::dot()).h(20.0).a11y_hidden();
    }
    dot(k, true, [f::dot(), 20.0], 7.0)
}

/// Why a search result matched when nothing its row shows says so.
pub enum Unseen {
    /// Only in this address of someone who wrote in it: said where the preview is, the sender's
    /// name kept in its place (it flipped to the address and back as a search was typed).
    Address(String, Vec<(usize, usize)>),
    /// Only in the address of someone it went to: said where the preview is, the sender in place.
    To(String, Vec<(usize, usize)>),
    /// Only further in the message's text: the preview says so.
    Text,
}

/// A result whose engine ranges mark nothing the row shows, and whose words aren't in it
/// either: the address a word is in, else the message's text. When the engine gives address
/// and body ranges, they replace this guess here and only here.
fn unseen(t: &Summary, found: &Marks, sent: bool) -> Option<Unseen> {
    let _ = t;
    let m = found.matches?;
    if !(m.subject.is_empty() && m.sender.is_empty() && m.participants.is_empty() && m.preview.is_empty()) {
        return None;
    }
    // Why it matched, as the engine says (Matches.addresses and .body), not the app's guess.
    if let Some(a) = m.addresses.first() {
        return Some(if a.sender || sent { Unseen::Address(a.address.clone(), a.ranges.clone()) } else { Unseen::To(a.address.clone(), a.ranges.clone()) });
    }
    m.body.as_ref().map(|_| Unseen::Text)
}

/// A conversation's row with search's matched words marked.
pub fn thread_row_marked<S: Host>(k: &Kit, mail: &Mail, t: &Summary, look: RowLook, state: RowState, found: Marks) -> El {
    let i = theme::ink(k.dark);
    // Sent counts nothing as unread (W6).
    let unread = t.facts.unread && !mail.in_sent();
    let subject_font = ROW_TEXT;
    let subject = crate::words::subject(&t.facts.subject);
    let why = unseen(t, &found, mail.in_sent());
    // Matched further in the message: the engine's excerpt of it, with its words marked.
    let excerpt = match (&why, found.matches.and_then(|m| m.body.as_ref())) {
        (Some(Unseen::Text), Some(e)) => Some(e),
        _ => None,
    };
    let preview = match (excerpt, &why) {
        (Some(e), _) => e.text.clone(),
        (None, Some(Unseen::To(a, _))) => format!("To {a}"),
        (None, Some(Unseen::Address(a, _))) => a.clone(),
        _ => {
            let s = snippet(t);
            // A single truncated row line never displays more than ~140 chars even on wide screens;
            // capping unmarked previews avoids shaping hundreds of clipped glyphs per row.
            if found.matches.is_none() && s.len() > 140 {
                let mut end = 140;
                while end > 0 && !s.is_char_boundary(end) {
                    end -= 1;
                }
                s[..end].to_owned()
            } else {
                s.to_owned()
            }
        }
    };
    let (subject_marks, preview_marks) = match found.matches {
        Some(_) if matches!(why, Some(Unseen::To(..))) => {
            let Some(Unseen::To(_, ranges)) = &why else { unreachable!() };
            let after: Vec<(usize, usize)> = ranges.iter().map(|(s, e)| (s + 3, e + 3)).collect();
            (Vec::new(), ranged(k, &preview, &after, 0))
        }
        Some(_) if matches!(why, Some(Unseen::Address(..))) => {
            let Some(Unseen::Address(_, ranges)) = &why else { unreachable!() };
            (Vec::new(), ranged(k, &preview, ranges, 0))
        }
        Some(_) if excerpt.is_some() => (Vec::new(), excerpt.map(|e| ranged(k, &preview, &e.ranges, 0)).unwrap_or_default()),
        Some(m) => {
            // The row shows the preview trimmed; the ranges count from its untrimmed start.
            let shift = t.facts.preview.len() - t.facts.preview.trim_start().len();
            // The engine marks each field by the words that searched it (round 5): plain words
            // everywhere, from: only the sender, subject: only the subject. The app's own
            // filter by the plain words is gone.
            (ranged(k, &subject, &m.subject, 0), ranged(k, &preview, &m.preview, shift))
        }
        None => (Vec::new(), Vec::new()),
    };
    let height = row_height(look.density, look.narrow);
    let account = if look.marks { super::account_named(mail, t) } else { None };
    let content = if look.narrow {
        let top = row()
            .key("top")
            .w_full()
            .h(19.0)
            .gap(10.0)
            .center_y()
            .child(sender(k, t, found, mail.in_sent(), account.as_deref()).grow(1.0).shrink())
            .child(row().gap(10.0).center_y().children(marks::<S>(k, mail, t)).child(row().key("meta").w(TIME).justify_end().child(time(k, mail, t, found.matches.is_none()))));
        // Clipped, so a matched word's tint ends with the text it marks (2R4).
        let text_col = col()
            .key("text")
            .grow(1.0)
            .min_w(0.0)
            .clip_rounded(0.0)
            .gap(1.0)
            .child(top)
            .child(
                row()
                    .key("line")
                    .w_full()
                    .gap(SNIPPET_GAP)
                    .child(text(subject).key("subject").font(subject_font).color(i.text).spans(subject_marks).truncate().shrink())
                    .child(text(preview).key("snippet").font(subject_font).color(i.faint).spans(preview_marks).truncate_fade().grow(1.0).shrink().min_w(0.0)),
            );
        row().key("body").w_full().h_full().pt((height - 38.0) / 2.0).items_start().child(pick_or_dot(k, mail.is_picked(&t.key), unread)).child(text_col)
    } else {
        // The preview where it has room to say something: under about 120 pt beside the subject
        // it's left out rather than cut to a word ("Merg", "Th": appearance 61).
        let arrival = arrival_column(mail);
        let room = one_line_room(arrival);
        // Conservative upper bound avoids shaping `subject` twice (at 1x in view, then 2x in
        // layout) whenever it clearly leaves >= 120 pt for the preview across SF Pro / Segoe UI /
        // Inter; anything near the threshold or with unfamiliar scripts falls back to exact measure.
        let need_room = room - SNIPPET_GAP - 120.0;
        let preview_fits = if room <= 0.0 || subject.is_empty() {
            true
        } else if need_room <= 0.0 {
            false
        } else if subject_clearly_fits(&subject, subject_font.size, need_room) {
            true
        } else {
            let subject_w = rune::text::measure(&subject, &[], subject_font, None).0;
            room - subject_w - SNIPPET_GAP >= 120.0
        };
        let line = row()
            .key("line")
            .grow(1.0)
            .min_w(0.0)
            .clip_rounded(0.0)
            .gap(SNIPPET_GAP)
            .center_y()
            .child(text(subject).key("subject").font(subject_font).color(i.text).spans(subject_marks).truncate_fade().shrink())
            .children(preview_fits.then(|| text(preview).key("snippet").font(subject_font).color(i.faint).spans(preview_marks).truncate_fade().grow(1.0).shrink()));
        // One narrow column down the list, empty where it came to the account's own address.
        let arrived = arrival.then(|| {
            let words = crate::parts::rows::arrived_short(mail, t).map(|a| text(a).key("arrived-at").font(ty::META).color(i.faint).truncate().shrink().a11y_hidden());
            row().w(ARRIVED).min_w(ARRIVED).center_y().children(words)
        });
        let m_el = marks::<S>(k, mail, t);
        let time_el = time_column::<S>(k, mail, t, found.matches.is_none(), state);
        let end = if m_el.is_none() && arrived.is_none() {
            time_el.ml(16.0)
        } else {
            row().gap(12.0).ml(16.0).h_full().center_y().children(m_el).children(arrived).child(time_el)
        };
        row()
            .key("body")
            .w_full()
            .h_full()
            .center_y()
            .child(pick_or_dot(k, mail.is_picked(&t.key), unread))
            .child(sender(k, t, found, mail.in_sent(), account.as_deref()).w(f::sender()).min_w(f::sender()).mr(GAP))
            .child(line)
            .child(end)
    };
    frame(k, height, state, content).role("option").label(thread_label(mail, t, look.marks)).description(super::thread_description(t))
}

/// A stack (bundles are off in the default layout; kept for an older route): its name, how many
/// conversations it holds and who they're from.
pub fn stack_row(k: &Kit, s: &inbox_api::Stack, density: Density, state: RowState) -> El {
    let i = theme::ink(k.dark);
    let (name, unread, total) = (s.name, s.count.unread, s.count.total);
    let label = format!("{name}, {total} conversations, {unread} unread");
    let content = row()
        .key("body")
        .w_full()
        .h_full()
        .center_y()
        .child(dot(k, unread > 0, [f::dot(), 20.0], 7.0))
        .child(
            row()
                .key("name")
                .w(f::sender())
                .min_w(f::sender())
                .gap(6.0)
                .center_y()
                .child(text(name.to_owned()).font(weight(ROW_TEXT, if unread > 0 { SENDER_UNREAD } else { SENDER_READ })).color(i.text).truncate().shrink())
                .child(text(total.to_string()).font(ty::META).color(i.faint)),
        )
        .child(el().w(GAP))
        .child(text(s.senders.join(", ")).key("senders").font(ROW_TEXT).color(i.faint).truncate_fade().grow(1.0).shrink());
    frame(k, row_height(density, false), state, content).role("option").label(label)
}

/// The row that holds back the rest of a section ("21 more"), for an older route.
pub fn more_row(k: &Kit, hidden: usize, unread: usize, density: Density, state: RowState) -> El {
    let i = theme::ink(k.dark);
    let label = format!("{hidden} more {}, {unread} unread", if hidden == 1 { "conversation" } else { "conversations" });
    let content = row()
        .key("body")
        .w_full()
        .h_full()
        .gap(10.0)
        .center_y()
        .child(el().w(f::dot()))
        .child(text(format!("{hidden} more")).font(weight(ROW_TEXT, 520.0)).color(i.muted))
        .child(icon(&icons::CHEVRON_DOWN, 12.0).color(i.faint));
    frame(k, row_height(density, false), state, content).role("option").label(label)
}

/// A day's heading ("Today", "Earlier this week", "October"): quiet, on the rows' text edge,
/// with more air above than below so it belongs to what follows.
pub fn header_row(k: &Kit, label: &str, first: bool, density: Density) -> El {
    let i = theme::ink(k.dark);
    let top = if first { 2.0 } else { 22.0 + step(density, 4.0) };
    let heading = row()
        .h(28.0)
        .pl(f::text_x())
        .items_end()
        .pb(6.0)
        .role("heading")
        .label(label.to_owned())
        .child(text(label.to_owned()).font(HEADING_TEXT).color(i.faint).a11y_hidden());
    // Its key names the row under it, so mail landing above that row makes a new heading: gone the
    // frame it's replaced, never fading beside its replacement (a second "Today" for two frames).
    // One whose first row the person took out keeps its key (mail::List::kept_headings).
    col().w_full().h(top + 28.0).pt(top).child(heading).arrives_whole().transition(rune::Transition::none())
}

/// What an emptied list shows: that it's empty, or where its first sync stands.
pub fn empty_row(k: &Kit, note: Option<&str>) -> El {
    let i = theme::ink(k.dark);
    let line = row().h(46.0).pl(f::text_x()).center_y().child(text(note.unwrap_or("No conversations").to_owned()).font(ROW_TEXT).color(i.muted).role("status"));
    col().w_full().pt(16.0).child(line)
}
