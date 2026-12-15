//! Split view: the list keeps a column at the window's start and the conversation reads beside
//! it, as iCloud Mail and Outlook lay a window out, in Crypt's own flat surfaces. Zen
//! (shell/zen.rs) stays the default; Settings › Appearance › View, the \\ key, ⌘K and the
//! band's last button switch between them.
//!
//! - One band over both columns, Zen's own, on the canvas: the unread count, the inbox's splits
//!   centred on the window, and at its end the actions of the conversation beside the list and
//!   the view key. No second bar.
//! - One tray (`theme::depth`): both columns are in it, one hairline between them, so the frame
//!   is Zen's own and stands still as the arrangement changes.
//! - The list's column: two lines a conversation (parts/rows/split_row.rs), the days' headings
//!   held at its top, every key and the pointer as on the full-width list. Its width is the
//!   person's (the divider drags, `SPLIT_WIDTH_MIN..=SPLIT_WIDTH_MAX`; a double press puts it
//!   back), kept with their settings.
//! - The reader: the conversation a row's choice put there (mail/splitview.rs), cut to the next
//!   as the keys move, or one quiet line while nothing is chosen.
//! - A window narrower than `SPLIT_FROM` lays out as Zen and comes back to Split when it's wide
//!   again: nothing here is ever squeezed.
//!
//! Everything is drawn from the design system (`theme::ink`, `theme::ty`, `theme::frame`,
//! `theme::depth`'s tray and `theme::craft`'s keys), so a new look reaches it without a change
//! here.

use inbox_core::settings::{SPLIT_FROM, SPLIT_WIDTH, SPLIT_WIDTH_MAX, SPLIT_WIDTH_MIN, ViewLayout};
use rune::{El, Tx, col, el, text};
use rune_kit::Kit;

use super::places::glyph_button;
use super::{Chrome, zen};
use crate::app::App;
use crate::host::Host as _;
use crate::icons;
use crate::layout::Layout;
use crate::mail::Event;
use crate::parts::{compose, thread};
use crate::theme::{self, frame as f, ty};

/// The divider's key (its handle takes the drag).
pub const DIVIDER_KEY: &str = "split-divider";
/// The reader's column.
pub const READER_KEY: &str = "split-reader";
/// The band's view button.
pub const TOGGLE_KEY: &str = "view-layout";
/// The most of the window the list's column takes, so the reader always has its measure.
const LIST_SHARE: f32 = 0.42;
/// How far to each side of the rule the divider takes the pointer.
const GRIP: f32 = 4.0;
/// A hairline: the tray's edge, and the rule between its two columns.
const EDGE: f32 = 1.0;

/// Split view is what the window shows this frame.
pub fn active(s: &App) -> bool {
    s.mail.split_on()
}

/// The same minimum for the mail tray in either arrangement.
pub fn fits(width: f32, docked: bool) -> bool {
    let sidebar = if docked { crate::parts::sidebar::DOCKED_WIDTH + theme::depth::GUTTER } else { 0.0 };
    width - sidebar >= SPLIT_FROM
}

/// The window was laid out `width` wide: where that crosses Split view's or the left sidebar's
/// breakpoint while enabled, the other arrangement takes the window in one frame, nothing in it
/// fading or springing across.
pub fn resized(s: &mut App, width: f32, tx: &mut Tx) {
    let nav_fits = crate::parts::sidebar::fits(width);
    let nav_crossed = s.sidebar_fits.replace(Some(nav_fits)) != Some(nav_fits) && s.mail.left_sidebar();
    let split_fits = fits(width, s.mail.left_sidebar() && nav_fits);
    let split_crossed = s.split_fits.replace(Some(split_fits)) != Some(split_fits) && s.mail.settings().view_layout == ViewLayout::Split;
    if nav_crossed || split_crossed {
        tx.instant();
    } else {
        tx.live_only();
    }
}

/// What the tray holds, in a window this wide: the tray (zen::arrange) less its hairline
/// either side.
fn held_width(s: &App, window: f32) -> f32 {
    (zen::arrange(s, window).main - 2.0 * EDGE).max(0.0)
}

/// The list column's width in a window this wide: the person's (or where the divider is being
/// dragged to), never more of the tray than leaves the reader its room.
pub fn list_width(s: &App, window: f32) -> f32 {
    let chosen = s.split_drag.get().unwrap_or(f32::from(s.mail.settings().split_width));
    let most = (held_width(s, window) * LIST_SHARE).floor().clamp(f32::from(SPLIT_WIDTH_MIN), f32::from(SPLIT_WIDTH_MAX));
    chosen.clamp(f32::from(SPLIT_WIDTH_MIN), most).round()
}

/// The reader's width beside it: what the tray holds, less the list and the hairline between.
pub fn reader_width(s: &App, window: f32) -> f32 {
    (held_width(s, window) - list_width(s, window) - EDGE).max(1.0)
}

/// What a notice, the floating bar and the coach centre over: the list's column, in the window.
pub fn foot_region(s: &App, window: f32) -> (f32, f32) {
    (zen::arrange(s, window).main_x + EDGE, list_width(s, window))
}

/// The band's view key: Split's glyph on a key like the band's others (`craft::key`), latched
/// down into a well while Split is chosen. Not in a window too narrow for Split, where it would
/// do nothing to see.
pub fn toggle(s: &App, k: &Kit) -> Option<El> {
    let mail = &s.mail;
    if !fits(s.window_width.get(), mail.left_sidebar_on()) || f::touch() || mail.directory().none() {
        return None;
    }
    let split = mail.settings().view_layout == ViewLayout::Split;
    let words = if split { crate::words::TO_ZEN } else { crate::words::TO_SPLIT };
    Some(glyph_button(k, TOGGLE_KEY, &icons::SPLIT_VIEW, words, Some("\\".into()), split, Event::ToggleViewLayout).focus_selected(split))
}

/// What ends the list's band: in Split view the actions of the conversation beside the list
/// (Done, Remind me, More; Previous and Next are the list itself), then the view button.
pub fn band_tail(s: &App, k: &Kit) -> Vec<El> {
    let mut out = Vec::new();
    if active(s)
        && let Some(key) = s.mail.split_key().filter(|_| !s.mail.composing_new())
    {
        out.extend(zen::reader_actions_for(s, k, key, None));
    }
    // After the conversation's keys the view key stands a step off, as Zen's steps do.
    let after = !out.is_empty();
    out.extend(toggle(s, k).map(|b| if after { b.ml(zen::STEP_GAP) } else { b }));
    out
}

/// Nothing chosen: one quiet line on the reader's optical centre.
fn nothing(k: &Kit) -> El {
    let i = theme::ink(k.dark);
    let words = crate::words::NOTHING_CHOSEN;
    col()
        .key("split-empty")
        .w_full()
        .h_full()
        .center()
        .pb(80.0)
        .transition(rune::Transition::none())
        .child(text(words).font(ty::UI).color(i.faint).role("status").label(words))
}

/// The reader's column: a new message while one is written, the conversation a row's choice
/// put beside the list, or the quiet line. Whatever comes takes the last one's place in one
/// frame; nothing in it fades or moves as the keys step through the list.
fn reader(s: &App, k: &Kit, x: f32, width: f32) -> El {
    let mail = &s.mail;
    let look = if mail.on_feed() { Layout::Column.feed() } else { Layout::Column.reader() };
    let body = if mail.composing_new() {
        compose::new_page::<App>(k, mail, &s.composer, look)
    } else if let Some(key) = mail.split_key() {
        thread::thread_view::<App>(k, mail, &s.html, &s.composer, key, look)
    } else {
        nothing(k)
    };
    col()
        .key(READER_KEY)
        .role("region")
        .label("Conversation")
        .absolute(x, 0.0)
        .w(width)
        .h_full()
        .min_h(0.0)
        .transition(rune::Transition::none())
        .instant_changes()
        .child(col().key("reader-body").w_full().grow(1.0).min_h(0.0).child_exit(rune::Transition::none()).child(body))
}

/// The hairline between the columns, the tray's own edge's ink, and the strip round it that
/// takes the drag:
/// the list's column follows the pointer, and its width is kept as the button comes up (Escape
/// puts it back). A double press puts the column back to the width it comes with.
fn divider(k: &Kit, chrome: Chrome, x: f32) -> El {
    let i = theme::ink(k.dark);
    let window = chrome.width;
    el().key(DIVIDER_KEY)
        .role("separator")
        .label("Resize the list")
        .absolute(x - GRIP, 0.0)
        .w(2.0 * GRIP + EDGE)
        .h_full()
        .cursor(rune::Cursor::ResizeColumn)
        .transition(rune::Transition::none())
        .instant_changes()
        .child(el().key("split-rule").absolute(GRIP, 0.0).w(EDGE).h_full().fill(i.tray_edge).a11y_hidden())
        .on_drag(move |s: &mut App, d: &mut rune::Drag, tx: &mut Tx| match d.phase {
            rune::Phase::Down => d.data = list_width(s, window),
            rune::Phase::Move => {
                s.split_drag.set(Some(d.data + d.dx));
                // The columns follow the pointer in its own frame.
                tx.instant();
            }
            rune::Phase::Up => {
                let dragged = s.split_drag.take();
                if let Some(to) = dragged.filter(|_| !d.cancelled()) {
                    s.split_drag.set(Some(to));
                    let points = list_width(s, window);
                    s.split_drag.set(None);
                    s.send(Event::SetSplitWidth(points as u16), tx);
                }
                tx.instant();
            }
        })
        .on_double_press_tx(|s: &mut App, tx: &mut Tx| {
            s.split_drag.set(None);
            s.send(Event::SetSplitWidth(SPLIT_WIDTH), tx);
            tx.instant();
        })
}

/// The window in Split view (zen::view hands over once the first run's pages are done): Zen's
/// frame exactly (the band on the canvas, the tray a gutter in from the window), with the tray
/// holding the list's column, a hairline and the reader instead of one or the other.
pub fn view(s: &App, k: &Kit, chrome: Chrome) -> El {
    let a = zen::arrange(s, chrome.width);
    let list_w = list_width(s, chrome.width);
    let reader_w = reader_width(s, chrome.width);
    // The reader is laid out for the column it has this frame.
    thread::set_pane_now(Some(reader_w));
    let main_chrome = if a.nav > 0.0 { Chrome { lights: 0.0, ..chrome } } else { chrome };
    // Zen's band over both columns, first in the tree for the keys and painted over the panes.
    let band = zen::list_band_for(s, k, a, main_chrome).absolute(0.0, 0.0).paint_order(1);
    let (head, _) = zen::head(chrome.height);
    let gutter = theme::depth::gutter();
    // The tray (tier 1) and what it holds, clipped a hair inside its hairline, as zen::view has
    // them.
    let ground = theme::depth::tray(el().key("tray").pin(Some(0.0), Some(head), Some(0.0), Some(0.0)), k.dark).a11y_hidden();
    let list = col().key("split-list").absolute(0.0, 0.0).w(list_w).h_full().min_h(0.0).transition(rune::Transition::none()).child(zen::list_pane(s, k, main_chrome, false));
    let held = el()
        .key("tray-held")
        .pin(Some(EDGE), Some(head + EDGE), Some(EDGE), Some(EDGE))
        .clip_rounded(theme::depth::TRAY - EDGE)
        .child(list)
        .child(reader(s, k, list_w + EDGE, reader_w))
        .child(divider(k, chrome, list_w));
    let main = el().key("main").w(a.main).h_full().min_w(0.0).child(band).child(ground).child(held);
    let nav_el = (a.nav > 0.0).then(|| crate::parts::sidebar::docked(s, k, chrome, crate::native::update_state(s) == crate::native::Update::Ready).mr(gutter));
    // The canvas (tier 0) is the window's own fill (shell/mod.rs).
    rune::row().key("split").w_full().h_full().px(gutter).pb(gutter + f::safe()[2].min(gutter)).children(nav_el).child(main)
}
