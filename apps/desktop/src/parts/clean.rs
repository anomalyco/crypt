//! Cleanup and the screener on the list's place: one row a sender, set as the list's rows are
//! (who, "412 conversations" and their newest subject a tone back, the newest date), the cursor's
//! fill the list's. Under the pointer what the keys do takes the date's place and nothing else
//! moves: Done, Unsubscribe and Keep in Cleanup, Yes and No in the screener, as words 22 apart
//! (the list's row metrics: 36 tall, who in 22.5%, the end right-aligned). Nothing shows while
//! Cleanup is being found; an empty one says so on one line. And the inbox's "New senders" line.

use inbox_api::SenderGroup;
use rune::{Cursor, El, Tx, col, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::host::Host;
use crate::mail::clean::{Act, count_words};
use crate::mail::screen::Act as Screen;
use crate::mail::{Event, Mail};
use crate::theme::{self, frame as f, ty, weight};

/// The list's time column: at least 52 wide, 4 after what's before it (spec §1.2).
const TIME: f32 = 52.0;
const TIME_GAP: f32 = 4.0;
/// Word actions 22 apart (the composer's, spec-gaps §5.4).
const WORDS_GAP: f32 = 22.0;

/// The places' names in the band.
pub const TITLE: &str = "Clean up";
pub const SCREENER: &str = "New senders";

/// The band's name for the place on screen, where the tabs were; None when neither is.
pub fn title(k: &Kit, mail: &Mail) -> Option<El> {
    let name = if mail.cleaning() {
        TITLE
    } else if mail.screening() {
        SCREENER
    } else {
        return None;
    };
    let i = theme::ink(k.dark);
    Some(row().key("heading").center_y().min_w(0.0).shrink().child(text(name).key("title").font(ty::TAB_ON).color(i.strong).truncate().shrink().role("heading").label(name)))
}

/// A word that acts, 12/16 at 600, a step brighter under the pointer (it shows on the cursor's
/// row, on its fill: `dim` at rest holds AA there).
fn act(k: &Kit, key: String, words: &'static str, event: Event) -> El {
    let i = theme::ink(k.dark);
    k.interactive(
        row()
            .key(key)
            .role("button")
            .label(words)
            .h(24.0)
            .center_y()
            .radius(theme::radius::ROW)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover_group()
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(Cursor::Pointer)
            .child(text(words).font(ty::UI_MEDIUM).color(i.name).group_color(i.text).a11y_hidden())
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(event.clone(), tx)),
    )
}

/// A pointer's move over a row, as the place's event.
type Point = fn(usize, [f32; 2]) -> Event;

/// One sender's row, the screener's or Cleanup's: `acts` are its hover actions.
fn sender_row(k: &Kit, mail: &Mail, n: usize, g: &SenderGroup, screener: bool, acts: Vec<El>) -> El {
    let (cursor, at, point): (bool, Event, Point) = if screener {
        (n == mail.screen_at(), Event::Screen(Screen::At(n)), |n, at| Event::Screen(Screen::Point(n, at)))
    } else {
        (n == mail.clean_at(), Event::Clean(Act::At(n)), |n, at| Event::Clean(Act::Point(n, at)))
    };
    let i = theme::ink(k.dark);
    let height = crate::parts::rows::column::row_height(inbox_core::Density::Default, f::phone());
    let count = count_words(g.conversations.len());
    let unread = if g.unread > 0 { format!(", {} unread", g.unread) } else { String::new() };
    let when = mail.clock().list_date(g.latest_ms);
    let label = format!("{}, {count}{unread}, newest {}, {when}", g.name, crate::words::subject(&g.subject));
    use crate::parts::rows::column::{ROW_TEXT, SENDER_READ, SENDER_UNREAD};
    // The list's tones: the sender 85, the subject 90, the rest the quiet tone (`dim` on the
    // cursor's fill).
    let quiet = if cursor { i.dim } else { i.faint };
    let who = text(g.name.clone()).font(weight(ROW_TEXT, if g.unread > 0 { SENDER_UNREAD } else { SENDER_READ })).color(i.strong).truncate().shrink();
    let subject = text(count).font(ROW_TEXT).color(i.text).truncate().shrink();
    let preview = text(crate::words::subject(&g.subject)).font(ROW_TEXT).color(quiet).truncate().grow(1.0).shrink().min_w(0.0);
    let date = row().min_w(TIME).ml(TIME_GAP).justify_end().center_y().child(text(when).font(ty::META).color(quiet)).group_opacity(1.0, 0.0);
    let from = f::sender();
    let mut r = row()
        .key(format!("sender-{}-{}", g.account, g.sender))
        .role("option")
        .label(label)
        .hover_group()
        .w_full()
        .h(height)
        .pl(f::text_x() - f::inset())
        .pr(f::end() - f::inset())
        .radius(theme::radius::ROW)
        .center_y()
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(at.clone(), tx))
        // The list's columns (spec §1.2): who in 22.5% of the row's inner width, 2rem of it
        // before the subject; the newest subject a rem after; the date right-aligned.
        .child(row().w(from).min_w(from).pr(2.0 * f::rem()).center_y().child(who).a11y_hidden())
        .child(row().grow(1.0).min_w(0.0).gap(f::rem()).clip_rounded(0.0).center_y().child(subject).child(preview).a11y_hidden())
        .child(date.a11y_hidden());
    // Under the pointer: what a key does, by name, where the date was (a touch screen has none;
    // its keys and the command menu do the same).
    if !f::touch() {
        // The pointer moves the cursor as a key does (the list's way), on a move only.
        r = r.on_pointer_move_local(move |s: &mut App, p: rune::PointerEvent, tx: &mut Tx| s.send(point(n, [p.window_x, p.window_y]), tx));
        let acts = row().key(format!("sender-acts-{n}")).gap(WORDS_GAP).center_y().children(acts);
        r = r.child(acts.pin(None, Some((height - 24.0) / 2.0), Some(f::end() - f::inset()), None).group_opacity(0.0, 1.0));
    }
    // The cursor's row has the list's cursor fill (no bar on any edge).
    if cursor {
        r = r.fill(i.list_cursor).focus_selected(true);
    }
    col().key(format!("sender-row-{n}")).w_full().px(f::inset()).child(k.interactive(r))
}

/// The layer over the list while Cleanup or the screener is on screen.
pub fn layer(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let base = col().key("senders-layer").transition(rune::Transition::none()).instant_changes().absolute(0.0, 0.0).w_full().h_full().fill(i.page);
    let (name, rows): (&str, Vec<El>) = if mail.screening() {
        let held = mail.screened();
        let rows = held
            .iter()
            .enumerate()
            .map(|(n, g)| {
                let acts = vec![act(k, format!("screen-yes-{n}"), "Yes", Event::Screen(Screen::Yes)), act(k, format!("screen-no-{n}"), "No", Event::Screen(Screen::No))];
                sender_row(k, mail, n, g, true, acts)
            })
            .collect();
        (SCREENER, rows)
    } else {
        let Some(groups) = mail.clean_groups() else { return base };
        let rows = groups
            .iter()
            .enumerate()
            .map(|(n, g)| {
                let mut acts = vec![act(k, format!("clean-done-{n}"), "Done", Event::Clean(Act::Done))];
                if let Some((message, _, _)) = g.unsubscribe.as_ref().filter(|_| mail.clean_way(g).is_some()) {
                    // The question opens here, as the reader's opens at its own Unsubscribe.
                    acts.push(act(k, format!("unsubscribe-{message}"), "Unsubscribe", Event::Clean(Act::Unsubscribe)));
                }
                acts.push(act(k, format!("clean-keep-{n}"), "Keep", Event::Clean(Act::Keep)));
                sender_row(k, mail, n, g, false, acts)
            })
            .collect();
        (TITLE, rows)
    };
    if rows.is_empty() {
        let words = if name == TITLE { "Nothing to clean up." } else { "Nobody new is waiting." };
        let line = text(words).font(ty::UI).color(i.faint).role("status").label(words);
        return base.center().pb(80.0).child(line);
    }
    let body = col().key("sender-rows").role("listbox").label(name).w_full().pt(4.0).pb(64.0).children(rows);
    let scroll = col().key("senders-scroll").w_full().h_full().min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).items_center().child(body);
    base.child(k.scroll_bar(scroll))
}

/// The longest the line's words run, however wide the window.
const LINE_MAX: f32 = 340.0;

/// The inbox's line while the screener holds anyone: who, and Review (its place); in a band with no
/// room for a name, "3 new senders", which is its Review. It takes only the `room` the tabs leave
/// it, so they keep theirs, and it sits in the band's own height, before Search, so it comes and
/// goes without moving the list.
pub fn new_senders(s: &App, k: &Kit, room: impl Fn() -> f32) -> Option<El> {
    let (named, counted) = s.mail.new_senders_line().filter(|_| !f::phone())?;
    let i = theme::ink(k.dark);
    let font = ty::UI_MEDIUM;
    let (pad, gap, end) = (0.0, 8.0, 10.0);
    let review = rune::text::measure("Review", &[], font, None).0.ceil() + 2.0 * pad;
    let room = (room() - review - gap - end).min(LINE_MAX);
    let words = named.into_iter().find(|w| rune::text::measure(w, &[], ty::UI, None).0.ceil() <= room);
    let (said, label) = match &words {
        Some(_) => ("Review".to_owned(), "Review new senders".to_owned()),
        None => (counted.clone(), format!("Review {counted}")),
    };
    let button = row()
        .key("screen-review")
        .role("button")
        .label(label)
        // A word in the link colour, as the lines over the list have their actions.
        .h(24.0)
        .px(pad)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .cursor(Cursor::Pointer)
        .child(text(said).font(font).color(i.link).a11y_hidden())
        .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::Screen(Screen::Open), tx));
    Some(
        row()
            .key("new-senders-line")
            .gap(gap)
            .mr(end)
            .center_y()
            .children(words.map(|w| text(w.clone()).key("new-senders-words").font(ty::UI).color(i.muted).role("status").label(w)))
            .child(k.interactive(button)),
    )
}
