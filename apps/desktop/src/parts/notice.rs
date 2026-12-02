//! The notice: a bar at the foot of the pane it's about, on the left, saying in a
//! sentence what happened or what's wrong, with at most one thing to do (Undo, Next, Allow
//! changes, Try again, Sign in again) as a word and, when others wait behind it, how many. It is
//! Superhuman's toast, measured (spec-gaps 4.1): 48 tall, 32 above the window's foot, the
//! toast fill and shadow at Crypt's 4 pt radius, its sentence starting on the list's text edge. Its kind is a small glyph
//! in its colour hanging left of the sentence, where the list's unread dots stand (no coloured
//! edge: Ryan's standing rule against edge bars overrides Superhuman's 3 px one). It comes at once and, as its time runs out, fades over the
//! last part of it (at most 2 s); the pointer over it or the keys on its button hold it, fully
//! back in 0.2 s. It floats over the list and moves nothing: the list keeps room at its foot
//! (`LIST_ROOM`) whether a notice is up or not. The rule for which shows when is Mail::present.
//!
//! On the left, not where the pointer last was at the right: the row under the pointer shows its
//! own buttons (Done, Remind me, an agent's) at its right end, and the scroll bar runs down the
//! right edge, so a notice there would cover them. At the left it covers a row's dot and sender,
//! which hold nothing to press; it ends `RESERVE` short of the pane's right edge so it never
//! reaches those buttons.

use std::time::Duration;

use crate::mail::{Event, Mail, Notice, NoticeKind, UndoRef};
use rune::{El, Spring, SpringPair, Transition, Tween, Tx, col, icon, row, text};
use rune_kit::Kit;

use crate::host::Host;
use crate::icons;
use crate::parts::keycap;
use crate::theme::{self, frame as f, ty};

/// The bar's height (Superhuman's toast: 48).
pub const HEIGHT: f32 = 48.0;
/// How far it stands from the window's foot (Superhuman's toast stack: bottom 32).
const FOOT: f32 = 32.0;
/// The widest its words go before an ellipsis (Superhuman's toast text: max 500).
const SAID_MAX: f32 = 500.0;
/// The kind's glyph before the sentence, and the room between them (Ryan's correction, in place of
/// Superhuman's coloured edge).
const GLYPH: f32 = 12.0;
const GLYPH_GAP: f32 = 10.0;
/// The close glyph (Superhuman's 10 x 10), and its room from the bar's right edge (margin 8).
const CLOSE: f32 = 10.0;
const CLOSE_END: f32 = 8.0;
/// The longest its fade at the end takes (Superhuman's `.Notification-animate-out`: 2 s), and
/// the share of a short notice's time it takes instead.
const FADE: f64 = 2.0;
const FADE_SHARE: f64 = 0.25;
/// How fast a fading notice comes fully back under the pointer (Superhuman: 0.2 s).
const RESTORE: Duration = Duration::from_millis(200);
/// What it leaves at the pane's right: the room a row's buttons under the pointer take at its
/// end (an agent's, Copy code, Done, Remind me) and the scroll bar beside them.
const RESERVE: f32 = 210.0;
/// The keys of the layer and of the button the keys go to (F6).
pub const LAYER: &str = "notice-layer";

/// Room the list and the attachment browser keep at their foot, always, so their last row can be
/// scrolled clear of a notice and a notice coming or going moves nothing: its foot, its height
/// and 8 clear.
pub const LIST_ROOM: f32 = FOOT + HEIGHT + 8.0;

/// How far it stands from the window's foot (clear of a phone's home indicator).
fn foot() -> f32 {
    FOOT.max(f::safe()[2] + 8.0)
}

/// Where a notice's top stands from the window's foot: what the coach's bar clears while one is
/// up.
pub fn top() -> f32 {
    foot() + HEIGHT
}

/// Room either side of its sentence (Superhuman's 0 1.75rem).
fn said_pad() -> f32 {
    1.75 * f::rem()
}

/// Room either side of its action's word (Superhuman's 0 1rem).
fn action_pad() -> f32 {
    f::rem()
}

/// The close button's width: the glyph, CLOSE_END from the bar's right edge, as much before it.
fn close_w() -> f32 {
    CLOSE + 2.0 * CLOSE_END
}

/// From the bar's left edge to its sentence: Superhuman's 1.75rem, or the glyph, its gap and a
/// rem before them where that is more.
fn lead() -> f32 {
    said_pad().max(f::rem() + GLYPH + GLYPH_GAP)
}

/// Its left edge in its pane: where its sentence, `lead` in, starts on the list's text edge.
fn left() -> f32 {
    (f::text_x() - lead()).max(0.0)
}

/// The room the reader and the composer leave at their foot while a notice is up.
pub fn room(mail: &Mail) -> f32 {
    match mail.notice() {
        Notice::Shown { .. } => LIST_ROOM - 8.0,
        _ => 0.0,
    }
}

/// The widest the notice goes in its pane (`region`: left edge and width): the pane less where it
/// leaves room beside a row's buttons, the whole pane less its margins under a finger (no
/// buttons show under the pointer there).
pub fn sheet_width(region: (f32, f32)) -> f32 {
    let room = region.1 - 2.0 * left();
    let room = if f::touch() { room } else { (region.1 - left() - RESERVE).max(room.min(240.0)) };
    room.max(160.0)
}

/// Its button's words, and whether a key goes beside them (for its width).
fn button_words(undo: &UndoRef, what: &str) -> Option<(&'static str, bool)> {
    match undo {
        UndoRef::Pending(_) | UndoRef::Ready(_) | UndoRef::Send(_) | UndoRef::Discard | UndoRef::DiscardQuiet | UndoRef::Removal | UndoRef::Label(_) | UndoRef::Split(_) => Some(("Undo", true)),
        UndoRef::GoOn(_) => Some(("Next", false)),
        UndoRef::Allow(_) if what == crate::words::NO_ARCHIVE_FOLDER || what == crate::words::NO_TRASH_FOLDER => Some((crate::words::CHOOSE_FOLDER, false)),
        UndoRef::Allow(_) => Some((crate::words::ALLOW_CHANGES, false)),
        UndoRef::Retry(_) => Some(("Try again", false)),
        UndoRef::SignIn(_) => Some(("Sign in again", false)),
        UndoRef::None | UndoRef::Elsewhere { .. } => None,
    }
}

/// The sentence's type, and the width it's given: a hold's countdown ("Sends in 8 s") in tabular
/// figures and as wide as its widest count, so the notice keeps one width from 10 to 1 and Undo
/// stays under the pointer (N2); any other sentence as wide as its words.
fn said_room(what: &str) -> (rune::TextStyle, f32) {
    let font = ty::TOAST;
    if !crate::words::is_sends_in(what) {
        return (font, rune::text::measure(what, &[], font, None).0);
    }
    let font = rune::TextStyle { features: "'tnum' 1", ..font };
    let widest = crate::words::sends_in(crate::compose::HOLD_SECS.ceil() as u64);
    (font, rune::text::measure(&widest, &[], font, None).0.max(rune::text::measure(what, &[], font, None).0))
}

/// The waiting count's type: the sentence's, in tabular figures.
const COUNT: rune::TextStyle = rune::TextStyle { features: "'tnum' 1", ..ty::TOAST };

/// Between the sentence, its subject and the waiting count.
fn gap() -> f32 {
    0.5 * f::rem()
}

/// The waiting count's width beside the sentence (its gap included), none when none wait.
fn count_w(waiting: usize) -> f32 {
    if waiting == 0 { 0.0 } else { gap() + rune::text::measure(&format!("+{waiting}"), &[], COUNT, None).0.ceil() }
}

/// The action's width: its word in its padding, and its key beside it.
fn action_w(button: Option<(&str, bool)>) -> f32 {
    button.map_or(0.0, |(words, key)| {
        let word = rune::text::measure(words, &[], ty::TOAST_ACTION, None).0.ceil();
        let cap = if key && !f::touch() { 8.0 + (rune::text::measure("Z", &[], ty::KEY, None).0.ceil() + 10.0).max(18.0) } else { 0.0 };
        2.0 * action_pad() + word + cap
    })
}

/// What the notice takes besides its words: the glyph and padding before them, the padding after,
/// the action and the close glyph.
fn frame_w(button: Option<(&str, bool)>) -> f32 {
    lead() + said_pad() + action_w(button) + close_w()
}

/// Whether the subject goes beside the sentence in a notice `room` wide (one squeezed to a letter
/// or two reads as broken: under 80 points it's left out).
fn keeps_subject(room: f32, what: &str, waiting: usize, button: Option<(&str, bool)>) -> bool {
    let said = said_room(what).1;
    (room - frame_w(button) - count_w(waiting)).min(SAID_MAX) - said - gap() >= 80.0
}

/// The notice's width: what its words, subject, count, action and close glyph take, within the
/// pane's room (`sheet_width`), its words at most SAID_MAX: as wide as its words, as Superhuman's
/// toast, so it covers as little of the rows under it as it can.
pub fn width_for(mail: &Mail, region: (f32, f32)) -> f32 {
    let room = sheet_width(region);
    let Notice::Shown { text: what, subject, undo, .. } = mail.notice() else { return room };
    let waiting = mail.notices_waiting();
    let button = button_words(undo, what);
    let said = said_room(what).1.ceil();
    let subject = subject.as_deref().filter(|_| keeps_subject(room, what, waiting, button)).map_or(0.0, |s| gap() + rune::text::measure(s, &[], ty::TOAST, None).0.ceil());
    let content = frame_w(button) + (said + subject).min(SAID_MAX) + count_w(waiting);
    content.ceil().min(room)
}

/// The notice's opacity as its time runs: whole until the last part of it, then to nothing,
/// linearly, over FADE_SHARE of its whole time and never longer than FADE. `left`: the share of its
/// time it has left; `secs`: the seconds that is. Held (the pointer over it, the keys on its
/// button), it comes fully back in RESTORE and stands; going on again, it starts whole (a hold
/// late in its time never jumps back to faded). Over 1 is drawn as 1.
pub fn timer(left: f32, secs: f64, held: bool) -> Tween<f32> {
    let secs = secs.max(0.01);
    let whole = if left > 0.0 { secs / f64::from(left) } else { secs };
    let fade = (whole * FADE_SHARE).clamp(0.01, FADE);
    if held {
        Tween::linear((secs / fade).min(1.0) as f32, 1.0, RESTORE)
    } else {
        Tween::linear((secs / fade).max(1.0) as f32, 0.0, Duration::from_secs_f64(secs))
    }
}

/// The notice's colour by kind, its glyph's: a problem (what didn't happen, an account
/// that needs the person), a message sent or held, something done or marked, or news.
fn tone(k: &Kit, kind: NoticeKind) -> rune::Color {
    let i = theme::ink(k.dark);
    match kind {
        NoticeKind::Failed | NoticeKind::Trouble => i.toast_problem,
        NoticeKind::Sent => i.toast_sent,
        NoticeKind::Archived | NoticeKind::Marked | NoticeKind::Starred => i.toast_done,
        _ => i.toast_info,
    }
}

/// The key of the notice's button, if it has one: where F6 takes the keys.
pub fn action_key(mail: &Mail) -> Option<&'static str> {
    if mail.notice_covered() {
        return None;
    }
    let Notice::Shown { undo, .. } = mail.notice() else { return None };
    match undo {
        UndoRef::Pending(_) | UndoRef::Ready(_) | UndoRef::Send(_) | UndoRef::Discard | UndoRef::DiscardQuiet | UndoRef::Removal | UndoRef::Label(_) | UndoRef::Split(_) => Some("undo"),
        UndoRef::GoOn(_) => Some("go-on"),
        UndoRef::Allow(_) => Some("allow-changes"),
        UndoRef::Retry(_) => Some("notice-retry"),
        UndoRef::SignIn(_) => Some("notice-sign-in"),
        UndoRef::None | UndoRef::Elsewhere { .. } => None,
    }
}

/// The notice's one action: its word as written, a key beside it where it
/// has one, the bar's full height to press, what it does. `problem`: in the problem's colour.
fn button<S: Host>(k: &Kit, key: &'static str, words: &str, keycap: Option<&str>, problem: bool, press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    // The link's blue at AA on the toast fill (toast_info: #54ACDC is 3.5:1 on #464B53).
    let ink = if problem { i.danger } else { i.toast_info };
    let b = row()
        .key(key)
        .role("button")
        .label(words.to_owned())
        .h_full()
        .px(action_pad())
        .gap(8.0)
        .center_y()
        .focusable(true)
        .focus_ring(2.0, -2.0, i.bar)
        .cursor(rune::Cursor::Pointer)
        .child(text(words.to_owned()).font(ty::TOAST_ACTION).color(ink).a11y_hidden())
        .children(keycap.filter(|_| !f::touch()).map(|c| keycap::chip(k, c)))
        .on_press_tx(press);
    if let Some(c) = keycap { b.shortcut_hint(c.to_owned()) } else { b }
}

/// The close glyph at the bar's end: the glyph tone, brighter under the pointer; it takes the
/// notice down as Esc does.
fn close<S: Host>(k: &Kit) -> El {
    let i = theme::ink(k.dark);
    row()
        .key("notice-close")
        .role("button")
        .label("Close")
        .w(close_w())
        .h_full()
        .center()
        .focusable(true)
        .focus_ring(2.0, -2.0, i.bar)
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(icon(&icons::CLOSE, CLOSE).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
        .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::DismissNotice, tx))
}

/// The notice layer. `entering`: a notice just came where none was up; it's drawn from the next
/// frame (an archive settles the list; the composer's changes are instant). `fade`: its opacity
/// as its time runs (`timer`); none for one saying something under way.
pub fn notice<S: Host>(k: &Kit, mail: &Mail, fade: Option<&Tween<f32>>, region: (f32, f32), entering: bool) -> Option<El> {
    let (x, w) = region;
    let layer = col().key(LAYER).role("region").label("Notifications").absolute(x, 0.0).w(w).h_full().justify_end().items_start().pl(left()).pb(foot());
    // Under a sheet or the drawer it isn't drawn over their words (it waits: Mail::present).
    if mail.notice_covered() || entering {
        return Some(layer);
    }
    let Notice::Shown { kind, text: what, subject, undo, .. } = mail.notice() else { return Some(layer) };
    let (kind, what) = (*kind, what.clone());
    let i = theme::ink(k.dark);
    let glyph = match kind {
        NoticeKind::Archived => &icons::ARCHIVE,
        NoticeKind::Deleted => &icons::TRASH,
        NoticeKind::Reminded => &icons::CLOCK,
        NoticeKind::Moved => &rune_kit::glyphs::FOLDER,
        NoticeKind::Labeled => &icons::TAG,
        NoticeKind::Failed => &icons::CLOSE,
        NoticeKind::Sent => &icons::ENVELOPE,
        NoticeKind::Undone => &icons::REPLY,
        NoticeKind::Elsewhere => &icons::ARCHIVE,
        NoticeKind::Starred => &rune_kit::glyphs::STAR,
        NoticeKind::Marked => &icons::ENVELOPE_OPEN,
        NoticeKind::Info => &icons::TRAY,
        NoticeKind::Trouble => &icons::RETRY,
    };
    let room = sheet_width(region);
    let width = width_for(mail, region);
    let subject = subject.clone();
    // Others waiting behind it: how many, quietly (said with it, not as news of its own).
    let waiting = mail.notices_waiting();
    let more = match waiting {
        0 => String::new(),
        1 => ", 1 more after it".to_owned(),
        n => format!(", {n} more after it"),
    };
    let label = match &subject {
        Some(s) => format!("{what}: {s}{more}"),
        None => format!("{what}{more}"),
    };
    // A subject squeezed to a letter or two reads as broken ("Reminder set for 8:00 AM Saturday
    // Lu"): where the sentence and the action leave it under 80 points, the sentence is said alone
    // (the subject stays in what VoiceOver reads).
    let words_of = button_words(undo, &what);
    let subject = subject.filter(|_| keeps_subject(room, &what, waiting, words_of));
    // One line: a long sentence (a server's reason, an account's trouble) ends in an ellipsis,
    // the whole of it in its tooltip and in what VoiceOver reads; with a subject, the subject is
    // cut at its end instead.
    let (said_font, said_w) = said_room(&what);
    let said_room_left = (width - frame_w(words_of) - count_w(waiting)).min(SAID_MAX);
    let mut what_el = text(what.clone()).font(said_font).color(i.muted).truncate().shrink().min_w(0.0).a11y_hidden();
    if said_w.ceil() > said_room_left {
        what_el = what_el.help(what.clone());
    }
    // A countdown keeps its room as its count drops, so the subject beside it stays put too.
    let counting = crate::words::is_sends_in(&what);
    if subject.is_some() && counting {
        what_el = what_el.min_w(said_w.ceil());
    }
    // The rule: Undo only while what it describes can still be taken back (its UndoRef says so,
    // a late notice's op included: Mail::show_late_notice_about).
    let problem = matches!(kind, NoticeKind::Failed | NoticeKind::Trouble);
    let action = match undo {
        UndoRef::Pending(_) | UndoRef::Ready(_) | UndoRef::Send(_) | UndoRef::Discard | UndoRef::DiscardQuiet | UndoRef::Removal | UndoRef::Label(_) | UndoRef::Split(_) => {
            Some(button::<S>(k, "undo", "Undo", Some("Z"), problem, |s: &mut S, tx: &mut Tx| s.send(Event::Undo, tx)))
        }
        // The open conversation left the mailbox elsewhere: go on to the next one.
        UndoRef::GoOn(next) => {
            let next = next.clone();
            Some(button::<S>(k, "go-on", "Next", None, problem, move |s: &mut S, tx: &mut Tx| {
                s.send(Event::DismissNotice, tx);
                s.send(Event::Activate(next.clone()), tx);
            }))
        }
        UndoRef::Allow(account) => {
            // No Archive folder known yet: its action chooses one (the same step).
            let words = if what == crate::words::NO_ARCHIVE_FOLDER || what == crate::words::NO_TRASH_FOLDER { crate::words::CHOOSE_FOLDER } else { crate::words::ALLOW_CHANGES };
            let account = account.clone();
            Some(button::<S>(k, "allow-changes", words, None, problem, move |s: &mut S, tx: &mut Tx| s.send(Event::AllowChanges(account.clone()), tx)))
        }
        // A problem that lasts: its account's own action, as its line has it (the line keeps it
        // after the notice goes).
        UndoRef::Retry(account) => {
            let account = account.clone();
            Some(button::<S>(k, "notice-retry", "Try again", None, problem, move |s: &mut S, tx: &mut Tx| {
                s.send(Event::DismissNotice, tx);
                s.account(crate::accounts::Action::Sync(account.clone()), tx);
            }))
        }
        UndoRef::SignIn(account) => {
            let account = account.clone();
            Some(button::<S>(k, "notice-sign-in", "Sign in again", None, problem, move |s: &mut S, tx: &mut Tx| {
                s.send(Event::DismissNotice, tx);
                s.account(crate::accounts::Action::SignInAgain(account.clone()), tx);
            }))
        }
        UndoRef::None | UndoRef::Elsewhere { .. } => None,
    };
    // On the toast fill quiet words take `dim` (`faint` misses AA there).
    let count = (waiting > 0).then(|| text(format!("+{waiting}")).key("notice-count").font(COUNT).color(i.dim).help(if waiting == 1 { "1 more after this one".to_owned() } else { format!("{waiting} more after this one") }).a11y_hidden());
    let mut said = row().gap(gap()).center_y().grow(1.0).shrink().min_w(0.0).child(what_el);
    if let Some(s) = subject {
        said = said.child(text(s).font(ty::TOAST).color(i.dim).truncate_fade().grow(1.0).shrink().min_w(0.0).a11y_hidden());
    }
    said = said.children(count);
    // The kind's glyph hangs left of the sentence, which starts on the list's text edge.
    let words = row()
        .h_full()
        .pl(lead() - GLYPH - GLYPH_GAP)
        .pr(said_pad())
        .gap(GLYPH_GAP)
        .center_y()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(icon(glyph, GLYPH).color(tone(k, kind)).a11y_hidden())
        .child(said);
    let mut sheet = row()
        .key("notice")
        .role("status")
        .label(label)
        .w(width)
        .h(HEIGHT)
        .center_y()
        .radius(theme::radius::CARD)
        .fill(i.toast)
        // In at once; out on a fade where it stands (as its time runs out it has faded already:
        // `timer`), a fade alone with Reduce Motion. One notice taking another's place changes
        // in a frame, words never fading through words.
        .transition(Transition::opacity().springs(SpringPair::new(Spring::NONE, Spring::new(0.5, 0.0))))
        .instant_changes()
        .on_hover_change(|s: &mut S, inside: bool, tx: &mut Tx| s.send(Event::NoticeHover(inside), tx))
        .on_key(|s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            if ev.key == rune::Key::Escape {
                s.send(Event::DismissNotice, tx);
                return true;
            }
            false
        })
        .child(words)
        .children(action)
        .child(close::<S>(k));
    if let Some(t) = fade {
        sheet = sheet.live_opacity(t);
    }
    Some(layer.child(theme::shadow::apply(sheet, theme::shadow::toast())))
}
