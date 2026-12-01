//! The screen's motion: how the list's pages, the rows and the panels come and go, on one set
//! of springs. Nothing waits for motion: whatever an input brings is on screen, whole, in the
//! first frame, and what moves moves for 120 to 220 ms (Superhuman's core moves are instant).
//!
//! - Tabs (Important, Feed, Other, the person's splits and pinned labels): the marker under the
//!   tab travels to the new one at the press (`MARK`) and counts roll; the new tab's list shows
//!   the frame it lands, nudged in from the side its tab is on (`TURN`), the old one gone at
//!   once. The inbox's splits keep their own scroll. A press mid-flight retargets: the marker
//!   flies on from where it is; a held key cuts from tab to tab.
//! - Opening a conversation, Back, and the next or previous one are instant, as Superhuman's.
//! - Rows done, deleted or put off slide out to the left and fade (`ROW_OUT`), then their room
//!   closes quickly (`GAP`); a heading over a row that goes stays where it is; Undo puts the row
//!   back whole, in the key's frame.
//! - The folders drawer comes out of the leading edge its glyph is on (`DRAWER_IN`); menus and
//!   search open whole the next frame; the drawer (its scrim too), menus and search go at once
//!   as they close: nothing of them fades over what comes next.
//!
//! Springs have no bounce and are chosen by duration; what leaves is quicker than what comes.
//! Under Reduce Motion Rune drops the travel and scale and keeps a short fade.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use rune::{Color, El, Spring, SpringPair, Transition, Tx, col, el};

use crate::parts::list;

/// A tab's list nudged in from the side its tab is on.
pub const TURN: Spring = Spring::new(0.18, 0.0);
/// How far it comes from (points).
const TURN_BY: f32 = 24.0;
/// The tab marker's travel.
pub const MARK: Spring = Spring::new(0.18, 0.0);
/// A count's number rolling in, and the old one out.
pub const ROLL_IN: Spring = Spring::new(0.18, 0.0);
pub const ROLL_OUT: Spring = Spring::new(0.12, 0.0);
/// A row leaving the list (Done, Delete, Remind me) by its whole width.
pub const ROW_OUT: Spring = Spring::new(0.125, 0.0);
/// A row's room closing after it has gone (the list's growth spring).
pub const GAP: Spring = Spring::new(0.12, 0.0);
/// The folders drawer coming out of the window's leading edge.
pub const DRAWER_IN: Spring = Spring::new(0.2, 0.0);

thread_local! {
    /// The page last drawn, and the way the last turn went along the tabs.
    static PAGE: RefCell<(String, i32)> = const { RefCell::new((String::new(), 1)) };
    /// Each page's scroll as it was left.
    static SCROLLS: RefCell<HashMap<String, f32>> = RefCell::new(HashMap::new());
    /// The page the frame last tended.
    static SHOWN: RefCell<String> = const { RefCell::new(String::new()) };
    /// Until when a tab's list lands whole, its key held down.
    static HELD_UNTIL: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
    /// Until when the lists landing still belong to rows the person moved.
    static ROWS_UNTIL: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
    /// Each tab's count as last drawn, and which way it last rolled.
    static COUNTS: RefCell<HashMap<String, (usize, f32)>> = RefCell::new(HashMap::new());
}

/// Tab or Shift-Tab: held down, its repeats cut from tab to tab (the marker with them) and the
/// list waits for the key to stop, then lands once (Mail's HoldTabs). Whether it's held.
pub fn stepping(tx: &mut Tx) -> bool {
    let held = tx.key_repeat();
    if held {
        tx.instant();
        HELD_UNTIL.with(|h| h.set(tx.clock() + HELD_SECS));
    }
    held
}

/// How long after a repeat its tab's list still lands whole.
const HELD_SECS: f64 = 0.15;

/// Each frame and each event: the page on screen changed (a tab's list landed, often in a frame
/// no input caused, or a place or split was left at a press). From one tab to another the change
/// moves (unless the key is held down), the page has its own scroll back and the keys are on its
/// list, in the change that brings it.
pub fn tend(mail: &crate::mail::Mail, tx: &mut Tx) {
    let page = mail.page();
    let page = page.as_str();
    let Some(last) = SHOWN.with_borrow_mut(|s| (s != page).then(|| std::mem::replace(s, page.to_owned()))) else { return };
    let tabs = mail.tabs();
    let tab = |k: &str| tabs.iter().any(|t| t.key == k);
    if tab(&last) && tab(page) && tx.clock() >= HELD_UNTIL.with(Cell::get) {
        tx.animated();
    }
    // The keys stay with the list, or a split's results: the new page's, in the change that
    // brings it (the one leaving is inert as it goes, and the keys never pass through anything
    // else on the way). Not from a sheet or a menu over it.
    if *mail.overlay() == crate::mail::Overlay::None && mail.open_key().is_none() && !mail.composing_new() {
        tx.focus(if mail.finder().is_some() { super::places::RESULTS_KEY } else { list::KEY }, false);
    }
    // The inbox's splits share their mailbox, so each keeps its own place; another mailbox (a
    // pinned label, a place) opens at its top as it always has (App::send).
    if page.starts_with("split-")
        && let Some(y) = SCROLLS.with_borrow(|m| m.get(page).copied()).filter(|y| *y > 0.5)
    {
        tx.scroll_to_instant(list::KEY, 0.0, y);
    }
}

/// Where a page's list is scrolled to, as its viewport says (each page's own, so one leaving or
/// one just mounted never speaks for another).
pub fn note_scroll(page: &str, y: f32) {
    SCROLLS.with_borrow_mut(|m| match m.get_mut(page) {
        Some(v) => *v = y,
        None => {
            m.insert(page.to_owned(), y);
        }
    });
}

/// A tab's page: whole the frame it lands, nudged in from the side its tab is on (`tabs`, the
/// band's tabs' keys in order).
pub fn page(page: &str, tabs: &[String], content: El) -> El {
    let d = PAGE.with_borrow_mut(|(last, dir)| {
        if last != page {
            let at = |k: &str| tabs.iter().position(|t| t == k);
            if let (Some(a), Some(b)) = (at(last), at(page))
                && a != b
            {
                *dir = if b > a { 1 } else { -1 };
            }
            page.clone_into(last);
        }
        *dir as f32
    });
    content.key(format!("list-page-{page}")).transition(Transition::asymmetric(Transition::offset(d * TURN_BY, 0.0), Transition::none()).springs(SpringPair::new(TURN, Spring::NONE)))
}

/// Where the pages are: the one left is gone the frame the next one lands, so the two never
/// read through each other.
pub fn pages(page: El) -> El {
    col().key("list-pages").w_full().grow(1.0).min_h(0.0).child_exit(Transition::none()).child(page)
}

/// The marker under the tab on screen, the width of its name: the same marker in every tab, so
/// it travels from one to the next. Going round the end of the tabs (`wraps` changes) it jumps
/// rather than sliding back across them, as it does under Reduce Motion (acceptance O6).
pub fn tab_mark(width: f32, color: Color, wraps: u64) -> El {
    el().key("tab-mark").w(width).h(2.0).radius(1.0).fill(color).pin(Some(0.0), None, None, Some(3.0)).matched(format!("tab-mark-{wraps}")).motion(MARK).transition(Transition::none()).a11y_hidden()
}

/// How far a count's digits roll (points).
const ROLL_BY: f32 = 7.0;

/// A tab's count whose number rolls as it changes: up as it grows, down as it falls.
pub fn count(tab: &str, n: usize, label: El) -> El {
    let d = COUNTS.with_borrow_mut(|m| {
        let e = m.entry(tab.to_owned()).or_insert((n, 1.0));
        if e.0 != n {
            *e = (n, if n > e.0 { 1.0 } else { -1.0 });
        }
        e.1
    });
    let roll = |by: f32| Transition::offset(0.0, by).combined(Transition::opacity()).springs(SpringPair::new(ROLL_IN, ROLL_OUT));
    rune::row().key("count").center_y().width_leads().child_exit(roll(-d * ROLL_BY)).child(label.key(format!("n{n}")).transition(roll(d * ROLL_BY)))
}

/// A list row: it slides out to the left by its width and fades as it leaves (Superhuman's way
/// out), then its room closes (the growth stack holds it while it goes). A row that comes (Undo,
/// a tab's list) is there whole, its room with it.
pub fn row() -> Transition {
    Transition::asymmetric(Transition::identity(), Transition::move_edge(rune::Edge::Leading).combined(Transition::opacity())).springs(SpringPair::new(ROW_OUT, ROW_OUT))
}

/// The folders drawer: out of the leading edge its control is on, and gone at once as it closes
/// (a place chosen shows under it in the same frame: acceptance O9).
pub fn drawer() -> Transition {
    Transition::asymmetric(Transition::move_edge(rune::Edge::Leading), Transition::none()).springs(SpringPair::new(DRAWER_IN, Spring::NONE))
}

/// The scrim under the drawer, coming with it and gone with it (acceptance O9).
pub fn drawer_scrim() -> Transition {
    Transition::asymmetric(Transition::opacity(), Transition::none()).springs(SpringPair::new(DRAWER_IN, Spring::NONE))
}

/// How long after Done, Delete, a move, Remind me or Undo the lists that land (the engine's answer
/// to it) still move, so a row leaving or coming back isn't cut short by its own answer.
const ROWS_SECS: f64 = 0.6;

/// An event that takes rows out of the list or brings them back.
pub fn note_rows(event: &crate::mail::Event, now: f64) {
    use crate::mail::Event as E;
    let moves = |e: &E| matches!(e, E::Archive | E::ArchiveItem(_) | E::Delete | E::MoveTo(_) | E::Undo | E::Unarchive | E::Spam(_) | E::Remind(_));
    let rows = match event {
        E::Bound(_, e) | E::Alone(_, e) => moves(e),
        e => moves(e),
    };
    if rows {
        ROWS_UNTIL.with(|u| u.set(now + ROWS_SECS));
    }
}

/// Whether rows the person moved are still settling.
pub fn rows_moving(now: f64) -> bool {
    now < ROWS_UNTIL.with(Cell::get)
}
