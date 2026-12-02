//! The composer's view: one writing area for a reply, reply all, forward or new message, drawn
//! as a message card (640 + 4rem, the card fill, radius 4, the card shadow; no bar: the caret is
//! the sign the keys are in it). At the foot of a conversation the reply box grows
//! into it; a new message gets a page of its own under a title row. Recipients are words in the
//! line (an incomplete address on the danger fill), completed from people seen in conversations;
//! Cc and Bcc wait until asked for; the subject is a field for new messages and forwards and a
//! quiet line for replies; the quoted original folds behind one "…". Under a divider, Send and
//! the other actions are words, the rest 12 pt glyphs at the right. Messages on their way show
//! at the conversation's end as the person's own: held, sent, or not sure, with what to do.

use rune::{El, Key as RKey, KeyEvent, LiveRegion, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::compose::{Composer, Field, Mode, Outgoing, SendState, address_of, valid};

use crate::host::Host;
use crate::layout::ReaderLook;
use crate::mail::{Event, Mail};
use crate::icons;
use crate::parts::keycap;
use crate::theme::{self, measured, ty, weight};

/// The body's field key, which takes focus when the composer opens.
pub const BODY_KEY: &str = "compose-body";
/// The writing area with its buttons, scrolled into sight as it opens.
pub const AREA_KEY: &str = "composer";
/// The new message's page scroll.
pub const SCROLL_KEY: &str = "compose-scroll";
/// An empty mark at the composer's very end (under Send).
pub const END_KEY: &str = "compose-end";
/// The caret's place (`theme::frame::caret`).
pub const CARET_KEY: &str = "compose-caret";
/// The fields' labels' column: Superhuman's `padding-left 50` (spec-gaps 5.2).
const LABEL_W: f32 = 50.0;
/// A header row's line: 4 above the 14/20 field type and 1 under it (spec-gaps 5.2, the label's
/// and the input's `padding 4 0 1`).
const ROW: f32 = 25.0;
/// Between header rows (spec-gaps 5.2: `margin-bottom 4`).
const ROW_GAP: f32 = 4.0;
/// The header block's pull towards the card's top: its `margin -12` with `padding 4`, so the
/// first row's box starts 4 inside the card (spec-gaps 5.2).
const HEADER_PULL: f32 = 8.0;
/// A recipient's padding: 4 / 16 / 1 / 6 (spec-gaps 5.2); the 16 holds its remove glyph.
const CHIP_PAD: [f32; 4] = [4.0, 16.0, 1.0, 6.0];
/// A recipient's fill and its remove glyph under the pointer: Superhuman's tail slides in over
/// 25 ms linear (spec-gaps 5.2).
const CHIP_MOTION: rune::Anim = rune::Anim::new(rune::Curve::tween(0.025, rune::Easing::LINEAR));
/// The corner controls' padding (Cc Bcc, From): 4 / 8 / 7 (spec-gaps 5.2).
const CORNER_PAD: [f32; 3] = [4.0, 8.0, 7.0];
/// Between the rows and the subject (spec-gaps 5.2: `padding-top 14`).
const SUBJECT_TOP: f32 = 14.0;
/// The message under the header: 20 (a reply: 0 under its one line, 12 under its rows), at least
/// 48 tall (a reply's 32) (spec-gaps 5.3).
const BODY_TOP: f32 = 20.0;
const BODY_TOP_REPLY: f32 = 12.0;
const BODY_MIN: f32 = 48.0;
const BODY_MIN_REPLY: f32 = 32.0;
/// The divider 16 under the message; the action row 20 under it and 16 over the card's foot
/// (spec-gaps 5.4).
const DIVIDER_TOP: f32 = 16.0;
const ACTIONS_TOP: f32 = 20.0;
const ACTIONS_FOOT: f32 = 16.0;
/// A word action's hit padding (`padding 10; margin -10`) and the 22 between two (spec-gaps 5.4).
const HIT: f32 = 10.0;
const WORDS_APART: f32 = 22.0;
/// The icon actions: 12 pt glyphs 30 apart, a 2 x 14 bar 20 from its neighbours between groups
/// (spec-gaps 5.4).
const GLYPH: f32 = 12.0;
const GLYPHS_APART: f32 = 30.0;
const GROUP_BAR: [f32; 2] = [2.0, 14.0];
const GROUP_GAP: f32 = 20.0;
/// The keys' underline under a word or glyph action: 2 pt in `bar`, the accent.
const UNDERLINE: f32 = 2.0;
/// The message card's padding over and under its content (spec 2.3; the reader's own are private
/// to `parts/thread.rs`); its sides come from the reader's card slot.
const CARD_TOP: f32 = 12.0;
const CARD_FOOT: f32 = 4.0;
/// The quoted text's "…": a 24 pt target, as the reader's (spec 2.3).
const QUOTE_TARGET: f32 = 24.0;
/// The drop zone: the page's colour at 80% over the card, a 2 pt dashed edge (spec-gaps 5.6).
const DROP_COVER: f32 = 0.8;
const DROP_EDGE: f32 = 2.0;
const DROP_DASH: [f32; 2] = [6.0, 4.0];
/// A reply's card: at least 162 tall (spec-gaps 5.1); it's 16 under the message it answers by
/// that message's own gap.
const REPLY_MIN: f32 = 162.0;
/// Below this height (the pane's, in the view's points, so a larger text size counts) the
/// composer is short (73): its header rows are tighter, From sits on To's line, its files
/// are one line beside Send, so at least four lines of the message show above the foot.
const SHORT_H: f32 = 500.0;

/// Whether the window is too short for the composer's full header (73), as last laid out. The
/// view reads the layout; key handlers (outside the view) read what the view last saw.
pub fn short() -> bool {
    use std::sync::atomic::Ordering;
    match rune::memo::layout_size("reader-pane") {
        Some([_, h]) if h > 0.0 => {
            let short = h < SHORT_H;
            SHORT_SEEN.store(short, Ordering::Relaxed);
            short
        }
        _ => SHORT_SEEN.load(Ordering::Relaxed),
    }
}

static SHORT_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn row_h() -> f32 {
    ROW
}

/// Under a full page's Send.
const FOOT: f32 = 12.0;
/// [`FOOT`], clear of a phone's home indicator.
fn foot() -> f32 {
    FOOT + theme::frame::safe()[2]
}

/// The height a full page's card has, under its title row to the page's foot.
fn page_room(mail: &Mail) -> f32 {
    (theme::frame::body() - foot() - crate::parts::notice::room(mail)).max(0.0)
}

/// A message card (spec 2.3), the composer's as the reader's: the card fill, radius 4, the card
/// shadow, padding 12 / 2rem / 4. It fills the reader's card slot (`thread::card_slot`), which
/// is the reader's card box (its left edge and width) and gives its side padding, so the composer
/// sits where a message's card does. No bar down its edge, with or without the keys in it (Ryan's
/// standing rule, contract.md: the caret is the sign).
pub fn message_card(k: &Kit, look: ReaderLook, content: El) -> El {
    let i = theme::ink(k.dark);
    let side = crate::parts::thread::card_slot(look).1;
    let card = col().w_full().radius(theme::radius::CARD).fill(i.card).pt(CARD_TOP).pb(CARD_FOOT).px(side).child(content);
    theme::shadow::apply(card, theme::shadow::card(k.dark))
}

/// Every field the composer has, for moving the keyboard among them.
const FIELDS: [Field; 6] = [Field::To, Field::Cc, Field::Bcc, Field::Subject, Field::Body, Field::Quote];

/// A recipient field's name, as its row and keys use it.
fn field_name(f: Field) -> &'static str {
    match f {
        Field::To => "To",
        Field::Cc => "Cc",
        Field::Bcc => "Bcc",
        Field::Subject => "subject",
        Field::Body | Field::Quote => "body",
    }
}

/// The key path that scrolls a field's row into sight.
pub fn field_key(f: Field) -> String {
    match f {
        Field::To | Field::Cc | Field::Bcc => {
            let name = field_name(f);
            format!("compose-fields/compose-{name}-slot/compose-{name}")
        }
        Field::Body | Field::Quote => AREA_KEY.to_owned(),
        f => format!("compose-fields/compose-{}", field_name(f)),
    }
}

/// The keyboard to `f` alone; a recipient field brings a reply's rows out of its summary.
fn focus_field<S: Host>(s: &mut S, f: Field) {
    for g in FIELDS {
        s.compose_edit(g).focused = g == f;
    }
    if Field::RECIPIENTS.contains(&f) {
        open_recipients(s);
    }
}

/// A reply's To, Cc and Bcc as their rows from now on, for this draft.
fn open_recipients<S: Host>(s: &mut S) {
    let c = s.compose_mut();
    if !c.recipients_open {
        c.recipients_open = true;
        c.revision += 1;
    }
}

/// Whether the recipients show as one line: a reply (or reply all) going to someone, nothing
/// typed or wrong in its fields, none of them with the keys, and not opened (a press, ⇧⌘O).
fn recipients_folded(c: &Composer) -> bool {
    let Some(d) = &c.draft else { return false };
    matches!(d.mode, Mode::Reply | Mode::ReplyAll)
        && d.thread.is_some()
        && !c.recipients_open
        && !d.fields.to.is_empty()
        && c.note.as_ref().is_none_or(|(f, _)| !Field::RECIPIENTS.contains(f))
        && Field::RECIPIENTS.iter().all(|f| {
            let e = c.edit_ref(*f);
            !e.focused && e.text.trim().is_empty() && c.incomplete(*f).is_empty()
        })
}

/// Superhuman's composer keys, where Crypt had none (Crypt's own stay: ⌥⌘C, ⌥⌘B, ⌥⌘F, ⌥⌘↩):
/// ⇧⌘O To, ⇧⌘F From, ⇧⌘L Send later, ⇧⌘M the message, ⇧⌘S the subject, ⇧⌘, Discard,
/// ⇧⌘I the introducer to Bcc, ⇧⌘H Remind me if no reply, ⌘; a snippet.
fn superhuman_keys<S: Host>(s: &mut S, k: &KeyEvent, tx: &mut Tx) -> bool {
    if s.composer().draft.is_none() || k.mods.alt || k.mods.ctrl || !k.mods.cmd {
        return false;
    }
    // ⌘;: the snippets, in the command menu (";" typed in the message calls one up inline).
    if !k.mods.shift && matches!(k.key, RKey::Command(';')) {
        s.send(Event::CommandsWith(crate::words::INSERT_SNIPPET.into()), tx);
        return true;
    }
    if !k.mods.shift {
        return false;
    }
    if k.is_command('i') {
        if s.compose_mut().move_to_bcc() {
            tx.announce("Moved to Bcc", LiveRegion::Polite);
        }
        return true;
    }
    if k.is_command('h') {
        // As the command menu offers it while writing: a Gmail account's reminder.
        if s.mail().directory().accounts.iter().any(|a| a.info.kind == "google") {
            s.send(Event::CommandsWith(crate::mail::commands::FOLLOW_VERB.into()), tx);
        }
        return true;
    }
    if k.is_command('o') {
        focus_field(s, Field::To);
        tx.scroll_into_view(AREA_KEY);
        return true;
    }
    if k.is_command('m') {
        focus_field(s, Field::Body);
        return true;
    }
    if k.is_command('s') {
        if s.composer().draft.as_ref().is_some_and(|d| matches!(d.mode, Mode::New | Mode::Forward)) {
            focus_field(s, Field::Subject);
        }
        return true;
    }
    if k.is_command('l') {
        open_later(s, tx);
        return true;
    }
    if k.is_command('f') {
        if s.composer().draft.as_ref().is_some_and(|d| crate::compose::senders(s.mail().directory(), d, None).len() > 1) && !s.composer().from_open {
            toggle_from(s, tx);
        }
        return true;
    }
    if matches!(k.key, RKey::Command(',') | RKey::Command('<')) {
        s.send(Event::DiscardDraft, tx);
        return true;
    }
    false
}

/// Cc and Bcc shown (as on their own when a reply has them), and the keyboard in one of them.
pub fn show_cc<S: Host>(s: &mut S, f: Field, tx: &mut Tx) {
    if !s.composer().draft.as_ref().is_some_and(|d| d.fields.show_cc) {
        s.compose_toggle(true);
    } else if f == Field::Bcc && !s.composer().draft.as_ref().is_some_and(bcc_shown) {
        s.compose_show_bcc();
    }
    focus_field(s, f);
    tx.scroll_into_view(AREA_KEY);
}

fn keys<S: Host>(f: Field) -> impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static {
    move |s: &mut S, k: &KeyEvent, tx: &mut Tx| {
        // A composition open (Japanese, Chinese, Korean, a dead key): every key is the input
        // method's (Space converts, digits pick a candidate, arrows walk them). None commits a
        // token, takes a suggestion, sends, closes, moves on or types beside it; the input method's
        // own events change the composition.
        if s.compose_edit(f).is_composing() {
            return true;
        }
        // C, R, A or F held, or pressed twice, opened this: its letter doesn't land here. A held
        // ⌘↩ sends once and a held Escape closes once (4B2).
        if s.opener_blocks(k, tx) || (tx.key_repeat() && (k.key == RKey::Escape || (k.key == RKey::Enter && k.mods.cmd))) {
            return true;
        }
        // A key in To, Cc or Bcc keeps a reply's rows out of their one-line summary.
        if Field::RECIPIENTS.contains(&f) && !s.composer().recipients_open {
            open_recipients(s);
        }
        if is_attach(k) {
            attach_dialog(s, tx);
            return true;
        }
        if superhuman_keys(s, k, tx) {
            return true;
        }
        // A snippet being called up (";" and its name): Tab, the arrows and Escape are its.
        if f == Field::Body && crate::parts::snippets::keys(s, k, tx) {
            return true;
        }
        // ⌥⌘F: From's list, the keys on the address it goes from (letters then find another).
        if k.is_command('f') && k.mods.alt && !k.mods.shift {
            if s.composer().draft.as_ref().is_some_and(|d| crate::compose::senders(s.mail().directory(), d, None).len() > 1) {
                if s.composer().from_open {
                    let at = s.composer().draft.as_ref().map(|d| d.fields.from.clone()).unwrap_or_default();
                    move_keys(s, tx, format!("compose-from-{at}"));
                } else {
                    toggle_from(s, tx);
                }
            }
            return true;
        }
        // ⌥⌘↩: Send later's choices, the keys in its time field.
        if k.key == RKey::Enter && k.mods.cmd && k.mods.alt {
            open_later(s, tx);
            return true;
        }
        if k.key == RKey::Enter && k.mods.cmd {
            let done = k.mods.shift && matches!(s.mail().reply(), crate::mail::Reply::Open { .. });
            s.send(if done { Event::SendAndDone } else { Event::SendMessage }, tx);
            return true;
        }
        // Shift-Tab from To, the first stop, goes round to the last (`cycle`).
        if f == Field::To && k.key == RKey::Tab && k.mods.shift && !k.mods.cmd && !k.mods.alt {
            s.compose_edit(Field::To).focused = false;
            move_keys(s, tx, LAST_STOP.to_owned());
            return true;
        }
        // Mail's keys for the copy fields: ⌥⌘C (or ⇧⌘C) for Cc, ⌥⌘B (or ⇧⌘B) for Bcc.
        if (k.mods.alt || k.mods.shift) && (k.is_command('c') || k.is_command('b')) {
            show_cc(s, if k.is_command('c') { Field::Cc } else { Field::Bcc }, tx);
            return true;
        }
        if Field::RECIPIENTS.contains(&f) {
            let edit = s.composer().edit_ref(f);
            let at_start = edit.anchor == 0 && edit.focus == 0;
            let n = s.composer().tokens(f).len();
            // Into the tokens: Left at the start, or Backspace with nothing typed, selects the
            // last one (a second Backspace removes it, as in Mail).
            if n > 0 && at_start && !k.mods.cmd && !k.mods.alt && !k.mods.shift && matches!(k.key, RKey::Left | RKey::Backspace) {
                s.compose_edit(f).focused = false;
                move_keys(s, tx, token_key(f, n - 1));
                return true;
            }
        }
        if Field::RECIPIENTS.contains(&f) {
            // Through the suggestions: up and down, Tab or Enter takes one, Escape puts them away.
            match k.key {
                RKey::Down | RKey::Up if s.compose_suggest(f, if k.key == RKey::Down { 1 } else { -1 }) => return true,
                RKey::Tab if !k.mods.shift && s.compose_accept(f) => return true,
                // Nothing suggested: what's typed becomes a token (red when it isn't an
                // address) as Tab moves on, rather than staying plain text until Send.
                RKey::Tab if !k.mods.shift => s.compose_enter(f),
                RKey::Escape if s.compose_suggest(f, 0) => {
                    s.compose_hide_people();
                    return true;
                }
                _ => {}
            }
            if k.key == RKey::Enter {
                s.compose_enter(f);
                return true;
            }
        }
        // Into the message from the header's last field in a short window (73, as in `cycle`).
        if k.key == RKey::Tab && !k.mods.shift && !k.mods.cmd && !k.mods.alt && short() && last_header_stop(s).is_some_and(|last| last == format!("compose-field-{}", field_name(f))) {
            into_message(s, tx);
            return true;
        }
        if k.key == RKey::Escape {
            // The innermost thing first: an open From list closes alone.
            if s.composer().from_open {
                s.compose_from_open();
                return true;
            }
            s.send(Event::CloseReply, tx);
            return true;
        }
        false
    }
}

/// Tab and Shift-Tab go round the composer while it's open (To … Discard and round again), so
/// the keys never slip out of it unnoticed onto the list or the reader: they leave by Escape, a
/// click elsewhere, or a command that says so. On the composer's container, so it sees Tab
/// before focus navigation wherever the keys are inside it.
fn cycle<S: Host>(s: &mut S, k: &KeyEvent, tx: &mut Tx) -> bool {
    if is_attach(k) {
        attach_dialog(s, tx);
        return true;
    }
    if superhuman_keys(s, k, tx) {
        return true;
    }
    // Space or Return in the moment letters typed on a control are moving the keys to the
    // message (focus lands next frame): part of the typing, never a press of the button.
    let space = matches!(&k.key, RKey::Text(t) if t == " ");
    if (space || k.key == RKey::Enter) && !k.mods.cmd && !k.mods.ctrl && !k.mods.alt && s.composer().typed && s.composer().moving.is_some() {
        let end = s.composer().words_end();
        let e = s.compose_edit(Field::Body);
        e.focused = true;
        e.set_selection(end, end);
        e.insert(if k.key == RKey::Enter { "\n" } else { " " });
        s.compose_edited(Field::Body, tx);
        return true;
    }
    if k.key != RKey::Tab || k.mods.cmd || k.mods.ctrl || k.mods.alt {
        return false;
    }
    match (tx.focused(), k.mods.shift) {
        // Round to the first stop: a reply's one-line recipients, else To.
        (Some(LAST_STOP), false) if recipients_folded(s.composer()) => {
            move_keys(s, tx, RECIPIENTS_KEY.to_owned());
            tx.scroll_into_view(AREA_KEY);
            true
        }
        (Some(LAST_STOP), false) => {
            focus_field(s, Field::To);
            tx.scroll_into_view(AREA_KEY);
            true
        }
        // To, or one of its recipients (they come before it): the first stops.
        (Some(key), true) if key == "compose-field-To" || key.starts_with("compose-To-token-") || key == RECIPIENTS_KEY => {
            s.compose_edit(Field::To).focused = false;
            move_keys(s, tx, LAST_STOP.to_owned());
            true
        }
        // Into the message from the last header stop in a short window: the composer's end comes
        // into view, so the message shows its first lines above the foot, the header rows
        // scrolled above (73). Focus moves on as usual.
        (Some(key), false) if short() && last_header_stop(s).is_some_and(|last| key == last) => {
            into_message(s, tx);
            true
        }
        _ => false,
    }
}

/// The untouched signature at the message's end, in `tone`.
fn signature_tone(body: &str, signature: &str, tone: rune::Color) -> Vec<rune::Span> {
    if signature.trim().is_empty() || !body.ends_with(signature) {
        return Vec::new();
    }
    vec![rune::Span::new(body.len() - signature.len(), body.len()).color(tone)]
}

/// The keys into the message, its first lines in view above the foot (a handler's scroll only
/// counts when it takes the key, so Tab is taken here rather than left to focus navigation).
fn into_message<S: Host>(s: &mut S, tx: &mut Tx) {
    focus_field(s, Field::Body);
    tx.scroll_into_view(END_KEY);
}

/// Bcc has a row: asked for, or someone in it.
fn bcc_shown(d: &crate::compose::Draft) -> bool {
    d.fields.show_bcc || !d.fields.bcc.is_empty()
}

/// The header's last Tab stop, the one before the message: Subject, else the last address field
/// shown (From is out of the Tab order).
fn last_header_stop<S: Host>(s: &S) -> Option<&'static str> {
    let d = s.composer().draft.as_ref()?;
    Some(if matches!(d.mode, Mode::New | Mode::Forward) {
        "compose-field-subject"
    } else if recipients_folded(s.composer()) {
        RECIPIENTS_KEY
    } else if d.fields.show_cc {
        if bcc_shown(d) { "compose-field-Bcc" } else { "compose-field-Cc" }
    } else {
        "compose-field-To"
    })
}

/// The composer's last Tab stop (Discard, at the foot's end): Tab there goes round to To.
const LAST_STOP: &str = "compose-discard";

/// Opens or closes the From list; open, the keys go to the chosen address in it.
fn toggle_from<S: Host>(s: &mut S, tx: &mut Tx) {
    s.compose_from_open();
    if s.composer().from_open {
        let at = s.composer().draft.as_ref().map(|d| d.fields.from.clone()).unwrap_or_default();
        move_keys(s, tx, format!("compose-from-{at}"));
    }
}

/// Moves the keys to a composer control, keeping them the composer's until focus lands there.
fn move_keys<S: Host>(s: &mut S, tx: &mut Tx, key: String) {
    s.compose_moving(tx.clock());
    tx.focus(key, true);
}

fn token_key(f: Field, n: usize) -> String {
    format!("compose-{}-token-{n}", field_name(f))
}

/// Whether the element keyed `key` is inside the composer: every control the composer draws is
/// keyed "compose-…", so the app's key dispatch (`app::holder`) can tell from the focused key
/// alone that the keys are the composer's, never the list's or the reader's.
pub fn holds(key: &str) -> bool {
    key.starts_with("compose-")
}

/// Whether `key` is one of the composer's text fields (they type their own keys).
pub fn is_field(key: &str) -> bool {
    key.starts_with("compose-field-") || key == BODY_KEY || key == "compose-quote" || key == LATER_FIELD || key == crate::write::FIELD_KEY
}

/// The field a letter typed on a composer control belongs in: a token's own field, Cc after
/// "Cc Bcc", the field a suggestion is for; none for Send, Discard, the quote control and the
/// From menu (there it's dropped, never taken as a command).
pub fn field_near(key: &str) -> Option<Field> {
    if key == "compose-show-cc" {
        return Some(Field::Cc);
    }
    if key == RECIPIENTS_KEY {
        return Some(Field::To);
    }
    // The From button, closed: what's typed is the subject (the message in a reply).
    if key == "compose-from-pick" {
        return Some(Field::Subject);
    }
    for f in Field::RECIPIENTS {
        let n = field_name(f);
        if key.starts_with(&format!("compose-{n}-token-")) || key.starts_with(&format!("compose-{n}-person-")) {
            return Some(f);
        }
    }
    // Any other control (Send, Discard, Attach, the quote control, a file's ×): the message. A
    // person typing there meant to be writing; their letters, and the space after them, never
    // press a button. (The From list's choices take their letters as type-ahead first.)
    if holds(key) && !is_field(key) && !key.starts_with("compose-from-") {
        return Some(Field::Body);
    }
    None
}

/// Keys on a selected token: Left and Right move among them (Right past the last, or Escape,
/// back to typing), Backspace and Delete remove it, and typing goes on in the field.
fn token_keys<S: Host>(f: Field, n: usize) -> impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static {
    move |s: &mut S, k: &KeyEvent, tx: &mut Tx| {
        let count = s.composer().tokens(f).len();
        let to_field = |s: &mut S| focus_field(s, f);
        match &k.key {
            RKey::Left if n > 0 => move_keys(s, tx, token_key(f, n - 1)),
            RKey::Left => {}
            RKey::Right if n + 1 < count => move_keys(s, tx, token_key(f, n + 1)),
            RKey::Right | RKey::Escape | RKey::Enter => to_field(s),
            RKey::Backspace | RKey::Delete => {
                s.compose_remove(f, n);
                let left = count - 1;
                let next = if k.key == RKey::Backspace { n.checked_sub(1) } else { (n < left).then_some(n) }.or((left > 0).then_some(0));
                match next {
                    Some(at) => move_keys(s, tx, token_key(f, at.min(left - 1))),
                    None => to_field(s),
                }
                let who = s.composer().tokens(f).len();
                tx.announce(format!("Removed. {who} left in {}", field_name(f)), LiveRegion::Polite);
            }
            RKey::Tab => return false,
            RKey::Text(t) if !k.mods.cmd && !k.mods.ctrl => {
                // Typing on a token goes on in the field, never to the list's letter keys.
                let e = s.compose_edit(f);
                let text = format!("{}{t}", e.text);
                let end = text.len();
                e.replace_text(text);
                e.set_selection(end, end);
                to_field(s);
                s.compose_edited(f, tx);
            }
            _ if k.mods.cmd || k.mods.ctrl => return false,
            // Nothing else reaches the window's single-letter keys from here.
            _ => {}
        }
        true
    }
}

fn button<S: Host>(k: &Kit, key: &str, label: &str, strong: bool, hint: Option<&str>, event: Event) -> El {
    let i = theme::ink(k.dark);
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(if theme::frame::touch() { theme::frame::target() } else { 34.0 })
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::radius::CARD)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
        .child(text(label.to_owned()).font(if strong { ty::UI_MEDIUM } else { ty::UI }).color(if strong { i.text } else { i.muted }).a11y_hidden());
    if strong {
        b = b.fill(i.chip);
    }
    if let Some(h) = hint.filter(|_| !theme::frame::touch()) {
        b = b.child(keycap::chip(k, h));
    }
    k.interactive(b).on_press_tx(move |s: &mut S, tx: &mut Tx| {
        s.send(event.clone(), tx)
    })
}

/// The keys' underline on a word or glyph action: a 2 pt bar under it while the keys or the pointer
/// are on it (the action is its own hover group), as Superhuman's focus underline.
fn underline(k: &Kit, pad: f32) -> El {
    let i = theme::ink(k.dark);
    el().pin(Some(pad), None, Some(pad), Some(pad - UNDERLINE - 2.0)).h(UNDERLINE).radius(theme::radius::BAR).fill(i.bar).group_opacity(0.0, 1.0).a11y_hidden()
}

/// A word action in the foot (Send, Send later): 12/16 at 600, no fill and no box, its target
/// padded 10 past its words, in `tone`: Send's 80 (`name`), the others' the AA floor (`faint`).
fn word_action(k: &Kit, key: &str, label: &str, words: &str, tone: rune::Color) -> El {
    let pad = if theme::frame::touch() { ((theme::frame::target() - ty::UI_MEDIUM.line_height) / 2.0).max(HIT) } else { HIT };
    row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .padding(pad)
        .my(-pad)
        .center_y()
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(text(words.to_owned()).font(ty::UI_MEDIUM).color(tone).a11y_hidden())
        .child(underline(k, pad))
}

/// Send: the first word of the foot, in the 80 tone, its keys in its tooltip.
fn send_button<S: Host>(k: &Kit) -> El {
    word_action(k, "compose-send", "Send", "Send", theme::ink(k.dark).name).shortcut_hint(crate::words::send_key_hint()).on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::SendMessage, tx))
}

/// Send later beside Send: a word, ⌥⌘↩ too (round 15). Only for the account's drafts: the engine
/// keeps a scheduled message; the demo has nowhere to. Open, it takes Superhuman's scheduled tone.
fn later_button<S: Host>(k: &Kit, open: bool) -> El {
    let i = theme::ink(k.dark);
    word_action(k, LATER_KEY, crate::words::SEND_LATER, crate::words::SEND_LATER, if open { i.dim } else { i.faint }).shortcut_hint(crate::words::send_later_key_hint()).expanded(open).on_press_tx(|s: &mut S, tx: &mut Tx| {
        if s.composer().later_open {
            s.compose_later_open(false);
        } else {
            open_later(s, tx);
        }
    })
}

const LATER_KEY: &str = "compose-later";
const LATER_FIELD: &str = "compose-later-time";

/// Send later's choices shown, the keys in its time field.
fn open_later<S: Host>(s: &mut S, tx: &mut Tx) {
    if !s.composer().draft.as_ref().is_some_and(|d| d.engine) {
        return;
    }
    s.compose_later_open(true);
    s.compose_moving(tx.clock());
    tx.focus(LATER_FIELD.to_owned(), true);
}

/// Send later's choices, a short list over Send: the two mornings with their times, and a time
/// typed in words ("friday 3pm", "dec 3"), which says when it read before Return sends it.
/// One per line, so it fits a 640 pt window as it fits a wide one.
fn later_row<S: Host>(k: &Kit, mail: &Mail, c: &Composer) -> El {
    let i = theme::ink(k.dark);
    let clock = mail.clock();
    let mut line = col().key("compose-later-choices").role("group").label("Send later").w_full().gap(2.0).ml(-10.0);
    for (n, (label, at)) in crate::compose::later_choices(clock).into_iter().enumerate() {
        let when = clock.when(at);
        let b = row()
            .key(format!("compose-later-{n}"))
            .role("button")
            .label(format!("{label}, {when}"))
            .h(32.0)
            .px(10.0)
            .gap(12.0)
            .max_w(360.0)
            .center_y()
            .radius(theme::radius::ROW)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.bar)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
            .child(text(label).font(ty::UI).color(i.text).w(140.0).a11y_hidden())
            .child(text(when).font(ty::UI).color(i.faint).truncate().shrink().a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::SendLater(at), tx));
        line = line.child(k.interactive(b));
    }
    let typed = clock.parse_when(&c.later.text);
    let field = rune::text_input(&c.later, ty::ROW)
        .key(LATER_FIELD)
        .single_line()
        .w_full()
        .min_w(0.0)
        .px(6.0)
        .color(i.text)
        .placeholder("Another time", i.faint)
        .caret(i.text, k.selection())
        .label("Send at")
        .on_edit(|s: &mut S| s.compose_later())
        .on_input_key(move |s: &mut S, k: &KeyEvent, tx: &mut Tx| {
            match k.key {
                RKey::Enter if !k.mods.cmd => {
                    let at = s.mail().clock().parse_when(&s.composer().later.text);
                    if let Some(at) = at {
                        s.send(Event::SendLater(at), tx);
                    } else if !s.composer().later.text.trim().is_empty() {
                        s.compose_later_unread();
                    }
                    true
                }
                RKey::Escape => {
                    s.compose_later_open(false);
                    tx.focus(LATER_KEY.to_owned(), true);
                    true
                }
                _ => false,
            }
        });
    // What it read beside it, so Return is never a guess; nothing while it reads nothing.
    let words = typed.map(|at| clock.when(at)).or_else(|| (c.later_unread.as_deref() == Some(c.later.text.as_str())).then(|| crate::words::not_a_time(c.later.text.trim())));
    let read = words.map(|w| text(w.clone()).key("compose-later-read").font(ty::UI).color(i.faint).truncate().shrink().help(w.clone()).role("status").label(w));
    line.child(row().h(32.0).px(10.0).gap(12.0).center_y().child(el().w(146.0).h(28.0).ml(-6.0).radius(theme::radius::CARD).border(1.0, i.rule).center_y().child(field)).children(read))
}

/// A recipient row: its label in the 50 pt column, then its recipients, but the label and what
/// trails (From, Cc Bcc) sit on the first line of them, so a list that wraps (a long address
/// beside From at 640 wide, 6R6) reads from its label, not from between its lines. Every line is
/// 25 pt (4 over the 14/20 field type, 1 under), as Superhuman's rows.
fn recipient_row<S: Host>(k: &Kit, key: String, label: &str, f: Field, content: El, trailing: Option<El>) -> El {
    let i = theme::ink(k.dark);
    let h = row_h();
    let mut r = row()
        .key(key)
        .role("presentation")
        .w_full()
        .min_h(h)
        .items_start()
        .child(row().w(LABEL_W).min_w(LABEL_W).pt(CHIP_PAD[0]).pb(CHIP_PAD[2]).child(text(label.to_owned()).font(ty::FIELD).color(i.faint)).a11y_hidden())
        .child(content)
        .children(trailing.map(|t| row().items_start().child(t)));
    r = r.cursor(rune::Cursor::Text).on_press_tx(move |s: &mut S, _tx: &mut Tx| {
        s.compose_edit(f).focused = true;
        s.compose_hide_people();
    });
    r
}

/// A reply's recipients folded to one line (`recipients_folded`).
pub const RECIPIENTS_KEY: &str = "compose-recipients";

/// Who a reply goes to, on one line: "To Sasha Ellis, Tomás Ruiz  Cc Ana". Names where known
/// (the person's own addresses as the reader says them), the address otherwise. A press, Return
/// or Space on it, or ⇧⌘O, opens the rows with the keys at To's end; letters typed on it go to
/// To (`field_near`).
fn recipients_line<S: Host>(k: &Kit, mail: &Mail, d: &crate::compose::Draft, trailing: Option<El>) -> El {
    let i = theme::ink(k.dark);
    let f = &d.fields;
    let names = |list: &[String]| list.iter().map(|t| crate::compose::own_name(mail.directory(), address_of(t), &d.account).or_else(|| crate::compose::display_name(t)).unwrap_or_else(|| address_of(t).to_owned())).collect::<Vec<_>>().join(", ");
    let to = names(&f.to);
    let mut spoken = format!("To {to}");
    let mut words = row().grow(1.0).shrink().min_w(0.0).gap(6.0).pl(CHIP_PAD[3]).center_y().child(text(to).font(ty::FIELD).color(i.name).truncate().shrink().min_w(0.0).a11y_hidden());
    for (word, list) in [("Cc", &f.cc), ("Bcc", &f.bcc)] {
        if !list.is_empty() {
            let who = names(list);
            spoken = format!("{spoken}, {word} {who}");
            words = words.child(text(word).font(ty::FIELD).color(i.faint).ml(10.0).a11y_hidden()).child(text(who).font(ty::FIELD).color(i.name).truncate().shrink().min_w(0.0).a11y_hidden());
        }
    }
    let open = |s: &mut S, tx: &mut Tx| {
        focus_field(s, Field::To);
        let end = s.composer().edit_ref(Field::To).text.len();
        s.compose_edit(Field::To).set_selection(end, end);
        tx.scroll_into_view(AREA_KEY);
    };
    let h = row_h();
    let line = row()
        .key(RECIPIENTS_KEY)
        .role("button")
        .label(spoken)
        .description("Change recipients")
        .help(if crate::keys::mac() { "Change recipients (⇧⌘O)" } else { "Change recipients (Ctrl+Shift+O)" })
        .h(h)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .pr(8.0)
        .ml(-8.0)
        .pl(8.0)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_ring(1.0, -1.0, i.bar)
        .hover_motion(CHIP_MOTION, CHIP_MOTION)
        .cursor(rune::Cursor::Text)
        // "To" where the open rows have their labels, the names where their recipients start.
        .child(text("To").font(ty::FIELD).color(i.faint).w(LABEL_W).min_w(LABEL_W).a11y_hidden())
        .child(words)
        .on_press_tx(open)
        .on_key(move |s: &mut S, k: &KeyEvent, tx: &mut Tx| {
            let space = matches!(&k.key, RKey::Text(t) if t == " ");
            if (space || k.key == RKey::Enter) && !k.mods.cmd && !k.mods.ctrl && !k.mods.alt {
                open(s, tx);
                return true;
            }
            false
        });
    row().key("compose-recipients-row").role("presentation").w_full().min_h(h).items_start().child(line.hover(i.chip_hover)).children(trailing.map(|t| row().items_start().child(t)))
}

/// A recipient field: its tokens, then what's being typed, and floating under it the people
/// that match.
fn recipients<S: Host>(k: &Kit, mail: &Mail, c: &Composer, f: Field, label: &str, trailing: Option<El>) -> El {
    let i = theme::ink(k.dark);
    let mut line = row().key(format!("compose-{label}-line")).grow(1.0).min_w(0.0).gap(1.0).items_start().flex_wrap();
    let count = c.tokens(f).len();
    // A name and the caret after it fit one line, as last laid out.
    let room = rune::memo::layout_size(&format!("compose-{label}-line")).map_or(320.0, |[w, _]| (w - 20.0).clamp(120.0, 320.0));
    for (n, t) in c.tokens(f).iter().enumerate() {
        let ok = valid(address_of(t));
        // A person by name, the address in the tooltip; an incomplete address in the danger red,
        // marked as soon as it's a token and said why, never stopping the typing.
        let shown = match crate::compose::display_name(t) {
            Some(name) if ok => name,
            _ if ok => address_of(t).to_owned(),
            _ => t.clone(),
        };
        let spoken = if shown == address_of(t) { shown.clone() } else { format!("{shown}, {}", address_of(t)) };
        let tok = row()
            .key(token_key(f, n))
            .role("button")
            .label(spoken)
            .description(if ok { "Delete removes it".to_owned() } else { "Not a complete address. Delete removes it".to_owned() })
            .invalid(!ok)
            .position_in_set(n + 1, count)
            .focusable(true)
            .tab_index(-1)
            // Chosen with the keys: a 1 pt edge in the bar's colour, just inside it.
            .focus_ring(1.0, -1.0, if ok { i.bar } else { i.on_danger })
            .on_key(token_keys::<S>(f, n))
            .help(address_of(t).to_owned())
            // A word in the line (padding 4 / 16 / 1 / 6, radius 2); under the pointer the chip's
            // fill and edge, not an address the danger fill with its own words.
            .pt(CHIP_PAD[0])
            .pr(CHIP_PAD[1])
            .pb(CHIP_PAD[2])
            .pl(CHIP_PAD[3])
            .center_y()
            .radius(theme::radius::ROW)
            .fill(if ok { rune::Color::TRANSPARENT } else { i.danger })
            .hover_group()
            .hover_motion(CHIP_MOTION, CHIP_MOTION).cursor(rune::Cursor::Pointer)
            // However long (a 10,000-character paste), a token stays inside the composer (4N6).
            .max_w(room)
            // And inside its line: a long one beside From at 640 wide shrinks, its words cut short
            // (whole in the tooltip and to VoiceOver), never running under "from".
            .min_w(0.0)
            .shrink()
            .child(text(shown).font(ty::FIELD).color(if ok { i.name } else { i.on_danger }).truncate().shrink().min_w(0.0).a11y_hidden())
            // Its edge under the pointer, and the remove glyph at its end (under the pointer or
            // chosen with the keys).
            .children(ok.then(|| el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(theme::radius::ROW).border(1.0, i.chip_edge).group_opacity(0.0, 1.0).a11y_hidden()))
            .child(row().pin(None, Some(0.0), Some(0.0), Some(0.0)).w(CHIP_PAD[1]).center().child(icon(&icons::CLOSE, 9.0).color(if ok { i.muted } else { i.on_danger })).group_opacity(0.0, 1.0).a11y_hidden())
            .on_press_tx(move |s: &mut S, _tx: &mut Tx| s.compose_remove(f, n));
        line = line.child(if ok { tok.hover(i.chip_hover) } else { tok });
    }
    // Why the field can't be sent as it is: Send's reason when it named this field, else the
    // first token that isn't an address.
    let note = match &c.note {
        Some((nf, why)) if *nf == f => Some(why.clone()),
        _ => c.incomplete(f).first().map(|t| crate::words::not_an_address(&crate::compose::shortened(address_of(t)))),
    };
    // None while an overlay (⌘K, Settings, a drawer) is open over the composer: the list paints
    // above the whole window, so it would sit over the overlay.
    let found = if *mail.overlay() == crate::mail::Overlay::None { c.suggestions(f, mail.people(), mail.doubtful()) } else { Vec::new() };
    let at = c.pick_at.min(found.len().saturating_sub(1));
    let edit = c.edit_ref(f);
    let mut input = rune::text_input(edit, ty::FIELD)
        .key(format!("compose-field-{label}"))
        .single_line()
        .pt(CHIP_PAD[0])
        .pb(CHIP_PAD[2])
        .pl(CHIP_PAD[3])
        .grow(1.0)
        // Short (6R6): room for a token, From and Cc Bcc on one line at 640 wide, so the line
        // doesn't wrap the token onto a line of its own above the field.
        // With nothing typed after a recipient it needs only its caret, so an empty field never
        // takes a line of its own.
        .min_w(if edit.text.is_empty() && count > 0 { 8.0 } else if short() || theme::frame::phone() { 40.0 } else { 140.0 })
        .color(i.name)
        .caret(i.text, k.selection())
        .label(label.to_owned())
        .invalid(note.is_some())
        .on_edit(move |s: &mut S| s.compose_edit(f))
        .on_input_change(move |s: &mut S, tx: &mut Tx| s.compose_edited(f, tx))
        .on_input_key(keys::<S>(f))
        // A list pasted in any form becomes tokens at once.
        .on_input_paste(move |s: &mut S, content: &rune::ClipboardContent, tx: &mut Tx| {
            let text = content.text();
            if text.trim().is_empty() {
                return attachment_paste(s, content, tx);
            }
            s.compose_paste(f, text);
            let n = s.composer().tokens(f).len();
            tx.announce(format!("{n} in {}", field_name(f)), LiveRegion::Polite);
            true
        })
        // A name typed in Arabic or Hebrew reads right to left as it's typed.
        .dir_by_paragraph();
    if note.is_some() {
        input = input.described_by(format!("compose-note-{label}"));
    }
    // The active row's key names who it is, as the row's own key does: as a filter moves people
    // between places, the field still points at the same person's row.
    if let Some((_, addr)) = found.get(at) {
        input = input.active_descendant(format!("compose-{label}-person-{addr}")).expanded(true);
    }
    line = line.child(input);
    let row_ = recipient_row::<S>(k, format!("compose-{label}"), label, f, line, trailing);
    let note = note.map(|why| row().key(format!("compose-note-{label}")).w_full().pl(LABEL_W + CHIP_PAD[3]).pr(8.0).pt(ROW_GAP).child(text(why).font(ty::UI).color(i.danger).wrap().w_full().min_w(0.0)));
    // The row and its note in a slot keyed by the field, so the row keeps one path in the tree
    // (`field_key`) whether a note or the people show under it: it never unmounts under the caret.
    let slot = col().key(format!("compose-{label}-slot")).w_full().child(row_).children(note);
    if found.is_empty() {
        return slot;
    }
    // The people that match, floating under the field: the highlighted one is what Tab or Enter
    // takes. A screen reader hears how many as the list comes.
    // Out of the rows' flow, so the fields, the message and Send below never move as it comes and
    // goes; painted over them and taking the press first where it covers them.
    // A press on a row keeps the keys in the field (the list shows only while it has them), so
    // the press lands on the row and picks it.
    // Its top is the field's slot as laid out (the row, its wrapped tokens and its note), so it
    // sits under the last thing the field shows.
    let top = rune::memo::layout_size(&format!("compose-{label}-slot")).map_or(row_h(), |[_, h]| h);
    // The menus' skin: their fill, radius 2, 11 over and under the rows, their shadow, 8 under the
    // field it's for.
    let mut list = col()
        .key(format!("people-{label}"))
        .role("listbox")
        .label(format!("{} suggestions", found.len()))
        .pin(Some(LABEL_W), Some(top + 8.0), Some(0.0), None)
        .py(11.0)
        .radius(theme::radius::ROW)
        .fill(i.menu)
        .preserve_focus_on_press(true)
        .transition(rune::Transition::none())
        .instant_changes()
        .raise();
    list = theme::shadow::apply(list, theme::shadow::menu());
    list = list.child(el().key(format!("people-{label}-count")).w(0.0).h(0.0).role("status").label(crate::words::plural(found.len(), "{n} suggestion. Up and Down choose, Tab adds", "{n} suggestions. Up and Down choose, Tab adds")).live_region(LiveRegion::Polite));
    for (n, p) in found.iter().enumerate() {
        let token = Composer::token_of(p);
        let on = n == at;
        let (name, addr) = p;
        let named = !name.trim().is_empty() && name != addr;
        // One the impostor guard doubts says so beside it, its glyph in the warning's colour (W7).
        let doubt = c.doubt(addr, mail.doubtful());
        let said = if named { format!("{name}, {addr}") } else { addr.clone() };
        let pick = row()
            .key(format!("compose-{label}-person-{addr}"))
            .role("option")
            .label(doubt.as_ref().map_or_else(|| said.clone(), |why| format!("{said}, {why}")))
            .position_in_set(n + 1, found.len())
            .checked(on)
            .h(32.0)
            .px(16.0)
            .gap(12.0)
            .center_y()
            .fill(if on { i.list_cursor } else { rune::Color::TRANSPARENT })
            .hover_motion(theme::motion::FADE, theme::motion::FADE).cursor(rune::Cursor::Pointer)
            .children(named.then(|| text(name.clone()).font(weight(ty::MENU, 600.0)).color(i.text).a11y_hidden()))
            // Quiet words on the cursor's fill take `dim` (`faint` is under AA there).
            .child(text(addr.clone()).font(ty::MENU).color(if on { i.dim } else { i.faint }).truncate().shrink().a11y_hidden())
            .children(doubt.map(|why| row().gap(5.0).center_y().min_w(0.0).shrink().a11y_hidden().child(icon(&crate::parts::impostor::ALERT, 12.0).color(i.danger)).child(text(why).font(ty::META).color(if on { i.dim } else { i.faint }).truncate().shrink())))
            .on_press_tx(move |s: &mut S, _tx: &mut Tx| s.compose_pick(f, token.clone()));
        list = list.child(k.interactive(pick));
    }
    slot.child(list)
}

/// A control at the header's right (Cc Bcc, Bcc, From): 12/16 words and 12 pt glyphs, padding
/// 4 / 8 / 7, 50% under the pointer (150 ms) and the keys' underline. Superhuman's words there
/// are at its 30% glyph tone; words take the AA floor (`faint`), glyphs the glyph tone.
fn corner(k: &Kit, key: &str, label: &str) -> El {
    let i = theme::ink(k.dark);
    row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .pt(CORNER_PAD[0])
        .px(CORNER_PAD[1])
        .pb(CORNER_PAD[2])
        .gap(6.0)
        .center_y()
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(el().pin(Some(CORNER_PAD[1]), None, Some(CORNER_PAD[1]), Some(CORNER_PAD[2] - UNDERLINE - 1.0)).h(UNDERLINE).radius(theme::radius::BAR).fill(i.bar).group_opacity(0.0, 1.0).a11y_hidden())
}

/// Words in a corner control: the AA floor, `dim` under the pointer (Superhuman's .3 to .5).
fn corner_words(k: &Kit, words: String) -> El {
    let i = theme::ink(k.dark);
    text(words).font(ty::UI).color(i.faint).group_color(i.dim).a11y_hidden()
}

/// The writing area: the fields in quiet rows, then the message in the reading type at the
/// reading measure, growing with the text, then the divider and Send, all in a message card.
pub fn area<S: Host>(k: &Kit, mail: &Mail, c: &Composer, look: ReaderLook) -> El {
    // A reply starts small and grows with its words, as a message in the thread.
    area_sized::<S>(k, mail, c, look, BODY_MIN_REPLY)
}

fn area_sized<S: Host>(k: &Kit, mail: &Mail, c: &Composer, look: ReaderLook, body_min: f32) -> El {
    let i = theme::ink(k.dark);
    let Some(d) = &c.draft else { return el() };
    let f = &d.fields;
    let more = (!f.show_cc).then(|| {
        // In the Tab order after To, with Mail's keys; it opens on Cc with the keyboard there.
        corner(k, "compose-show-cc", "Add Cc and Bcc")
            .help("Add Cc and Bcc")
            .shortcut_hint(crate::words::cc_key_hint())
            .mr(-CORNER_PAD[1])
            // Out of the Tab order (Tab goes To, Subject, message): ⌥⌘C and ⌥⌘B reach the copy
            // fields, and a screen reader still finds the button.
            .tab_index(-1)
            .child(corner_words(k, "Cc Bcc".to_owned()))
            .on_press_tx(|s: &mut S, tx: &mut Tx| show_cc(s, Field::Cc, tx))
    });
    let short = short();
    // From only when there's a choice: another send-as address, or another account.
    // The account in view first in From's list (113).
    let in_view = mail.directory().account_of(&mail.route().scope).map(|a| a.info.id.clone());
    let senders = crate::compose::senders(mail.directory(), d, in_view.as_deref());
    let mut pick = None;
    if senders.len() > 1 {
        // Before the engine names the From (a draft just begun), the account's default: the
        // address is there in the first frame, not a frame later moving To's line (O17).
        let from = if f.from.is_empty() { crate::compose::default_sender(mail.directory(), &d.account).unwrap_or_default() } else { f.from.clone() };
        let current = senders.iter().find(|(a, addr, _)| *a == d.account && addr.eq_ignore_ascii_case(&from)).map_or_else(|| from.clone(), |(_, _, l)| l.clone());
        // At the end of To's line, quietly: the whole address, cut at its end where the line is
        // full, never a name cut short ("from Ryan…" can't say which, 108) nor a part of it
        // (O17: "jordan.ellis", "@home.example" read as fragments).
        let shown = from;
        let button = corner(k, "compose-from-pick", &format!("From {current}"))
            // Out of the Tab order, so its key is said: ⌥⌘F (the shortcuts sheet's From).
            .shortcut_hint(if crate::keys::mac() { "⌥⌘F" } else { "Ctrl+Alt+F" })
            .expanded(c.from_open)
            // Out of the Tab order, as Cc Bcc is (W6: Tab from To landed here, not on Subject, as
            // Superhuman's To, Subject, message); its keys and a press reach it, and a screen
            // reader finds it.
            .tab_index(-1)
            // On To's line: "from" before it, and as wide as it can spare.
            .child(corner_words(k, "from".to_owned()))
            .child(text(shown).font(ty::UI).color(i.faint).group_color(i.dim).truncate().shrink().a11y_hidden())
            .child(icon(&icons::CHEVRON_DOWN, GLYPH).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
            .on_press_tx(|s: &mut S, tx: &mut Tx| toggle_from(s, tx))
            // Down or Up opens it too, as on a Mac pop-up button.
            .on_key(|s: &mut S, k: &KeyEvent, tx: &mut Tx| {
                if matches!(k.key, RKey::Down | RKey::Up) && !k.mods.cmd && !k.mods.alt && !k.mods.ctrl && !s.composer().from_open {
                    toggle_from(s, tx);
                    return true;
                }
                false
            });
        // Room for an address whole (108, O17), and it gives way first when To's line is full.
        pick = Some(button.max_w(340.0).min_w(0.0).shrink());
    }
    // From only when there's a choice (Superhuman's way; round 12's fixed "From" line said
    // what couldn't be changed), always at the end of To's line: on an empty Bcc row it read as
    // a Bcc (95).
    let pick_inline = pick;
    let trailing = |more: Option<El>, from: Option<El>| -> Option<El> {
        match (more, from) {
            (None, None) => None,
            (more, from) => Some(row().items_start().min_w(0.0).shrink().children(from).children(more)),
        }
    };
    // No rules between the rows: 4 between them, the block pulled 8 towards the card's top.
    let mut fields = col().key("compose-fields").w_full().gap(ROW_GAP).mt(-HEADER_PULL);
    if recipients_folded(c) {
        // A reply: who it goes to on one line, a press (or ⇧⌘O, or Tab to it and Return) opens
        // the rows. Cc Bcc and From stay at its end.
        fields = fields.child(recipients_line::<S>(k, mail, d, trailing(more, pick_inline)));
    } else if f.show_cc {
        // Bcc on its own row once asked for (or holding someone); beside a Cc a reply all
        // brought, a quiet "Bcc" at the end of Cc's row asks for it (out of the Tab order, as
        // Cc Bcc is; ⌥⌘B too).
        let bcc = bcc_shown(d);
        let ask_bcc = (!bcc).then(|| {
            corner(k, "compose-show-bcc", "Add Bcc")
                .help("Add Bcc")
                .shortcut_hint(crate::words::bcc_key_hint())
                .mr(-CORNER_PAD[1])
                .tab_index(-1)
                .child(corner_words(k, "Bcc".to_owned()))
                .on_press_tx(|s: &mut S, tx: &mut Tx| show_cc(s, Field::Bcc, tx))
        });
        fields = fields
            .child(recipients::<S>(k, mail, c, Field::To, "To", trailing(more, pick_inline)))
            .child(recipients::<S>(k, mail, c, Field::Cc, "Cc", ask_bcc));
        if bcc {
            fields = fields.child(recipients::<S>(k, mail, c, Field::Bcc, "Bcc", None));
        }
    } else {
        fields = fields.child(recipients::<S>(k, mail, c, Field::To, "To", trailing(more, pick_inline)));
    }
    // From an address it can't send from (not verified, or gone from the account): said here,
    // with the address as it is; never swapped for another without a word (round 16).
    if let Some(why) = crate::compose::unusable(mail.directory(), &d.account, &f.from) {
        fields = fields.child(row().key("compose-from-unusable").role("status").label(crate::words::unusable_line(&f.from, why)).w_full().pl(LABEL_W + CHIP_PAD[3]).child(text(crate::words::unusable_line(&f.from, why)).font(ty::UI).color(i.danger).wrap().w_full()));
    }
    if senders.len() > 1 {
        if c.from_open {
            // A list the arrows and type-ahead move through; Return or Space picks; Escape closes
            // it alone and gives the keys back to the From button.
            // Letters typed move to the address whose leading part (its domain when the part before
            // the @ is shared) starts so: "post" finds postbox.example among six jordan@ addresses.
            let choices: Vec<(String, String)> = senders.iter().map(|(account, address, label)| (crate::compose::list_label(mail.directory(), account, address, label).0.to_lowercase(), address.clone())).collect();
            let mut list = col().key("from-choices").role("listbox").label("From").focus_group().pl(LABEL_W).gap(2.0).on_key(move |s: &mut S, k: &KeyEvent, tx: &mut Tx| {
                if k.key == RKey::Escape {
                    s.compose_from_open();
                    move_keys(s, tx, "compose-from-pick".to_owned());
                    return true;
                }
                if let RKey::Text(t) = &k.key
                    && !k.mods.cmd && !k.mods.ctrl && !k.mods.alt
                    && t.chars().all(|ch| !ch.is_whitespace())
                {
                    let typed = s.compose_from_typed(t);
                    let hit = choices.iter().find(|(lead, _)| lead.starts_with(&typed)).or_else(|| choices.iter().find(|(_, a)| a.to_lowercase().starts_with(&typed)));
                    if let Some((_, address)) = hit {
                        tx.focus(format!("compose-from-{address}"), true);
                    }
                    return true;
                }
                false
            });
            // Each account's addresses together under its name, when there's more than one (113).
            let grouped = senders.iter().any(|(a, _, _)| *a != senders[0].0);
            let unusable = crate::compose::unusable_senders(mail.directory(), d);
            // Addresses it can't send from yet: shown in their account's group, with why, never
            // chosen (round 16).
            let unusable_rows = |account: &str| -> Vec<El> {
                unusable.iter().filter(|(a, _, _)| a == account).map(|(_, address, why)| {
                    let reason = crate::words::unusable_short(why);
                    row().key(format!("compose-from-unusable-{address}")).role("option").label(format!("{address}, {reason}")).disabled(true).h(32.0).px(CHIP_PAD[3]).gap(12.0).center_y().child(text(address.clone()).font(ty::UI).color(i.faint).truncate().shrink().a11y_hidden()).child(text(reason).font(ty::META).color(i.faint).a11y_hidden())
                }).collect()
            };
            let mut last: Option<String> = None;
            for (account, address, label) in senders {
                if last.as_deref().is_some_and(|l| l != account) {
                    list = list.children(unusable_rows(last.as_deref().unwrap_or_default()));
                }
                if grouped && last.as_deref() != Some(account.as_str()) {
                    let name = crate::compose::account_name(mail.directory(), &account);
                    list = list.child(row().key(format!("from-group-{account}")).role("heading").label(name.clone()).h(24.0).px(CHIP_PAD[3]).pt(if last.is_some() { 6.0 } else { 0.0 }).center_y().child(text(name).font(ty::META).color(i.faint).truncate().a11y_hidden()));
                }
                last = Some(account.clone());
                let on = account == d.account && address.eq_ignore_ascii_case(&f.from);
                let (lead, whole) = crate::compose::list_label(mail.directory(), &account, &address, &label);
                let choice = row()
                    .key(format!("compose-from-{address}"))
                    .role("option")
                    .label(whole.as_ref().map_or_else(|| lead.clone(), |w| format!("{lead}, {w}")))
                    .checked(on)
                    .focusable(true)
                    .focus_selected(on)
                    .h(32.0)
                    .px(CHIP_PAD[3])
                    .center_y()
                    .radius(theme::radius::ROW)
                    .fill(if on { i.list_cursor } else { rune::Color::TRANSPARENT })
                    .hover_motion(theme::motion::FADE, theme::motion::FADE).cursor(rune::Cursor::Pointer)
                    .gap(12.0)
                    .child(text(lead).font(ty::UI).color(if on { i.text } else { i.muted }).a11y_hidden())
                    // Quiet words on the cursor's fill take `dim` (`faint` is under AA there).
                    .children(whole.map(|w| text(w).font(ty::UI).color(if on { i.dim } else { i.faint }).truncate().shrink().a11y_hidden()))
                    .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                        s.compose_from(account.clone(), address.clone());
                        // The keys go back to the From button, as on a pop-up button, even when
                        // the draft moved to another account and opened again.
                        for f in FIELDS {
                            s.compose_edit(f).focused = false;
                        }
                        move_keys(s, tx, "compose-from-pick".to_owned());
                    });
                list = list.child(k.interactive(choice));
            }
            if let Some(l) = last.as_deref() {
                list = list.children(unusable_rows(l));
            }
            fields = fields.child(list);
        }
    }
    // Spelling is marked in what the person writes (71): the message, and a subject once it isn't
    // what was filled in ("Fwd: …"); never in addresses or the quoted original. The fields' menu
    // turns it off and on.
    let spell = mail.settings().spellcheck;
    // A new message and a forward name their subject; a reply keeps its conversation's.
    if matches!(d.mode, Mode::New | Mode::Forward) {
        // As tall as its row, so the field's bounds are the row's.
        // Superhuman's: the rows' 14/20 at 600 in the 80 tone, on the label column's edge.
        let subject = rune::text_input(&c.subject, ty::FIELD)
            .key("compose-field-subject")
            .single_line()
            .grow(1.0)
            // A long subject scrolls inside the field rather than pushing past the composer.
            .min_w(0.0)
            .shrink()
            .color(i.name)
            .placeholder("Subject", i.faint)
            .caret(i.text, k.selection())
            .label("Subject")
            .spellcheck(spell && c.subject.text != f.given_subject)
            .on_edit(|s: &mut S| s.compose_edit(Field::Subject))
            .on_input_change(|s: &mut S, tx: &mut Tx| s.compose_edited(Field::Subject, tx))
            .on_input_key(keys::<S>(Field::Subject))
            .on_input_paste(attachment_paste::<S>)
            // An Arabic or Hebrew subject reads right to left (one line: its first strong letter).
            .dir_by_paragraph();
        fields = fields.child(row().key("compose-subject").role("presentation").w_full().pt(SUBJECT_TOP).child(subject));
    }
    let body = rune::text_input(&c.body, look.body)
        .key(BODY_KEY)
        .w_full()
        .color(i.body)
        .placeholder(match d.mode { Mode::New => "Write your message", Mode::Forward => "Add a note", Mode::Reply | Mode::ReplyAll => "Write your reply" }, i.faint)
        // The signature put there for them reads as the app's, in the secondary tone, until
        // they change it; then it's their words like the rest (86). It stays plain text in the
        // field, edited as any other line.
        .spans(signature_tone(&c.body.text, &f.signature, i.muted))
        .caret(i.text, k.selection())
        .label("Message")
        // Nothing typed yet, only the signature put there for them: nothing of theirs to mark.
        .spellcheck(spell && !c.body.text.strip_suffix(f.signature.as_str()).filter(|_| !f.signature.is_empty()).unwrap_or(&c.body.text).trim().is_empty())
        .on_edit(|s: &mut S| s.compose_edit(Field::Body))
        .on_input_change(|s: &mut S, tx: &mut Tx| s.compose_edited(Field::Body, tx))
        .on_input_key(keys::<S>(Field::Body))
        // Return breaks the line, as in any mail composer (Rune's multi-line field submits on it).
        .on_submit(new_line::<S>(Field::Body))
        // Formatted text pastes as its words (the field keeps none of the formatting); a file or
        // an image says, in one line, what can't be done yet.
        .on_input_paste(|s: &mut S, content: &rune::ClipboardContent, tx: &mut Tx| {
            attachment_paste(s, content, tx)
        })
        // Each paragraph in its own direction, as the system's text fields do: a reply written
        // in Arabic or Hebrew lines up on the right, a Latin line under it on the left.
        .dir_by_paragraph();
    // The message grows with its text, with no viewport of its own: the reader (or the new
    // message's page) scrolls to follow the caret, as a browser does for a growing textarea.
    // Short: five lines to start (the field brought into view with the keys leaves four above
    // the foot held at the pane's edge) (73).
    let body_min = if short { 5.0 * look.body.line_px() } else { body_min };
    // 20 under the header; a reply's 0 under its one line, 12 under its rows (spec-gaps 5.3).
    let reply = matches!(d.mode, Mode::Reply | Mode::ReplyAll);
    let body_top = if !reply { BODY_TOP } else if recipients_folded(c) { 0.0 } else { BODY_TOP_REPLY };
    let mut writing = col().key("compose-writing").w_full().gap(8.0).pt(body_top).child(body.min_h(body_min).animate_edit_layout());
    // In a short window the files are one line beside Send ("3 files") until it's pressed (73).
    let files_folded = short && !f.attachments.is_empty() && !c.files_all;
    if !f.attachments.is_empty() && !files_folded {
        writing = writing.child(files_list::<S>(k, mail, c, d));
    }
    // A forward begun before its message's parts were known: its files are on their way (4W4).
    if c.files_wait.is_some() {
        writing = writing.child(row().key("compose-files-wait").w_full().h(36.0).center_y().child(text("Getting the files from the forwarded message…").font(ty::UI).color(i.muted).role("status")));
    }
    let mut quote_in_foot = None;
    if !f.quote.is_empty() {
        let open = f.show_quote;
        let words = if open { "Hide quoted text" } else { "Show quoted text" };
        // The original folded behind one quiet "…", as the reader folds it (a 24 pt target, the
        // chip's fill once open); its name in the tooltip and to VoiceOver.
        let toggle = row()
            .key("compose-quote-toggle")
            .role("button")
            .label(words)
            .help(words)
            .expanded(open)
            .min_w(QUOTE_TARGET)
            .h(QUOTE_TARGET)
            .center()
            .focusable(true)
            .focus_ring(2.0, 1.0, i.bar)
            .hover_group()
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .child(row().h(16.0).px(3.0).center().radius(theme::radius::ROW).fill(if open { i.chip } else { rune::Color::TRANSPARENT }).child(text("…").font(ty::UI_MEDIUM).color(i.faint).group_color(i.dim)).a11y_hidden())
            .on_press_tx(|s: &mut S, tx: &mut Tx| {
                s.compose_toggle(false);
                tx.scroll_into_view(AREA_KEY);
            });
        // Short (6R6): the toggle rides in the foot beside Discard, where Send never covers it.
        if short {
            quote_in_foot = Some(toggle);
        } else {
            writing = writing.child(row().ml(-4.0).child(toggle));
        }
        if open {
            let quote_font = if look.body.size < theme::reading::BODY.size { theme::reading::QUOTE_NARROW } else { theme::reading::QUOTE };
            let quote = rune::text_input(&c.quote, quote_font)
                .key("compose-quote")
                .w_full()
                .color(i.muted)
                .caret(i.text, k.selection())
                .label("Quoted text")
                .spellcheck(false)
                .on_edit(|s: &mut S| s.compose_edit(Field::Quote))
                .on_input_change(|s: &mut S, tx: &mut Tx| s.compose_edited(Field::Quote, tx))
                .on_input_key(keys::<S>(Field::Quote))
                .on_submit(new_line::<S>(Field::Quote))
                .on_input_paste(attachment_paste::<S>)
                .dir_by_paragraph();
            writing = writing.child(row().w_full().child(el().w(2.0).h_full().fill(i.rule).mr(14.0).a11y_hidden()).child(col().grow(1.0).min_w(0.0).child(quote.min_h(3.0 * quote_font.line_px()).animate_edit_layout())));
        }
    }
    // A reply is a message card in the conversation's column, under the message it answers, its
    // words on the messages' text edge, Send at its foot; a new message is the same card under its
    // title (`new_page`). It is there in the frame it's asked for, as Superhuman's inline reply (no
    // expand, no fade), the conversation gliding to show it (`App::glide_to_reply`). A phone keeps
    // its page with no card.
    let card = (d.thread.is_some() || mail.composing_new()) && !theme::frame::phone();
    let ground = if card { i.card } else { i.page };
    let doc = col().key("compose").role("group").label(d.mode.name()).w_full();
    // What the person should know before sending that isn't a problem ("…will go as a new
    // message"): in a short window, once above the fields, not as a second foot under Send.
    let (line_top, line_foot) = match c.line.as_ref() {
        Some((_, false)) if short => (c.line.as_ref(), None),
        other => (None, other),
    };
    let doc = doc.children(server_bar::<S>(k, d)).children(line_top.map(|(line, _)| text(line.clone()).key("compose-line").font(ty::UI).color(i.faint).wrap().w_full().pb(6.0))).child(fields).child(writing);
    // Send stays with the writing, just under it as it grows, and holds to the pane's foot once
    // the message reaches it.
    // Why it didn't send, in full, with Send where the eye already is: the foot holds to the
    // pane's bottom edge, so the line is never below the window. It wraps under the actions
    // rather than being cut short.
    let line = line_foot.map(|(line, problem)| text(line.clone()).key("compose-line").font(ty::UI).color(if *problem { i.danger } else { i.faint }).wrap().w_full().pb(ACTIONS_FOOT));
    // Where the words are kept, quietly, once they've been saved (6W9): "Saved on this Mac"
    // until the account's server has them. Not in a short window, where the foot is full.
    let saved_word = (d.engine && !short && d.revision > 0 && !d.is_empty()).then(|| text(crate::words::draft_saved(crate::compose::on_server(d), c.saved_on.as_deref())).key("compose-saved").font(ty::UI).color(i.faint).mr(GLYPHS_APART - 2.0 * HIT));
    // On a phone the actions fill their line: it goes over them.
    let (saved_over, saved_word) = if theme::frame::phone() { (saved_word, None) } else { (None, saved_word) };
    // Superhuman's foot: a divider 16 under the message, then Send and the other actions as words
    // on the left (22 apart), 20 under it and 16 over the card's foot; 12 pt glyphs at the right
    // (30 apart), Attach, then a group bar, then Discard last.
    let words = row()
        .gap(WORDS_APART - 2.0 * HIT)
        .ml(-HIT)
        .center_y()
        .child(send_button::<S>(k))
        .children(d.engine.then(|| later_button::<S>(k, c.later_open)))
        .children(quote_in_foot)
        .children(crate::parts::followup::compose_word::<S>(k, mail, c));
    let glyphs = row()
        .gap(GLYPHS_APART - 2.0 * HIT)
        .mr(-HIT)
        .center_y()
        .children(saved_word)
        .children(files_folded.then(|| files_line::<S>(k, f.attachments.len())))
        .child(attach_button::<S>(k))
        .child(el().w(GROUP_BAR[0]).h(GROUP_BAR[1]).mx(GROUP_GAP - (GLYPHS_APART - 2.0 * HIT)).radius(theme::radius::BAR).fill(i.list_cursor).a11y_hidden())
        .child(discard_button::<S>(k));
    let actions = row().key("compose-actions").w_full().mt(ACTIONS_TOP).mb(ACTIONS_FOOT).center_y().child(words).child(el().grow(1.0)).child(glyphs);
    let foot = col()
        .key("compose-foot")
        .w_full()
        .pt(DIVIDER_TOP)
        .fill(ground)
        .child(el().key("compose-divider").w_full().h(1.0).fill(i.divider).a11y_hidden())
        .children((d.engine && c.later_open).then(|| later_row::<S>(k, mail, c).mt(ACTIONS_TOP)))
        .children(crate::parts::write::line::<S>(k, mail, c).map(|l| l.mt(ACTIONS_TOP)))
        .children(crate::parts::snippets::offer::<S>(k, mail, c).map(|l| l.mt(ACTIONS_TOP)))
        .children(saved_over.map(|w| w.mt(ACTIONS_TOP)))
        .child(actions)
        .children(line);
    // Held to the pane's foot once the message reaches it, but not while the conversation glides
    // to a reply just opened: the foot alone showed at the window's edge with the card under it.
    let foot = if c.gliding() { foot } else { foot.sticky_bottom(0.0) };
    // The composer's end, below the foot: brought into view while writing at the message's end,
    // so the last line shows above the foot held at the pane's edge.
    let end = el().key(END_KEY).w_full().h(0.0).a11y_hidden();
    // A new message's card is a little over half the window to start, Send at its foot inside it
    // (O16: Send sat at the window's foot, far under the message's first lines), growing with the
    // words; a reply's is at least 162 tall and as tall as its words, a short window's too (B1),
    // under the message it answers.
    let page = d.thread.is_none() || mail.composing_new();
    let room = if page { (theme::frame::body() * NEW_TALL).min(page_room(mail) - NEW_TITLE).max(0.0) } else { 0.0 };
    // Where the caret is, with the foot's height under it: what a phone's keyboard coming up
    // brings into view.
    let area = c.drawn.get();
    let caret = theme::frame::caret().map(|at| el().key(CARET_KEY).absolute(0.0, at[1] - area[1]).w(1.0).h(at[3] + 104.0).a11y_hidden());
    // Filling a page (a new message): the room between the message and
    // Send puts the caret in the message.
    let filler = (room > 0.0).then(|| el().grow(1.0).cursor(rune::Cursor::Text).on_press_tx(|s: &mut S, _tx: &mut Tx| s.compose_edit(Field::Body).focused = true).a11y_hidden());
    // Files dragged over it: the card covered at 80% in the page's colour with a dashed edge, and
    // what letting go does in its middle (spec-gaps 5.6).
    let drop = c.drop_over.then(|| {
        row()
            .key("compose-drop-zone")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .radius(theme::radius::ROW)
            .fill(k.alpha(i.page, DROP_COVER))
            .border(DROP_EDGE, i.strong)
            .border_dash(DROP_DASH[0], DROP_DASH[1])
            .child(text("Drop to attach").key("compose-drop").font(ty::KEY).color(i.strong).role("status").label("Drop to attach"))
    });
    // Grown only while filling a page: `grow(0.0)` isn't "don't grow" but a flex basis of 0 that
    // may shrink, which held a reply's card to its 162 floor with the foot under it spilling out
    // (Draft with OpenCode's change line and what went wrong, over Send).
    let content = col().key(CARD_KEY).w_full().child(doc).children(filler).child(foot);
    let content = if room > 0.0 { content.grow(1.0) } else { content };
    let mut writing_area = if card {
        message_card(k, look, content).min_h(if page { room } else { REPLY_MIN })
    } else if mail.composing_new() || d.thread.is_some() {
        // A phone: the page as today, its words on the messages' text edge.
        content.px(crate::parts::thread::card_slot(look).1).pt(8.0).pb(4.0).mt(4.0).fill(i.page)
    } else {
        content
    };
    writing_area = writing_area
        .children(drop)
        // Files dragged from Finder anywhere over it are attached.
        .on_drop_hover(|s: &mut S, over: bool, _tx: &mut Tx| {
            let c = s.compose_mut();
            if c.drop_over != over {
                c.drop_over = over;
                c.revision += 1;
            }
        })
        .on_drop_files(|s: &mut S, files: &[std::path::PathBuf], tx: &mut Tx| {
            s.compose_mut().drop_over = false;
            s.compose_attach(files, tx)
        });
    // The card fills the slot it's given: the reader's card slot (a reply's under the
    // conversation, a new message's in `new_page`), so it has a message card's edges at every width.
    let placed = writing_area.w_full();
    let placed = if card && room > 0.0 { placed.grow(1.0) } else { placed };
    // Opening and closing are at once: no fade or slide of its own (Superhuman's).
    col().key(AREA_KEY).w_full().min_h(room).transition(rune::Transition::none()).child(placed).child(end).children(caret).drawn_rect_into(&c.drawn).on_key(cycle::<S>).on_spellcheck(spell, |s: &mut S, on: bool, tx: &mut Tx| s.send(Event::SetSpellcheck(on), tx))
}

/// The reply's card.
pub const CARD_KEY: &str = "compose-card";

/// How fast a sent reply's words travel from the card to their place in the conversation
/// (`Tx::launch`): Superhuman's draft becomes its sent card in about 125 ms; everything else
/// about opening, closing and sending a reply lands in the first frame.
pub const LAUNCH: rune::Spring = rune::Spring::new(0.15, 0.0);

/// Where the account has this draft, when something happened to it elsewhere (round 8's draft
/// sync): changed on another device (both kept; neither choice loses a word), deleted there, or
/// sent from there while it was open here (it can't be sent again). One line, above the fields.
fn server_bar<S: Host>(k: &Kit, d: &crate::compose::Draft) -> Option<El> {
    use inbox_api::DraftServer as Ds;
    let i = theme::ink(k.dark);
    let (words, buttons): (&str, Vec<El>) = match &d.server {
        Ds::Conflict { .. } => (
            crate::words::DRAFT_CHANGED_ELSEWHERE,
            vec![
                small_button::<S>(k, "draft-keep-this", "Keep this one", |s: &mut S, _| s.compose_keep_this()),
                small_button::<S>(k, "draft-open-other", "Open the other", |s: &mut S, tx| s.compose_open_other(tx)),
            ],
        ),
        Ds::DeletedElsewhere => (crate::words::DRAFT_DELETED_ELSEWHERE, vec![small_button::<S>(k, "draft-keep-it", "Keep it", |s: &mut S, _| s.compose_keep_this())]),
        Ds::SentElsewhere => (crate::words::DRAFT_SENT_ELSEWHERE, vec![]),
        _ => return None,
    };
    Some(
        row()
            .key("compose-server")
            .role("status")
            .label(words.to_owned())
            .w_full()
            .min_h(40.0)
            .py(6.0)
            .gap(10.0)
            .center_y()
            .flex_wrap()
            .child(text(words).font(weight(ty::UI, 560.0)).color(i.text).wrap().shrink().min_w(0.0).a11y_hidden())
            .children(buttons),
    )
}

fn small_button<S: Host>(k: &Kit, key: &str, label: &str, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    k.interactive(
        row()
            .key(key.to_owned())
            .role("button")
            .label(label.to_owned())
            .h(28.0)
            .px(10.0)
            .center()
            .radius(theme::radius::ROW)
            .fill(i.chip)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.bar)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .child(text(label.to_owned()).font(ty::UI).color(i.text).a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| act(s, tx)),
    )
}

/// The files as one line beside Send in a short window ("3 files"); a press shows their rows.
fn files_line<S: Host>(k: &Kit, n: usize) -> El {
    let i = theme::ink(k.dark);
    let words = crate::words::plural(n, "{n} file", "{n} files");
    row()
        .key("compose-files-line")
        .role("button")
        .label(format!("{words} attached, show them"))
        .padding(HIT)
        .my(-HIT)
        .gap(6.0)
        .center_y()
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(icon(&icons::PAPERCLIP, GLYPH).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
        .child(text(words).font(ty::UI_MEDIUM).color(i.faint).group_color(i.dim).a11y_hidden())
        .child(underline(k, HIT))
        .on_press_tx(|s: &mut S, tx: &mut Tx| {
            s.compose_all_files();
            tx.scroll_into_view(FILES_KEY);
        })
}

const FILES_KEY: &str = "compose-files";

/// Up to this many files show their rows at once; past it the first few and "Show all".
const FILES_MANY: usize = 8;
const FILES_FEW: usize = 6;
/// A file's tile: the reader's (spec 2.3: 154 x 102.66 at 640, `margin 0 4 8`), the list's margin
/// in the composer 4 / 0 / 4 / 4 (spec-gaps 5.6).
const TILE_W: f32 = 154.0;
const TILE_H: f32 = 103.0;
const TILE_GAP: f32 = 8.0;
const TILE_PAD: f32 = 8.0;
const TILES_MARGIN: f32 = 4.0;

/// The files going with the draft, under the message, as the reader's tiles: a picture fills its
/// tile, another file shows its name and its kind and size (or that it moved, changed or is
/// empty), each with a way to take it off; then, when it matters, their size together against
/// what the provider takes.
fn files_list<S: Host>(k: &Kit, mail: &Mail, c: &Composer, d: &crate::compose::Draft) -> El {
    use crate::compose::{FileNow, Source};
    use crate::parts::thread::{file_size, kind};
    let i = theme::ink(k.dark);
    let all = &d.fields.attachments;
    let shown = if all.len() <= FILES_MANY || c.files_all { all.len() } else { FILES_FEW };
    let mut list = col().key(FILES_KEY).w_full().gap(4.0).role("list").label(crate::words::plural(all.len(), "{n} attachment", "{n} attachments"));
    let mut tiles = row().key("compose-tiles").w_full().gap(TILE_GAP).flex_wrap().mt(TILES_MARGIN).mb(TILES_MARGIN).ml(TILES_MARGIN);
    for (n, a) in all.iter().enumerate().take(shown) {
        let now = c.files_now.get(n).copied().unwrap_or(FileNow::Here);
        let (what, glyph) = kind(&a.mime, &a.name);
        let size = if a.bytes == 0 { "Empty file".to_owned() } else { file_size(a.bytes) };
        let (meta, bad) = match now {
            FileNow::Gone => ("Moved or deleted since it was attached".to_owned(), true),
            FileNow::Changed(b) => (format!("Changed since it was attached · now {}", if b == 0 { "empty".to_owned() } else { file_size(b) }), false),
            FileNow::Here => (format!("{what} · {size}"), false),
        };
        // An account's file: the engine's copy being taken, fetched from the original, or failed.
        let (meta, bad) = match (&a.engine, a.token) {
            (None, Some(_)) => ("Attaching…".to_owned(), false),
            (Some(e), _) => match &e.state {
                inbox_api::AttachState::Fetching { received, total: Some(t) } if *t > 0 => (crate::words::fill("Getting it from the original… {pct}%", &[("pct", &(received * 100 / t).to_string())]), false),
                inbox_api::AttachState::Fetching { .. } => ("Getting it from the original…".to_owned(), false),
                inbox_api::AttachState::Failed { .. } => ("Couldn't be fetched from the original".to_owned(), true),
                inbox_api::AttachState::Ready => (meta, bad),
            },
            _ => (meta, bad),
        };
        // The tile's own line: its kind and size, or what's happening to it; where it came from is
        // in its name for VoiceOver and its tooltip.
        let caption = meta.clone();
        // A forward's files are the original's; a continued draft's (its parts, too) the saved draft's.
        let meta = match (&a.source, d.mode) {
            (Source::Forwarded { .. }, crate::compose::Mode::Forward) => format!("From the forwarded message · {meta}"),
            (Source::Forwarded { .. }, _) => format!("From the saved draft · {meta}"),
            _ => meta,
        };
        let thumb = (a.is_picture() && now != FileNow::Gone).then(|| a.path()).flatten().and_then(|p| mail.files().thumb(p, &a.mime, a.bytes));
        let name = a.name.clone();
        // Its remove button at the tile's corner, on the chip's fill so it reads over a picture.
        let remove = row()
            .key(format!("compose-file-{n}-remove"))
            .role("button")
            .label(format!("Remove {name}"))
            .help(format!("Remove {name}"))
            .size(QUOTE_TARGET, QUOTE_TARGET)
            .pin(None, Some(4.0), Some(4.0), None)
            .center()
            .radius(QUOTE_TARGET / 2.0)
            .fill(i.chip)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.bar)
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .child(icon(&icons::CLOSE, 10.0).color(i.name).a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.compose_unattach(n, tx));
        // On the chip's fill the quiet words take the 80 tone (`faint` and the danger red are
        // under AA there); a file with a problem says so in its words and its danger edge.
        let face = match thumb {
            Some((px, [w, h])) => {
                let s = (TILE_W / w).max(TILE_H / h);
                el().size(TILE_W, TILE_H).center().child(el().size((w * s).round(), (h * s).round()).pixels(&px)).a11y_hidden()
            }
            None => col()
                .size(TILE_W, TILE_H)
                .padding(TILE_PAD)
                .pr(QUOTE_TARGET + 4.0)
                .child(text(a.name.clone()).font(ty::UI_MEDIUM).color(i.text).wrap().max_lines(3).a11y_hidden())
                .child(el().grow(1.0))
                .child(row().w_full().gap(6.0).center_y().child(icon(glyph, GLYPH).color(i.name)).child(text(caption).font(ty::UI).color(i.name).truncate().shrink().min_w(0.0)).a11y_hidden())
                .a11y_hidden(),
        };
        let mut tile = el()
            .key(format!("compose-file-{n}"))
            .role("listitem")
            .label(format!("{}, {meta}", a.name))
            .help(format!("{}: {meta}", a.name))
            .size(TILE_W, TILE_H)
            .radius(theme::radius::CARD)
            .clip_rounded(theme::radius::CARD)
            .fill(i.chip)
            .child(face)
            .child(remove);
        if bad {
            tile = tile.border(1.0, i.danger);
        }
        tiles = tiles.child(tile);
    }
    list = list.child(tiles);
    if shown < all.len() {
        let words = crate::words::plural(all.len(), "Show all {n} file", "Show all {n} files");
        let more = row()
            .key("compose-files-all")
            .role("button")
            .label(words.clone())
            .padding(HIT)
            .my(-HIT + 4.0)
            .ml(-HIT)
            .center()
            .focusable(true)
            .no_focus_ring()
            .hover_group()
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .child(text(words).font(ty::UI_MEDIUM).color(i.faint).group_color(i.dim).a11y_hidden())
            .child(underline(k, HIT))
            .on_press_tx(|s: &mut S, _tx: &mut Tx| s.compose_all_files());
        list = list.child(row().child(more));
    }
    if let Some((line, over)) = files_total(mail, c, d) {
        list = list.child(text(line).key("compose-files-total").font(ty::UI).color(if over { i.danger } else { i.faint }).wrap().w_full());
    }
    list
}

/// The message's size when it matters: two or more files past 5 MB, or near or over what one
/// message can carry at the account's provider. The size is what is sent (files grow by a third
/// in base64), against the provider's limit on the whole message (7R6: the meter counted the
/// file, 20.0 MB "of 25.0 MB", while 28.7 MB went).
fn files_total(mail: &Mail, c: &Composer, d: &crate::compose::Draft) -> Option<(String, bool)> {
    use crate::compose::MB;
    let total = c.files_bytes();
    let account = mail.directory().account(&d.account);
    let files_limit = account.and_then(|a| a.send_limit);
    let limit = account.and_then(crate::compose::sent_limit);
    let sent = crate::compose::sent_size(total, c.body.text.len() + d.fields.quote.len());
    let size = crate::parts::thread::file_size(sent);
    // Whole sentences, one per case, with sizes as values (translatable; no glued parts).
    let Some(limit) = limit else {
        return (d.fields.attachments.len() > 1 && total >= 5 * MB).then(|| (crate::words::fill("{size} in all.", &[("size", &crate::parts::thread::file_size(total))]), false));
    };
    let max = crate::parts::thread::file_size(limit);
    // Over either of the provider's limits (the files' own, or the whole message as sent).
    if sent > limit || files_limit.is_some_and(|f| total > f) {
        return Some((crate::words::fill("{size} as sent: over the {max} this account can send in one message, so the server won't take it. Remove some files, or send them in two messages.", &[("size", &size), ("max", &max)]), true));
    }
    // Past half of it a message is big enough to say its size.
    let near = sent * 2 >= limit;
    let several = d.fields.attachments.len() > 1 && total >= 5 * MB;
    (near || several).then(|| (crate::words::fill("{size} as sent, of the {max} this account can send in one message.", &[("size", &size), ("max", &max)]), false))
}

/// Opens the Attach dialog (the Attach button, ⇧⌘A); the file picked joins the draft.
pub fn attach_dialog<S: Host>(_s: &mut S, tx: &mut Tx) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tx;
        return crate::web::pick();
    }
    #[cfg(not(target_arch = "wasm32"))]
    attach_panel::<S>(tx);
}

#[cfg(not(target_arch = "wasm32"))]
fn attach_panel<S: Host>(tx: &mut Tx) {
    let options = rune::FileDialogOptions { title: "Attach File".to_owned(), directory: None, file_name: None, filters: Vec::new() };
    tx.open_file(options, |s: &mut S, result: rune::FileDialogResult, tx: &mut Tx| match result {
        Ok(Some(path)) => s.compose_attach(&[path], tx),
        Ok(None) => {}
        // The system's reason stays out of it (it reads as code); what to do is the same.
        Err(_) => s.compose_line("The Attach window couldn't open. Try again in a moment."),
    });
}

/// ⇧⌘A, wherever the keys are in the composer.
fn is_attach(k: &KeyEvent) -> bool {
    k.mods.shift && k.is_command('a')
}

/// A glyph action at the foot's end: a 12 pt glyph at the glyph tone, 50% under the pointer
/// (150 ms), its target padded 10 round it, the keys' underline under it; its name and keys in
/// the tooltip.
fn foot_icon<S: Host>(k: &Kit, key: &str, label: &str, help: &str, glyph: &'static rune::Icon, act: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let pad = if theme::frame::touch() { ((theme::frame::target() - GLYPH) / 2.0).max(HIT) } else { HIT };
    row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(help.to_owned())
        .padding(pad)
        .my(-pad)
        .center()
        .focusable(true)
        .no_focus_ring()
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(icon(glyph, GLYPH).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
        .child(underline(k, pad))
        .on_press_tx(move |s: &mut S, tx: &mut Tx| act(s, tx))
}

fn attach_button<S: Host>(k: &Kit) -> El {
    foot_icon::<S>(k, "compose-attach", "Attach a file", if crate::keys::mac() { "Attach a file (⇧⌘A)" } else { "Attach a file (Ctrl+Shift+A)" }, &icons::PAPERCLIP, |s: &mut S, tx: &mut Tx| attach_dialog(s, tx))
}

/// Discard: the draft goes (Undo in the notice brings it back).
fn discard_button<S: Host>(k: &Kit) -> El {
    foot_icon::<S>(k, "compose-discard", "Discard", if crate::keys::mac() { "Discard draft (⇧⌘,)" } else { "Discard draft (Ctrl+Shift+,)" }, &icons::TRASH, |s: &mut S, tx: &mut Tx| s.send(Event::DiscardDraft, tx))
}

/// Return in the message or the quoted text: a line break where the caret is.
fn new_line<S: Host>(f: Field) -> impl Fn(&mut S, &mut Tx) + 'static {
    move |s: &mut S, tx: &mut Tx| {
        s.compose_edit(f).insert("\n");
        s.compose_edited(f, tx);
    }
}

/// Files or a picture pasted into any of the composer's fields (Finder's copied files come
/// with their names as text too): they're attached. False for anything else, which the field
/// pastes as it does.
fn attachment_paste<S: Host>(s: &mut S, content: &rune::ClipboardContent, tx: &mut Tx) -> bool {
    if !content.files().is_empty() {
        s.compose_attach(content.files(), tx);
        return true;
    }
    if content.text().trim().is_empty()
        && let Some(picture) = content.image()
    {
        s.compose_attach_picture(picture.png(), tx);
        return true;
    }
    false
}

/// The new message's room, as last laid out.
const ROOM_KEY: &str = "compose-room";

/// How tall a new message's card is to start, of the pane: Superhuman's is 55 to 66% of the
/// window (O16).
const NEW_TALL: f32 = 0.6;
/// The title row as the reader's subject (spec 2.2): 24 over it, and 16 from it to the card (the
/// reader's 12 under its header and the first card's 4 of air; its own are private to
/// `parts/thread.rs`).
const TITLE_TOP: f32 = 24.0;
const TITLE_FOOT: f32 = 16.0;
/// The room its title row takes above the card: its padding and the 21/32 title.
const NEW_TITLE: f32 = TITLE_TOP + 32.0 + TITLE_FOOT;

/// A new message where the layout shows a conversation, set in the reader's frame
/// (`thread::frame_in`): the reading column where a conversation's is, "New message" where its
/// subject is (the same left edge, top and type), then the message card in the reader's card slot
/// (where a message's card is, as wide), a little over half the pane tall to start, Send at its
/// foot.
pub fn new_page<S: Host>(k: &Kit, mail: &Mail, c: &Composer, look: ReaderLook) -> El {
    use crate::parts::thread;
    let i = theme::ink(k.dark);
    // This frame's pane, the reader's type and column in it, as `thread_view` lays them out.
    let pane = thread::pane();
    let (look, margin) = thread::fitted(look, pane);
    let (at, column) = thread::column_edges(look, pane);
    let f = thread::frame_in(pane);
    // The subject's leading edge (`thread::title_block`): 4rem into the scroller, clear of Back
    // where the gutter is too narrow to hold it.
    let lead = f.left + (4.0 * f.rem).max(2.0 * f.rem + crate::parts::actions::BACK + 8.0 - f.left);
    let title = c.draft.as_ref().map_or("New message", |d| d.mode.name());
    let heading = col().key("new-title").w_full().pl((lead - at).max(0.0)).pt(TITLE_TOP).pb(TITLE_FOOT).child(text(title).font(look.title).color(i.text).wrap().max_lines(2).role("heading").level(1).label(title));
    let doc = col()
        .key("new-message")
        .w(column)
        .pb(foot())
        .child(heading)
        .child(thread::card_slot(look).0.child(area_sized::<S>(k, mail, c, look, BODY_MIN)));
    // Room at the foot for a notice, as the reader keeps (`notice::room`): one never covers the
    // new message's words or Send (6R6).
    col().key(ROOM_KEY).w_full().h_full().min_h(0.0).pb(crate::parts::notice::room(mail)).child(k.scroll_bar(col().key("compose-scroll").w_full().h_full().min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).child(row().w_full().pl(at).pr(margin).child(doc).child(el().grow(1.0).a11y_hidden()))))
}

/// A scheduled message opened from Scheduled: its subject, then the block its conversation
/// shows (who it's to, when it goes, its words, Edit, Send now and Cancel). The keys land on the
/// page (`thread::KEY`); Tab reaches the buttons, Escape goes back to the list.
pub fn scheduled_page<S: Host>(k: &Kit, mail: &Mail, o: &Outgoing, look: ReaderLook) -> El {
    let i = theme::ink(k.dark);
    let [w, _] = rune::memo::layout_size(SCHEDULED_ROOM).unwrap_or([1000.0, 800.0]);
    let (look, margin) = crate::parts::thread::fitted(look, w);
    let subject = o.draft.fields.subject.trim();
    let title = if subject.is_empty() { "(No subject)".to_owned() } else { subject.to_owned() };
    let doc = col()
        .key(format!("scheduled-{}", o.id))
        .w_full()
        .pt(if short() { 12.0 } else { look.top })
        .pb(if short() { 16.0 } else { foot() })
        .gap(if short() { 10.0 } else { 28.0 })
        .child(col().w_full().px(12.0).child(text(title).font(look.title).color(i.text).wrap().role("heading")))
        .children(outgoing::<S>(k, mail, vec![o], look));
    col()
        .key(crate::parts::thread::KEY)
        .label(crate::words::SCHEDULED)
        .focusable(true)
        .no_focus_ring()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(col().key(SCHEDULED_ROOM).w_full().h_full().min_h(0.0).pb(crate::parts::notice::room(mail)).child(k.scroll_bar(col().key("scheduled-scroll").w_full().h_full().min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).child(measured(doc, look.measure, margin)))))
}
const SCHEDULED_ROOM: &str = "scheduled-room";

/// The words of the message on its way `id`, where a sent reply's words land (`Tx::launch`).
pub fn out_body_key(id: u64) -> String {
    format!("out-{id}/out-body")
}

/// "Sending…", with how far a large message has gone up ("Sending… 47%").
pub fn sending_words(progress: Option<(u64, u64)>) -> String {
    match progress {
        Some((s, t)) if t > 0 && s < t => crate::words::fill("Sending… {pct}%", &[("pct", &(s * 100 / t).to_string())]),
        _ => "Sending…".to_owned(),
    }
}

/// A message in its hold, its date slot's words (N1): what its notice says while the notice counts
/// it down ("Sends in 8 s"), so the two step together, else the seconds it has left, or
/// "Undoing…" once Undo has asked for it back; None once the hold is over (then it's going:
/// "Sending…").
pub fn hold_words(mail: &Mail, o: &Outgoing, now_ms: i64) -> Option<String> {
    let SendState::Held { due_ms } = o.state else { return None };
    if o.progress.is_some() {
        return None;
    }
    // Taken back (Z): it says so as its notice does, until its draft is back.
    if o.undoing() {
        return Some(crate::words::UNDOING.to_owned());
    }
    if let crate::mail::Notice::Shown { kind: crate::mail::NoticeKind::Sent, undo: crate::mail::UndoRef::Send(out), text, .. } = mail.notice()
        && *out == o.id
        && crate::words::is_sends_in(text)
    {
        return Some(text.clone());
    }
    // Its notice has stopped counting and says it's going: so does the card, whatever this
    // Mac's clock says of the hold's last moment.
    if matches!(mail.notice(), crate::mail::Notice::Shown { kind: crate::mail::NoticeKind::Sent, text, .. } if text == crate::words::SENDING) && due_ms - now_ms < 1000 {
        return None;
    }
    (due_ms > now_ms).then(|| crate::words::sends_in(((due_ms - now_ms) as u64).div_ceil(1000).max(1)))
}

/// The person's messages on their way in this conversation, after its messages: each drawn as
/// the message its sent copy will be (`thread::outgoing_card`), so the copy takes its place
/// with nothing moving (W5).
pub fn outgoing<S: Host>(k: &Kit, mail: &Mail, list: Vec<&Outgoing>, look: ReaderLook) -> Vec<El> {
    list.into_iter()
        .map(|o| {
            let f = &o.draft.fields;
            // Who it goes to as the person chose them, as the copy's header will name them.
            let people = |list: &[String]| list.iter().map(|t| inbox_api::mail::Person { name: crate::compose::display_name(t).unwrap_or_default(), address: Some(address_of(t).to_owned()) }).collect::<Vec<_>>();
            let (state, problem) = match &o.state {
                SendState::Held { .. } => (hold_words(mail, o, crate::compose::now_ms()).unwrap_or_else(|| sending_words(o.progress)), false),
                SendState::Waiting => (o.why.as_ref().map_or_else(|| "Waiting to send".to_owned(), |(r, n)| crate::words::waiting(r, *n, mail.clock())), o.why.as_ref().is_some_and(|(r, _)| crate::words::waiting_acts(r))),
                SendState::Sent => (mail.clock().time(o.at_ms), false),
                SendState::Unclear => ("Not sure it was sent.".to_owned(), true),
                SendState::NotFound => ("Not sure it was sent: it isn't in Sent.".to_owned(), true),
                SendState::Failed(why) => (why.clone(), true),
                SendState::Scheduled { at_ms } => (o.away.as_ref().map_or_else(|| crate::words::scheduled_line(&mail.clock().when(*at_ms)), |a| crate::words::scheduled_from(&a.mac, &mail.clock().when(*at_ms))), false),
                SendState::Maybe => (crate::words::MAYBE_SENT.to_owned(), true),
                SendState::Relayed { mac } => (crate::words::sending_from(mac), false),
            };
            // Its words in the reading tone, as the copy's will be, once it's going; quieter while
            // it waits for its time or a way to go.
            let muted = matches!(o.state, SendState::Waiting | SendState::Scheduled { .. } | SendState::Relayed { .. });
            let mut under = Vec::new();
            // Going up in chunks: Stop sending brings it back as the draft.
            if o.progress.is_some_and(|(s, t)| s < t) {
                under.push(row().gap(4.0).ml(-10.0).child(button::<S>(k, "stop-sending", "Stop sending", false, None, Event::UndoSend(o.id))));
            }
            // Waiting: it goes by itself when it can; until then it can be taken back to edit
            // (and discarded there).
            // Send later: it waits for its time; it can still be changed, sent now or not sent.
            if matches!(o.state, SendState::Scheduled { .. }) {
                under.push(row().gap(4.0).ml(-10.0).child(button::<S>(k, "edit-scheduled", "Edit", false, None, Event::UndoSend(o.id))).child(button::<S>(k, "send-now", "Send now", false, None, Event::SendNow(o.id))).child(button::<S>(k, "unschedule", "Cancel", false, None, Event::Unschedule(o.id))));
            }
            // Maybe sent already: the person decides (round 17).
            if o.state == SendState::Maybe {
                under.push(row().gap(4.0).ml(-10.0).child(button::<S>(k, "send-anyway", "Send anyway", false, None, Event::SendAgain(o.id))).child(button::<S>(k, "edit-maybe", "Edit", false, None, Event::UndoSend(o.id))));
            }
            if o.state == SendState::Waiting {
                // Try now when the engine is waiting for something that may be back (4W5: offline,
                // a server's backoff); the demo's goes by itself.
                let try_now = o.draft.engine.then(|| button::<S>(k, "try-waiting", "Try now", false, None, Event::TrySend(o.id)));
                under.push(row().gap(4.0).ml(-10.0).children(try_now).child(button::<S>(k, "edit-waiting", "Edit", false, None, Event::UndoSend(o.id))));
            }
            // The engine's "not sure" first looks in Sent; Send again only once it isn't there
            // (it may then arrive twice).
            let again = o.state == SendState::NotFound || (o.state == SendState::Unclear && !o.draft.engine);
            if matches!(o.state, SendState::Unclear | SendState::NotFound) {
                under.push(row().gap(4.0).ml(-10.0).child(button::<S>(k, "check-again", "Check again", false, None, Event::CheckAgain(o.id))).children(again.then(|| button::<S>(k, "send-again", "Send again", false, None, Event::SendAgain(o.id)))));
            }
            crate::parts::thread::outgoing_card::<S>(k, mail, &o.draft.account, look, o.id, &f.from, &people(&f.to), &people(&f.cc), &f.body, &f.quote, state, problem, muted, under)
        })
        .collect()
}

/// "Draft", in the muted ink: a mark, not an alarm.
pub fn draft_word(k: &Kit) -> El {
    text("Draft").key("draft-mark").font(weight(ty::META, 560.0)).color(theme::ink(k.dark).muted)
}
