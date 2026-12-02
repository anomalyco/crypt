//! Actions, once: a conversation's actions,
//! where the open conversation sits in its list ("4 of 27"), Back, and the quick actions a
//! row shows under the pointer.

use inbox_core::{Hotkey, Key};
use inbox_api::Summary;
use rune::{El, Icon, Tx, el, icon, row};
use rune_kit::{Kit, glyphs};

use crate::host::Host;
use crate::icons;
use crate::mail::dir::Rights;
use crate::mail::{Event, Item, Mail};
use crate::theme;

pub struct Action {
    /// The word on the button; it never changes, so nothing shifts when the state does.
    pub word: &'static str,
    /// What a screen reader and the tooltip say.
    pub label: &'static str,
    pub icon: &'static Icon,
    pub key: Hotkey,
    pub event: Event,
}

/// Reply, Archive, Delete, Star and Unread where the account allows them: a read-only or
/// can't-send account's conversations offer only what works.
pub fn actions(t: &Summary, rights: Rights) -> Vec<Action> {
    let (starred, unread) = (t.facts.starred, t.facts.unread);
    let all = [
        Action { word: "Reply", label: "Reply", icon: &icons::REPLY, key: Hotkey::plain(Key::Char('r')), event: Event::OpenReply },
        Action { word: crate::words::DONE, label: crate::words::ARCHIVE, icon: &icons::ARCHIVE, key: Hotkey::plain(Key::Char('e')), event: Event::Archive },
        Action { word: "Delete", label: "Delete", icon: &icons::TRASH, key: Hotkey::plain(Key::Char('#')), event: Event::Delete },
        Action {
            word: "Star",
            label: if starred { "Unstar" } else { "Star" },
            icon: if starred { &glyphs::STAR_FILLED } else { &glyphs::STAR },
            key: Hotkey::plain(Key::Char('s')),
            event: Event::ToggleStar,
        },
        Action {
            word: "Unread",
            label: if unread { "Mark as read" } else { "Mark as unread" },
            icon: &icons::ENVELOPE,
            key: Hotkey::plain(Key::Char('u')),
            event: Event::ToggleRead,
        },
    ];
    let allowed = [rights.reply, rights.archive, rights.trash, rights.star, rights.read];
    all.into_iter().zip(allowed).filter_map(|(a, ok)| ok.then_some(a)).collect()
}

/// The open conversation's actions on Column's line, in two groups: answering it (Reply, Reply
/// all where more than one other person is on it, Forward, where the account can write) and dealing with it (Archive, Delete, Star,
/// Unread, where the account allows them). Bands keep [`actions`]' five.
pub fn reading_actions(t: &Summary, rights: Rights, can_write: bool, group: bool) -> Vec<Action> {
    let mut out = Vec::new();
    let mut rest = actions(t, rights).into_iter();
    if rights.reply && can_write {
        let reply = rest.next();
        out.extend(reply);
        // Reply all only where it reaches someone Reply doesn't.
        if group {
            out.push(Action { word: "Reply all", label: "Reply all", icon: &REPLY_ALL, key: Hotkey::plain(Key::Enter), event: Event::Compose(crate::compose::Mode::ReplyAll) });
        }
        out.push(Action { word: "Forward", label: "Forward", icon: &crate::parts::thread::FORWARD, key: Hotkey::plain(Key::Char('f')), event: Event::Compose(crate::compose::Mode::Forward) });
    } else if rights.reply {
        out.extend(rest.next());
    }
    out.extend(rest);
    // Labels or folders: the command menu, with the words for them typed.
    if rights.label {
        out.push(Action { word: "Label", label: "Label…", icon: &crate::icons::TAG, key: Hotkey::plain(Key::Char('l')), event: Event::CommandsWith("Label as ".into()) });
    } else if rights.move_to {
        out.push(Action { word: "Move", label: "Move to…", icon: &glyphs::FOLDER, key: Hotkey::plain(Key::Char('v')), event: Event::CommandsWith("Move to ".into()) });
    }
    out
}


/// Reply all: the reply glyph with a second arrow behind it.
pub static REPLY_ALL: Icon = Icon {
    name: "inbox-reply-all",
    view: 16.0,
    body: r#"<path d="M8 4.5L4.5 8L8 11.5" stroke="currentColor" stroke-width="1.25" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M4.5 4.5L1 8L4.5 11.5" stroke="currentColor" stroke-width="1.25" fill="none" stroke-linecap="round" stroke-linejoin="round"/><path d="M4.5 8H10C12.5 8 14.5 9.8 14.5 12.3V12.5" stroke="currentColor" stroke-width="1.25" fill="none" stroke-linecap="round"/>"#,
};

/// Where the open conversation sits among its list's conversations: (1-based, total). Rows
/// still to page in count as conversations.
pub fn position(mail: &Mail) -> Option<(usize, usize)> {
    // While search is open the results are the list.
    if let Some(p) = mail.search_position() {
        return Some(p);
    }
    let open = mail.open_key()?;
    if mail.in_drafts() {
        return mail.draft_open_at().map(|n| (n + 1, mail.draft_rows().len()));
    }
    let list = mail.list();
    // Its place among the conversations (the list knows it for the rows it holds), and the
    // engine's count of them, so the total doesn't move as rows page in (N4, entry 23).
    let at = list.position(&crate::mail::Item::Thread(open.clone())).and_then(|i| list.ordinal(i));
    let total = list.count.total.max(at.unwrap_or(0));
    at.map(|a| (a, total))
}

/// Back's round button in the reader's gutter (spec 2.1): 32 across, 25 from the top.
pub const BACK: f32 = 32.0;
pub const BACK_TOP: f32 = 25.0;

/// A glyph in the reader's header (Superhuman's, spec 2.2): no fill, the glyph tone at rest and
/// 50% under the pointer, 150 ms; a finger's target on a touch screen.
fn header_glyph<S: Host>(k: &Kit, key: &str, glyph: &'static Icon, size: f32, [w, h]: [f32; 2], label: &str, press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let [w, h] = if theme::frame::touch() { [theme::frame::target(); 2] } else { [w, h] };
    row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .size(w, h)
        .center()
        .radius(w.min(h) / 2.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(icon(glyph, size).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
        .on_press_tx(press)
}

/// Previous or next conversation: a 16 point chevron in a 24 by 32 target (spec 2.2).
fn step<S: Host>(k: &Kit, key: &str, glyph: &'static Icon, label: &str, keyname: &str, delta: i32) -> El {
    header_glyph::<S>(k, key, glyph, 16.0, [24.0, 32.0], label, move |s: &mut S, tx: &mut Tx| s.send(Event::Move(delta), tx)).shortcut_hint(keyname.to_owned())
}

/// Previous and next conversation, and where the open one stands among them ("Next
/// conversation, 7 of 30") in their names and tooltips only: a "6 of 30" beside the tabs' unread
/// counts read as two numbers that meant different things (acceptance O14), and Superhuman's
/// reader shows its arrows alone.
pub fn step_buttons<S: Host>(k: &Kit, mail: &Mail) -> Option<El> {
    let (at, n) = position(mail)?;
    let of = |label: &str, to: usize| if (1..=n).contains(&to) { format!("{label}, {} of {}", crate::mail::dir::grouped(to), crate::mail::dir::grouped(n)) } else { label.to_owned() };
    let previous = of("Previous conversation", at.saturating_sub(1));
    let next = of("Next conversation", at + 1);
    Some(row().key("position").gap(0.0).center_y().child(step::<S>(k, "previous", &glyphs::CHEVRON_UP, &previous, "K", -1)).child(step::<S>(k, "next", &glyphs::CHEVRON_DOWN, &next, "J", 1)))
}

/// The open conversation's actions at the right of its subject's first line (Superhuman's, spec
/// 2.2; they were the band's): Done, Remind me where the account can, More (23 by 24 round
/// targets), then previous and next. Where it stands in its list ("4 of 29") is in the steps'
/// names and tooltips only.
pub fn subject_actions<S: Host>(k: &Kit, mail: &Mail, key: &inbox_api::Key, summary: &Summary) -> El {
    let can_write = crate::compose::can_compose(mail.directory(), &key.account) != crate::compose::Can::No;
    let acts = reading_actions(summary, mail.rights(key), can_write, crate::parts::thread::reaches_others(mail, key));
    let mut r = row().key("subject-actions").role("toolbar").label("Conversation actions").gap(2.0).center_y();
    // What's dealt with at a glance; everything else is a key, ⌘K or More. A phone's width has
    // room for Done alone (it has no E); the rest is in More.
    for a in acts.iter().filter(|a| matches!(a.event, Event::Archive)) {
        let event = a.event.clone();
        r = r.child(header_glyph::<S>(k, "reader-archive", a.icon, 16.0, [23.0, 24.0], a.label, move |s: &mut S, tx: &mut Tx| s.send(event.clone(), tx)).shortcut_hint(crate::keys::label(&a.key)));
    }
    if theme::frame::width() >= 440.0 && mail.can_remind(key) {
        r = r.child(header_glyph::<S>(k, "reader-remind", &icons::CLOCK, 14.0, [23.0, 24.0], crate::words::REMIND, |s: &mut S, tx: &mut Tx| s.send(Event::CommandsWith(crate::mail::commands::REMIND_VERB.into()), tx)).shortcut_hint("H"));
    }
    let k2 = key.clone();
    r = r.child(header_glyph::<S>(k, MORE_KEY, &icons::MORE, 14.0, [23.0, 24.0], "More actions", move |s: &mut S, tx: &mut Tx| crate::parts::list::open_menu::<S>(s.mail(), &k2, MORE_KEY.into(), tx)));
    r.children(step_buttons::<S>(k, mail).map(|p| p.ml(6.0)))
}

/// The conversation's More (its menu: `list::open_menu`), keyed as the band's was.
const MORE_KEY: &str = "conversation-more";

/// Back in the reader's left gutter (spec 2.1): a 32 point round button, a 16 point arrow in the
/// glyph tone. Under the pointer anywhere in its gutter (the nearest hover group: `shell/zen.rs`
/// makes the gutter one) it takes the card fill and the round button's shadow over 150 ms;
/// `on_card` (designed mail on the white card) keeps them always.
pub fn gutter_back<S: Host>(k: &Kit, place: &str, on_card: bool) -> El {
    let i = theme::ink(k.dark);
    let ground = theme::shadow::apply(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(BACK / 2.0).fill(i.card), theme::shadow::rail()).group_opacity(if on_card { 1.0 } else { 0.0 }, 1.0).a11y_hidden();
    row()
        .key("back")
        .role("button")
        .label(format!("Back to {place}"))
        .help(format!("Back to {place}"))
        .shortcut_hint("Esc")
        .size(BACK, BACK)
        .center()
        .radius(BACK / 2.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .cursor(rune::Cursor::Pointer)
        .child(ground)
        .child(icon(&icons::BACK, 16.0).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
        .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::Back, tx))
}

/// Back, named for where it goes: "‹ Inbox", with Esc beside it where keys show.
/// Back as its chevron alone, where a short band needs the room for the subject (104).
pub fn back_glyph<S: Host>(k: &Kit, place: &str) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key("back")
        .role("button")
        .label(format!("Back to {place}"))
        .help(format!("Back to {place}"))
        .shortcut_hint("Esc")
        .size(theme::frame::target(), theme::frame::target())
        .center()
        .radius(theme::frame::target() / 2.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(icon(&icons::BACK, 16.0).color(i.muted).a11y_hidden());
    k.interactive(b).on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::Back, tx))
}

/// A row's quick action (Superhuman's `.ThreadActions`): a round 23 x 24 button with no fill, its
/// 14 pt glyph at the glyph tone and a step brighter under the pointer over 150 ms.
pub const QUICK: [f32; 2] = [23.0, 24.0];
/// Between a row's quick actions.
pub const QUICK_GAP: f32 = 5.0;

/// The reader's left gutter (spec 2.1) in a pane `pane` wide, under a strip `top` tall: Back, 25
/// from the content's top and 2rem in. Under the pointer anywhere in the gutter Back takes the card
/// fill and the round button's shadow (150 ms), and a press anywhere in it goes back, as Escape
/// does. Where the pane is too narrow for a gutter, Back alone, over the thread column's margin.
pub fn gutter<S: Host>(k: &Kit, place: &str, on_card: bool, pane: f32, top: f32) -> El {
    let fr = crate::parts::thread::frame_in(pane);
    let inset = 2.0 * fr.rem;
    let back = gutter_back::<S>(k, place, on_card);
    if fr.gutter >= inset + BACK + 8.0 {
        row()
            .key("reader-gutter")
            .role("none")
            .pin(Some(0.0), Some(top), None, Some(0.0))
            .w(fr.gutter)
            .hover_group()
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::Back, tx))
            .child(back.pin(Some(inset), Some(BACK_TOP), None, None))
    } else {
        row().key("reader-gutter").pin(Some(inset), Some(top + BACK_TOP), None, None).size(BACK, BACK).hover_group().hover_motion(theme::motion::FADE, theme::motion::FADE).child(back)
    }
}

fn quick<S: Host>(k: &Kit, key: &str, glyph: &'static Icon, label: &str, keyname: &str, events: Vec<Event>) -> El {
    let i = theme::ink(k.dark);
    row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .shortcut_hint(keyname.to_owned())
        .size(QUICK[0], QUICK[1])
        .center()
        .radius(QUICK[0] / 2.0)
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(icon(glyph, 14.0).color(i.glyph).group_color(i.glyph_on).a11y_hidden())
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            for e in &events {
                s.send(e.clone(), tx);
            }
        })
}

/// The quick actions a row shows under the pointer in its time's place: Done and Remind me, those
/// the row's account allows. Done acts on that row and leaves the cursor where it is; Remind me
/// asks when, so its row takes the cursor.
pub fn hover_actions<S: Host>(k: &Kit, item: &Item, done: bool, remind: bool) -> El {
    let mut r = row().key("quick").gap(QUICK_GAP).center_y();
    if done {
        r = r.child(quick::<S>(k, "quick-archive", &icons::ARCHIVE, crate::words::ARCHIVE, "E", vec![Event::ArchiveItem(item.clone())]));
    }
    if remind {
        r = r.child(quick::<S>(k, "quick-remind", &icons::CLOCK, crate::words::REMIND, "H", vec![Event::Point(item.clone()), Event::CommandsWith(crate::mail::commands::REMIND_VERB.into())]));
    }
    r
}
