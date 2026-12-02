//! The window's frame, Superhuman's structure in Crypt's own hand: under the traffic lights' strip,
//! the content pane and the right pane, each the window's height. The list has a 76 pt header of
//! its own: the inbox's splits, New message and Search (the folders' glyph only under a finger).
//! An open conversation or a new message takes the list's place, whole, the frame it's asked
//! for, with the list kept as it was underneath; the right pane says who the conversation is
//! with. How they move between each other is turn.rs's. A phone's width keeps its own band.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, glyphs};

use super::places::{self, glyph_button};
use super::{Chrome, aside, turn};
use crate::app::App;
use crate::host::Host;
use crate::layout::Layout;
use crate::mail::{Event, Mail, Overlay};
use crate::parts::{actions, compose, list, sidebar, thread};
use crate::theme::{self, frame as f, ty, weight};
use crate::{icons, keys};

/// The folders' glyph: the mailbox switcher (G) grows from under it.
pub const FOLDERS_KEY: &str = "open-folders";
/// Below this window height the lights' strip and the header share one row. Linux's window draws
/// its decorations outside the client area, so nothing reads it there (`head`).
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub const SHORT: f32 = 520.0;

/// The header's line of tabs: 32 under the block's top, 24 tall (spec §1.1).
const LINE_TOP: f32 = 32.0;
const LINE: f32 = 24.0;
/// The header's glyphs centre 42 under its top (the folders' 16 x 12 at y 36, New message and
/// Search 14 x 14 at y 35: spec §1.1).
const GLYPH_MID: f32 = 42.0;
/// The folders' glyph's target, and how far its centre stands before the text edge, past a rem
/// (its 16 x 12 at x 66 against a text edge of 109 at an 18 pt rem: spec §1.1).
const FOLDERS_TARGET: [f32; 2] = [36.0, 32.0];
const FOLDERS_BACK: f32 = 17.0;
/// New message, Search (and Settings) at the header's top right: 14 pt glyphs in 30 x 34
/// targets 26 apart, the last glyph's right edge 31 from the list's (spec §1.1).
const GLYPH: f32 = 14.0;
const END_TARGET: [f32; 2] = [30.0, 34.0];
const END_PITCH: f32 = 26.0;
const END_RIGHT: f32 = 31.0 - (30.0 - 14.0) / 2.0;
/// The right pane's foot glyphs: 14 pt in 25 x 24 targets (spec §1.4).
pub const FOOT_TARGET: [f32; 2] = [25.0, 24.0];

/// Where the window puts things this frame.
#[derive(Clone, Copy, Debug)]
pub struct Arrangement {
    /// The right column's width (0: not shown).
    pub side: f32,
    /// What's left of it: the list, or what took its place.
    pub main: f32,
}

pub fn arrange(s: &App, width: f32) -> Arrangement {
    // An account just added keeps it: its logo lands in the column's foot.
    let zero = zero(&s.mail) && s.accounts.arrived.is_none();
    // Off has no pane in the list view (aside::needed): the list takes the width.
    let side = if width >= f::SIDE_FROM && !s.mail.nav_hidden() && !zero && aside::needed(&s.mail) { f::side(width) } else { 0.0 };
    Arrangement { side, main: width - side }
}

/// Inbox zero takes the right column's room as well as the list's (Superhuman's zero fills both):
/// the window is laid out as if the column were hidden, so the band reads as it does without one
/// (search, compose and Settings at the window's edge) and the zero stands on the window's centre.
/// Only while the zero is what's on screen: not under search, the attachment browser, cleanup or
/// the screener (the column's search tips stay), nor while a first inbox says it's on its way.
fn zero(mail: &Mail) -> bool {
    let covered = mail.finder().is_some() || mail.browse_place().is_some() || mail.cleaning() || mail.screening() || mail.directory().unreadable;
    !reading(mail) && !covered && crate::parts::list::at_zero(mail) && mail.first_coming_note().is_none()
}

/// A conversation, a new message or a scheduled one takes the list's place.
fn reading(mail: &Mail) -> bool {
    mail.open_key().is_some() || mail.composing_new() || mail.sched_open()
}

/// The band's height, and how far down its row of controls sits: under the traffic lights'
/// strip, on one row with them where the window is short.
#[cfg_attr(target_os = "linux", allow(unused_variables))]
pub fn head(height: f32) -> (f32, f32) {
    // Linux's window draws the decorations itself, outside the client area: no strip to keep.
    #[cfg(target_os = "linux")]
    let (h, top) = if f::phone() { (56.0, 4.0) } else { (theme::BAND, 0.0) };
    // Full screen on a Mac has no traffic lights over the content: one row, as a short window's.
    #[cfg(not(target_os = "linux"))]
    let (h, top) = if height < SHORT || !f::lights() {
        (theme::BAND, 0.0)
    } else if f::phone() {
        (56.0, 4.0)
    } else {
        (theme::HEAD, theme::HEAD - 52.0)
    };
    // Under a phone's status bar.
    let safe = f::safe()[0];
    (h + safe, top + safe)
}

/// The band: its row of controls, set on the list's own edges; all of it drags the window.
fn band(key: &str, chrome: Chrome, last: bool) -> (El, f32) {
    let (h, top) = head(chrome.height);
    // On one row with the traffic lights the controls start past them.
    let lead = if top < 20.0 { chrome.lights } else { 0.0 };
    let trail = if top < 20.0 && last { chrome.trailing } else { 0.0 };
    // The glyph stands over the rows' unread dots, the first word over their senders.
    let x = (f::dot_x() - f::target() / 2.0).max(lead);
    let b = row().key(key.to_owned()).transition(rune::Transition::none()).instant_changes().w_full().h(h).pt(top).pl(x).pr(f::end() - 8.0 + trail).center_y().window_drag();
    // How far the first word starts past the glyph.
    (b, (f::text_x().max(x + f::target()) - x - f::target()).max(0.0))
}

/// The list's header block (spec §1.1) under the lights' strip: 76 tall on the list's edges, its
/// line of tabs (`line`) 32 down on the rows' text edge, `lead` (a glyph and its target, where
/// one goes: Back over the files, the folders' glyph under a finger) centred before it, `end` (`ends` glyphs) at its top right and, while the list is scrolled under it,
/// a hairline at its foot (no shadow, no gradient). All of it drags the window.
fn header(key: &str, k: &Kit, lead: Option<(El, [f32; 2])>, line: El, end: Option<(El, usize)>, rule: bool) -> El {
    let i = theme::ink(k.dark);
    let strip = f::strip();
    let ends = end.as_ref().map_or(0, |(_, n)| *n);
    let end_w = if ends == 0 { 0.0 } else { END_TARGET[0] + END_PITCH * (ends - 1) as f32 };
    // Superhuman's 8rem of right padding, or the glyphs' room where that's less.
    let right = f::inset() + (8.0 * f::rem()).max(end_w + END_RIGHT + 8.0);
    let mut h = row()
        .key(key.to_owned())
        .transition(rune::Transition::none())
        .instant_changes()
        .w_full()
        .h(strip + f::HEADER)
        .pt(strip + LINE_TOP)
        .pl(f::text_x())
        .pr(right)
        .items_start()
        .window_drag();
    if let Some((g, [w, gh])) = lead {
        let mid = f::text_x() - FOLDERS_BACK - f::rem();
        h = h.child(g.pin(Some(mid - w / 2.0), Some(strip + GLYPH_MID - gh / 2.0), None, None));
    }
    h = h.child(line.h(LINE).grow(1.0).shrink().min_w(0.0));
    if let Some((e, _)) = end {
        h = h.child(e.pin(None, Some(strip + GLYPH_MID - END_TARGET[1] / 2.0), Some(f::inset() + END_RIGHT), None));
    }
    if rule {
        h = h.child(el().key("header-rule").h(1.0).fill(i.rule).pin(Some(f::inset()), None, Some(f::inset()), Some(0.0)).a11y_hidden());
    }
    h
}

/// A glyph with no fill (the header's, the right pane's): the glyph tone at rest and
/// a step brighter under the pointer over 150 ms (Superhuman's 30% and 50%, raised to 3:1),
/// stronger while `on`; its name, and its keys in its tooltip.
#[allow(clippy::too_many_arguments)]
pub fn quiet_glyph(k: &Kit, key: &str, glyph: &'static rune::Icon, size: f32, target: [f32; 2], label: &str, keys: Option<String>, on: bool, event: Event) -> El {
    let i = theme::ink(k.dark);
    let (rest, over) = if on { (i.strong, i.strong) } else { (i.glyph, i.glyph_on) };
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .size(target[0], target[1])
        .center()
        .radius(target[0].min(target[1]) / 2.0)
        .focusable(true)
        .focus_ring(2.0, 0.0, i.accent)
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(icon(glyph, size).color(rest).group_color(over).a11y_hidden())
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(event.clone(), tx));
    match keys {
        Some(sc) => b.shortcut_hint(sc),
        None => b,
    }
}

fn folders_button(k: &Kit, mail: &Mail, troubled: Option<bool>) -> El {
    let open = matches!(mail.overlay(), Overlay::Switcher { .. });
    let name = match troubled {
        Some(_) if !open => "Folders, an account needs attention",
        _ if open => "Close folders",
        _ => "Folders",
    };
    let keys = Some(if open { "Esc" } else { "←" }.into());
    let b = if f::phone() {
        glyph_button(k, FOLDERS_KEY, &icons::MENU, name, keys, false, Event::ToggleSwitcher)
    } else {
        quiet_glyph(k, FOLDERS_KEY, &icons::MENU, 16.0, FOLDERS_TARGET, name, keys, false, Event::ToggleSwitcher)
    };
    // An account's problem that lasts, where the window has no right column to show it in: a
    // quiet dot on the glyph whose drawer holds the account's line and its action (the notice
    // said it once; this stays while it lasts, over nothing in the list).
    let b = match troubled.filter(|_| !open) {
        Some(needs) => {
            let i = theme::ink(k.dark);
            let tone = if needs { k.c.danger.icon } else { k.c.warning.icon };
            b.child(el().key("folders-mark").size(7.0, 7.0).radius(3.5).fill(tone).border(1.5, i.page).pin(None, Some(6.0), Some(5.0), None).a11y_hidden())
        }
        None => b,
    };
    // Open, its name would stand over the first place; a finger has nowhere to rest for one.
    if open || f::touch() { b.help(String::new()) } else { b }
}

/// Whether an account's problem lasts (`places::troubles`), and whether only the person can fix
/// one (None: none).
fn troubled(mail: &Mail) -> Option<bool> {
    let all = places::troubles(mail);
    (!all.is_empty()).then(|| all.iter().any(|t| t.needs))
}

/// The drawer's own band, as tall as the list's header. Where there are keys it holds nothing
/// (Escape, → or a press outside close the drawer); where there are none (a phone's width, a
/// finger) its glyph stands where the list's is, closing it.
pub fn drawer_band(k: &Kit, mail: &Mail, chrome: Chrome) -> El {
    if f::phone() {
        let (b, _) = band("drawer-band", chrome, false);
        return b.child(folders_button(k, mail, None).key("close-folders"));
    }
    let close = f::touch().then(|| (folders_button(k, mail, None).key("close-folders"), FOLDERS_TARGET));
    header("drawer-band", k, close, el(), None, false)
}

/// A place's name in the header, and how many in it are unread.
fn place(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let name = mail.title();
    let unread = mail.band_unread();
    row()
        .key("heading")
        .center_y()
        .min_w(0.0)
        .shrink()
        .child(text(name.clone()).key("title").font(ty::TAB_ON).color(i.strong).truncate().shrink().role("heading").label(name))
        .children((unread > 0).then(|| count_words(unread).key("unread").color(i.faint).ml(COUNT_GAP).role("status").label(format!("{unread} unread"))))
}

/// Between a tab's name and its count (spec §1.1); 1.5rem between tabs.
const COUNT_GAP: f32 = 5.0;
/// The tab on screen: the tabs' 16/24, heavier (contract.md, Direction: Crypt's tabs, not
/// Superhuman's colour-only ones).
const TAB_CURRENT: rune::TextStyle = rune::TextStyle::new(16.0, 600.0).lh(24.0);
/// Each digit of a count keeps 8 pt (Superhuman's `--charSize`), so nothing moves as it changes.
const DIGIT: f32 = 8.0;

/// A count after a tab's or a place's name: 12/24, a point lower than the name, 8 pt a digit.
fn count_words(n: usize) -> El {
    let words = crate::mail::dir::grouped(n);
    let digits = words.chars().filter(char::is_ascii_digit).count().max(1) as f32;
    text(words).font(ty::COUNT).min_w(DIGIT * digits).offset(0.0, 1.0)
}

/// Cached single-line text width measurement for band labels, tabs and counts (avoids repeated
/// HarfRust shaping on every 120 Hz animation and scroll frame).
fn measure_wide(words: &str, font: rune::TextStyle) -> f32 {
    thread_local! {
        static CACHE: std::cell::RefCell<std::collections::HashMap<(String, u32, u32), f32>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    let key = (words.to_owned(), font.size.to_bits(), font.weight.to_bits());
    CACHE.with(|c| {
        let mut map = c.borrow_mut();
        if let Some(&w) = map.get(&key) {
            return w;
        }
        let w = rune::text::measure(words, &[], font, None).0.ceil();
        if map.len() > 256 {
            map.clear();
        }
        map.insert(key, w);
        w
    })
}

/// The inbox's splits and the pinned labels, Crypt's tabs on the header's 16/24: the one on screen
/// heavier (600) in the strong tone with the mark under it, the rest 400 at the quiet floor and a
/// step brighter under the pointer; each count 12/24 after its name; 1.5rem between them. The
/// mark slides to the next tab at the press; the list swaps at once. Each name keeps its heavier
/// width, so nothing moves as tabs change. Where they're more than the header's room they scroll
/// sideways.
fn tabs(k: &Kit, mail: &Mail) -> Option<El> {
    let tabs = mail.tabs();
    if tabs.is_empty() {
        return None;
    }
    let i = theme::ink(k.dark);
    let n = tabs.len();
    let mut r = row().key("tabs-row").center_y();
    for (j, t) in tabs.into_iter().enumerate() {
        let last = j + 1 == n;
        let (font, color, over) = if t.active { (TAB_CURRENT, i.strong, i.strong) } else { (ty::TAB, i.faint, i.dim) };
        let w = measure_wide(&t.name, TAB_CURRENT);
        let label = if t.unread > 0 { format!("{}, {} unread", t.name, t.unread) } else { t.name.clone() };
        let mut words = row().center_y().child(text(t.name).font(font).color(color).min_w(w).group_color(over).a11y_hidden());
        if t.unread > 0 {
            words = words.child(turn::count(&t.key, t.unread, count_words(t.unread).color(i.faint).a11y_hidden()).ml(COUNT_GAP));
        }
        // The mark under the tab on screen travels to the next one at the press.
        let mark = t.active.then(|| turn::tab_mark(w, i.strong, mail.tab_wraps()));
        let event = t.event;
        r = r.child(
            row()
                .key(t.key)
                .role("tab")
                .label(label)
                .focus_selected(t.active)
                .h(f::target())
                // A phone's width keeps its 18 between tabs.
                .mr(if last { 0.0 } else if f::phone() { 18.0 } else { 1.5 * f::rem() })
                .center_y()
                .radius(theme::radius::CARD)
                .focusable(true)
                .focus_ring(2.0, 3.0, i.accent)
                .hover_group()
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(words)
                .children(mark)
                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(event.clone(), tx)),
        );
    }
    // The header lands its changes at once; the mark and the counts move.
    let r = r.animated_changes();
    Some(row().key("tabs").role("tablist").label("Inbox").min_w(0.0).shrink().scroll_x().scroll_edge_fade(16.0).child(r))
}

/// Mail that arrived above while the list is scrolled away from its top: the list holds what's
/// on screen, and "3 new" in the band goes there.
fn arrived(k: &Kit, mail: &Mail) -> Option<El> {
    let n = mail.arrived();
    if n == 0 || list::scrolled() <= 1.0 || mail.finder().is_some() {
        return None;
    }
    let i = theme::ink(k.dark);
    let words = if n == 1 { "1 new conversation".to_owned() } else { format!("{n} new conversations") };
    let b = row()
        .key("new-above")
        .role("button")
        .label(words)
        .help("Go to the top")
        .h(f::target())
        .px(8.0)
        .gap(5.0)
        .center_y()
        .radius(theme::radius::CARD)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .cursor(rune::Cursor::Pointer)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .child(icon(&glyphs::CHEVRON_UP, 11.0).color(i.accent).a11y_hidden())
        .child(text(format!("{n} new")).font(weight(ty::META, 520.0)).color(i.text).a11y_hidden())
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            s.send(Event::SeenTop, tx);
            tx.scroll_to(list::KEY, 0.0, 0.0);
        });
    Some(k.interactive(b))
}

/// A phone's band's end: Search and Compose (Settings is at the drawer's foot there).
fn band_end(k: &Kit, mail: &Mail) -> El {
    let mut end = row().key("band-end").gap(4.0).center_y();
    end = end.child(glyph_button(k, "open-find", &glyphs::SEARCH, "Search", Some("/".into()), false, Event::FindOpen));
    if sidebar::can_compose(mail) {
        end = end.child(glyph_button(k, "compose", &icons::COMPOSE, "New message", Some("C".into()), mail.composing_new(), Event::Compose(crate::compose::Mode::New)));
    }
    end
}

/// The header's top right: New message then Search (Superhuman's pencil and magnifier), and
/// Settings where the right pane that holds it isn't shown. Demo mail's Add account is in the
/// drawer's foot, the right pane's and Settings. How many there are, for the header's room.
fn header_end(s: &App, k: &Kit, a: Arrangement) -> (El, usize) {
    let mail = &s.mail;
    let mut glyphs_at: Vec<El> = Vec::new();
    if sidebar::can_compose(mail) {
        glyphs_at.push(quiet_glyph(k, "compose", &icons::COMPOSE, GLYPH, END_TARGET, "New message", Some("C".into()), mail.composing_new(), Event::Compose(crate::compose::Mode::New)));
    }
    glyphs_at.push(quiet_glyph(k, "open-find", &glyphs::SEARCH, GLYPH, END_TARGET, "Search", Some("/".into()), false, Event::FindOpen));
    if a.side == 0.0 {
        glyphs_at.push(settings_glyph(k, mail, crate::native::update_state(s) == crate::native::Update::Ready, END_TARGET));
    }
    let n = glyphs_at.len();
    let mut end = row().key("band-end").center_y();
    for (j, g) in glyphs_at.into_iter().enumerate() {
        // Targets overlap a little: the glyphs are 26 apart, their targets 30 wide.
        end = end.child(if j == 0 { g } else { g.ml(END_PITCH - END_TARGET[0]) });
    }
    (end, n)
}

/// Settings' glyph in a `target`; with a new version ready (and no line saying so beside it), an
/// accent dot on it, as the folders' glyph carries an account's mark.
pub fn settings_glyph(k: &Kit, mail: &Mail, update: bool, target: [f32; 2]) -> El {
    let open = *mail.overlay() == Overlay::Settings;
    let b = quiet_glyph(k, "open-settings", &icons::SLIDERS, GLYPH, target, "Settings", Some(keys::label(&inbox_core::Hotkey::primary(inbox_core::Key::Char(',')))), open, Event::OpenSettings);
    if !update || open {
        return b;
    }
    let i = theme::ink(k.dark);
    b.label(format!("Settings. {}", crate::words::UPDATE_READY))
        .help(format!("Settings · {}", crate::words::UPDATE_READY))
        .child(el().key("settings-mark").size(7.0, 7.0).radius(3.5).fill(i.accent).border(1.5, i.page).pin(None, Some(4.0), Some(3.0), None).transition(crate::parts::bar::update_fade()).a11y_hidden())
}

/// The service is away (more than 3 s): said in the band, before what ends it.
fn away(s: &App, k: &Kit) -> Option<El> {
    let words = s.link_line()?;
    Some(text(words).key("link-line").font(ty::META).color(theme::ink(k.dark).muted).truncate().shrink().min_w(0.0).mr(10.0).role("status").label(words))
}

/// What the list's header has left for the screener's line (parts/clean.rs) once its tabs,
/// whole, and everything else in it have their room.
fn line_room(s: &App, a: Arrangement, chrome: Chrome) -> f32 {
    let mail = &s.mail;
    let wide = |words: &str, font: rune::TextStyle| measure_wide(words, font);
    let n = mail.arrived();
    let chip = if n > 0 && list::scrolled() > 1.0 { 14.0 + 16.0 + 11.0 + 5.0 + wide(&format!("{n} new"), weight(ty::META, 520.0)) } else { 0.0 };
    let away = s.link_line().map_or(0.0, |w| wide(w, ty::META) + 10.0);
    let tabs = mail.tabs();
    if f::phone() {
        let named = |name: &str, unread: usize, gap: f32| wide(name, ty::TAB_ON) + if unread > 0 { gap + wide(&crate::mail::dir::grouped(unread), ty::META) } else { 0.0 };
        let words: f32 = if tabs.is_empty() { named(&mail.title(), mail.band_unread(), 8.0) } else { tabs.iter().map(|t| named(&t.name, t.unread, 7.0)).sum::<f32>() + 18.0 * (tabs.len() - 1) as f32 };
        let (_, top) = head(chrome.height);
        let (lead, trail) = if top < 20.0 { (chrome.lights, if a.side == 0.0 { chrome.trailing } else { 0.0 }) } else { (0.0, 0.0) };
        let start = f::text_x().max((f::dot_x() - f::target() / 2.0).max(lead) + f::target());
        let glyphs = 1 + usize::from(sidebar::can_compose(mail));
        let end = glyphs as f32 * f::target() + 4.0 * (glyphs - 1) as f32;
        return f::width() - start - words - chip - 12.0 - away - end - (f::end() - 8.0 + trail);
    }
    let counted = |unread: usize| if unread > 0 { COUNT_GAP + (DIGIT * crate::mail::dir::grouped(unread).len() as f32).max(wide(&crate::mail::dir::grouped(unread), ty::COUNT)) } else { 0.0 };
    let words: f32 = if tabs.is_empty() {
        wide(&mail.title(), ty::TAB_ON) + counted(mail.band_unread())
    } else {
        tabs.iter().map(|t| wide(&t.name, TAB_CURRENT) + counted(t.unread)).sum::<f32>() + 1.5 * f::rem() * (tabs.len() - 1) as f32
    };
    let ends = 1 + usize::from(sidebar::can_compose(mail)) + usize::from(a.side == 0.0);
    let right = f::inset() + (8.0 * f::rem()).max(END_TARGET[0] + END_PITCH * (ends - 1) as f32 + END_RIGHT + 8.0);
    f::width() - f::text_x() - words - chip - 12.0 - away - right
}

/// A phone's band over the list: the folders' glyph, the tabs or the place's name, Search and
/// Compose (as it has always been there).
fn list_band(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    let mail = &s.mail;
    let (b, gap) = band("list-bar", chrome, a.side == 0.0);
    // The right column shows the accounts' own lines; without it the glyph carries the mark.
    let troubled = if a.side == 0.0 { troubled(mail) } else { None };
    b.child(folders_button(k, mail, troubled))
        .child(el().w(gap).a11y_hidden())
        .child(crate::parts::clean::title(k, mail).unwrap_or_else(|| tabs(k, mail).unwrap_or_else(|| place(k, mail))))
        .children(arrived(k, mail).map(|e| e.ml(14.0)))
        .child(el().key("spacer").grow(1.0).min_w(12.0).a11y_hidden())
        .children(crate::parts::clean::new_senders(s, k, || line_room(s, a, chrome)))
        .children(away(s, k))
        .child(band_end(k, mail))
}

/// The list's header: the tabs or the place's name on the rows' text edge, what arrived above,
/// the screener's line, and New message and Search at its top right. No glyph before the tabs
/// where there are keys: the drawer opens with ←, G L and the command menu's Folders. Where
/// there are none (a finger) the folders' glyph stays before them, the one way to the drawer.
fn list_header(s: &App, k: &Kit, a: Arrangement, chrome: Chrome, rule: bool) -> El {
    let mail = &s.mail;
    // The right column shows the accounts' own lines; without it the glyph carries the mark (the
    // drawer's foot and the notice say it where there's no glyph).
    let folders = f::touch().then(|| (folders_button(k, mail, if a.side == 0.0 { troubled(mail) } else { None }), FOLDERS_TARGET));
    let line = row()
        .key("header-line")
        .center_y()
        .child(crate::parts::clean::title(k, mail).unwrap_or_else(|| tabs(k, mail).unwrap_or_else(|| place(k, mail))))
        .children(arrived(k, mail).map(|e| e.ml(14.0)))
        .child(el().key("spacer").grow(1.0).min_w(12.0).a11y_hidden())
        .children(crate::parts::clean::new_senders(s, k, || line_room(s, a, chrome)))
        .children(away(s, k));
    header("list-bar", k, folders, line, Some(header_end(s, k, a)), rule)
}

/// Whether the list is scrolled under the header: its rows' column drawn above where it's laid
/// out. The view runs again only as that turns, not with every frame of a scroll.
fn scrolled_under() -> bool {
    let Some(top) = rune::memo::layout_with(list::COLUMN_KEY, |r| r[1]) else { return false };
    rune::memo::window_layout_with(list::COLUMN_KEY, move |r| r[1] < top - 0.5).unwrap_or(false)
}

/// The band while searching, in the list header's place and size (contract.md "Frame": a block
/// 76 tall under the lights' strip, padding 32 / 8rem / 20 / 3.5rem, the list 6 in from the
/// pane): the field's row 28 tall, 28 down the block, its words 16/24 on the list's text edge
/// (`frame::text_x`, where the rows' senders start), and close at the far right. No bar at the field's edge (the
/// contract's standing exception to Superhuman's): the caret is the sign. Shown and gone at once.
fn find_band(s: &App, k: &Kit, _a: Arrangement, chrome: Chrome) -> El {
    if s.mail.finder().is_none() {
        return el();
    }
    // The list header's block, and the list's edge in the pane.
    const BLOCK: f32 = 76.0;
    const FIELD_TOP: f32 = 28.0;
    const FIELD_H: f32 = 28.0;
    let rem = f::rem();
    // The traffic lights' strip over the block where they have one (a short or full-screen
    // window has them on the block's own row: the words start past them).
    let (_, top) = head(chrome.height);
    let strip = if top >= 20.0 { theme::LIGHTS + f::safe()[0] } else { f::safe()[0] };
    let lead = if top < 20.0 { chrome.lights } else { 0.0 };
    let text_x = f::text_x().max(lead);
    row()
        .key("search-bar")
        // It goes at once as search closes, with the results under it.
        .transition(rune::Transition::none())
        .instant_changes()
        .w_full()
        .h(strip + BLOCK)
        .pt(strip + FIELD_TOP)
        .pb(BLOCK - FIELD_TOP - FIELD_H)
        .pl(text_x)
        .pr((2.0 * rem - (f::target() - 16.0) / 2.0).max(4.0))
        .items_start()
        .window_drag()
        .child(
            row()
                .key("search-field-row")
                .w_full()
                .h(FIELD_H)
                .center_y()
                .child(places::find_field(s, k))
                .child(el().w(12.0).a11y_hidden())
                .children(away(s, k))
                .child(glyph_button(k, "find-close", &icons::CLOSE, "Close search", Some("Esc".into()), false, Event::FindClose)),
        )
}

/// The header over the attachment browser: back to where it was opened, its name and how many.
fn files_band(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    let mail = &s.mail;
    let back = actions::back_glyph::<App>(k, &mail.browse_back_name());
    if f::phone() {
        let (b, gap) = band("files-bar", chrome, a.side == 0.0);
        return b
            .child(back)
            .child(el().w((gap - 8.0).max(0.0)).a11y_hidden())
            .child(crate::parts::browse::title(k, mail))
            .child(el().key("spacer").grow(1.0).min_w(12.0).a11y_hidden())
            .children(away(s, k))
            .child(band_end(k, mail));
    }
    let line = row().key("header-line").center_y().child(crate::parts::browse::title(k, mail)).child(el().key("spacer").grow(1.0).min_w(12.0).a11y_hidden()).children(away(s, k));
    header("files-bar", k, Some((back, [f::target(), f::target()])), line, Some(header_end(s, k, a)), false)
}

/// The list, its header over it. Under search's results, a conversation or a message being
/// written it stays as it was, out of reach of the keys, the pointer and assistive technology.
fn list_pane(s: &App, k: &Kit, a: Arrangement, chrome: Chrome, covered: bool) -> El {
    let mail = &s.mail;
    // A split of the person's own is a page of its own, its results over the whole of it: the
    // mailbox's list isn't built under them (it comes back with its own page).
    let page = mail.page();
    let own = mail.split_shown().is_some() && page.starts_with("own-");
    let mut room = col().key("list-room").w_full().h_full().min_h(0.0).children((!own).then(|| list::message_list::<App>(k, mail)));
    if mail.finder().is_some() || mail.browse_place().is_some() {
        room = room.a11y_hidden().inert();
    }
    // The store couldn't be read: that, where the mail would be, not an empty list (6B1).
    let room = if mail.directory().unreadable { places::unreadable(k, mail) } else { room };
    let mut body = col().key("list-body").w_full().grow(1.0).min_h(0.0).child(room);
    // Sent leads with what's on its way; Drafts is the drafts themselves.
    if mail.in_sent() && mail.finder().is_none() && let Some(strip) = places::sending_strip(s, k) {
        body = col().key("list-body-sent").w_full().grow(1.0).min_h(0.0).child(strip).child(body);
    }
    if mail.in_drafts() && mail.finder().is_none() {
        body = body.child(places::drafts_list(s, k));
    }
    if mail.in_scheduled() && mail.finder().is_none() {
        body = body.child(places::scheduled_list(s, k));
    }
    // Cleanup or the screener over the inbox (parts/clean.rs).
    if mail.cleaning() || mail.screening() {
        body = body.child(crate::parts::clean::layer(s, k));
    }
    // A phone's width keeps its band; elsewhere the list has Superhuman's header.
    let list_bar = |s: &App| if f::phone() { list_band(s, k, a, chrome) } else { list_header(s, k, a, chrome, !covered && scrolled_under()) };
    let band = if mail.finder().is_some() {
        body = body.child(places::find_results(s, k));
        if mail.split_shown().is_some() { list_bar(s) } else { find_band(s, k, a, chrome) }
    } else {
        list_bar(s)
    };
    // The attachment browser takes the list's place, search's too (parts/browse.rs).
    let band = if mail.browse_place().is_some() {
        body = body.child(crate::parts::browse::layer(s, k));
        files_band(s, k, a, chrome)
    } else {
        band
    };
    // An account whose mail isn't coming in is a notice once, then its own line's (Mail::present,
    // app::tend_troubles): nothing between the band and the list moves it.
    // The tab's page: what's under the band that belongs to the list on screen, the brief with it.
    let page = turn::page(&page, crate::parts::brief::page(s, k, body));
    // The main landmark: F6 goes from the list to the morning brief and the panes beside it, and
    // comes back to the list it left.
    // While the opaque reader pane covers the list, keep the list mounted (preserving scroll
    // state) but skip painting its hidden rows and glyphs.
    let pane = col()
        .key("list-pane")
        .role("main")
        .label("Mail")
        .w_full()
        .h_full()
        .min_h(0.0)
        .opacity(if covered { 0.0 } else { 1.0 })
        .opacity_motion(rune::Spring::NONE)
        .child(band)
        .children(places::selection_line(s, k))
        .child(turn::pages(page));
    if covered { pane.inert().a11y_hidden() } else { pane }
}

/// Over a conversation or a new message there's no band (Superhuman's reader): only the traffic
/// lights' strip, which drags the window, where the platform draws its controls over the
/// content (macOS's lights, Windows' caption buttons); none in full screen or on Linux. With its
/// height, a phone's status bar included.
fn reader_band(chrome: Chrome) -> (El, f32) {
    let platform = if cfg!(target_os = "linux") || !(f::lights() || chrome.trailing > 0.0) { 0.0 } else { theme::LIGHTS };
    let h = platform + f::safe()[0];
    (el().key("reader-bar").w_full().h(h).window_drag().a11y_hidden(), h)
}

/// The conversation, or a new message, in the list's place: under the lights' strip, Back in a
/// left gutter (Superhuman's, spec 2.1: `actions::gutter`) beside the thread column, which holds
/// the conversation with its subject and actions at its top.
fn reader_pane(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    let mail = &s.mail;
    let base = if mail.on_feed() { Layout::Column.feed() } else { Layout::Column.reader() };
    // No band carries the subject: the page heads itself, two lines at most in a short window.
    let look = crate::layout::ReaderLook { title_in_band: false, ..base };
    let body = if mail.composing_new() {
        compose::new_page::<App>(k, mail, &s.composer, look)
    } else if mail.sched_open() && !matches!(mail.selection(), crate::mail::Selection::Reading { .. }) {
        match places::sched_cursor(s) {
            Some(o) => compose::scheduled_page::<App>(k, mail, o, look),
            None => el(),
        }
    } else if let Some(key) = mail.open_key() {
        thread::thread_view::<App>(k, mail, &s.html, &s.composer, key, look)
    } else {
        el()
    };
    let (band, strip) = reader_band(chrome);
    // Designed mail on the white card: Back on its card-colour circle always.
    let on_card = mail.open_key().is_some() && !mail.composing_new() && thread::shows_designed(mail, &s.html);
    col()
        .key("reader-pane")
        // Whole the frame it comes, and gone the frame it goes, as the next one takes its
        // place: opening, Back and the next conversation are instant (shell/turn.rs).
        .transition(rune::Transition::none())
        .instant_changes()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(theme::ink(k.dark).page)
        .child(band)
        .child(col().key("reader-body").w_full().grow(1.0).min_h(0.0).child(body))
        .child(actions::gutter::<App>(k, &mail.list_name(), on_card, a.main, strip))
}

pub fn view(s: &App, k: &Kit, chrome: Chrome) -> El {
    let mail = &s.mail;
    if mail.directory().none() {
        return places::welcome(s, k, chrome);
    }
    let a = arrange(s, chrome.width);
    // The reader is laid out for the width it has this frame, not the last one's.
    thread::set_pane_now(Some(a.main));
    let reading = reading(mail);
    let mut main = el().key("main").w(a.main).h_full().min_w(0.0).child(list_pane(s, k, a, chrome, reading).absolute(0.0, 0.0));
    if reading {
        main = main.child(reader_pane(s, k, a, chrome));
    }
    // Inbox zero has no right column (`arrange`).
    let mut split = row().key("split").w_full().h_full().child(main);
    if a.side > 0.0 {
        split = split.child(aside::column(s, k, chrome));
    }
    split
}
