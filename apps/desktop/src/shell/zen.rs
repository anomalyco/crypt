//! The window's frame. The list takes the whole width, one line a conversation, under a band
//! with the folders' glyph and the inbox's splits, centred as inset pills; an open conversation
//! or a new message takes the list's place, whole, the frame it's asked for, with the list kept
//! as it was underneath. The tray fills the window unless the optional sidebar is docked.
//! What's done to the list and ⌘K are in the floating bar at its foot (dock.rs). How they
//! move between each other is turn.rs's.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, glyphs};

use super::places::{self, glyph_button};
use super::{Chrome, turn};
use crate::app::App;
use crate::host::Host;
use crate::layout::Layout;
use crate::mail::{Event, Mail, Overlay};
use crate::parts::{actions, compose, list, sidebar, thread};
use crate::theme::{self, frame as f, ty, weight};
use crate::{icons, keys};

/// The folders' glyph: the mailbox switcher (G) grows from under it.
pub const FOLDERS_KEY: &str = "open-folders";
/// Below this window height the band is one row and takes the conversation's subject.
pub const SHORT: f32 = 520.0;

/// Where the window puts things this frame.
#[derive(Clone, Copy, Debug)]
pub struct Arrangement {
    /// A column beside the list: none any more (the right column went, 2026-12-02). Kept so the
    /// bands' edges read as one rule wherever they're laid out.
    pub side: f32,
    /// Optional collapsible left sidebar width when docked and visible (0 when off/narrow).
    pub nav: f32,
    /// Leading X edge of the mail tray in window coordinates.
    pub main_x: f32,
    /// The list, or what took its place: the mail tray's width.
    pub main: f32,
}

pub fn arrange(s: &App, width: f32) -> Arrangement {
    // The tray: the window less the canvas's gutter either side, plus the docked left sidebar
    // and its gutter when open (theme::depth).
    let g = theme::depth::gutter();
    let nav = if s.mail.left_sidebar_on() { sidebar::DOCKED_WIDTH } else { 0.0 };
    let nav_space = if nav > 0.0 { nav + g } else { 0.0 };
    Arrangement { side: 0.0, nav, main_x: g + nav_space, main: (width - 2.0 * g - nav_space).max(0.0) }
}

/// A conversation, a new message or a scheduled one takes the list's place.
pub fn reading(mail: &Mail) -> bool {
    mail.open_key().is_some() || mail.composing_new() || mail.sched_open()
}

/// Whether the reader pane should be visible this frame: holds off mounting over the list during
/// the brief cold-open window while the local page + HTML prepare finish, so a conversation swaps
/// in atomically in one complete frame with zero placeholder or blank-body flash.
pub fn reader_visible(s: &App) -> bool {
    let mail = &s.mail;
    if mail.composing_new() || mail.sched_open() {
        return true;
    }
    let Some(key) = mail.open_key() else { return false };
    let look = if mail.on_feed() { Layout::Column.feed() } else { Layout::Column.reader() };
    thread::ready_to_show(mail, &s.html, key, look)
}

/// The band's height, and how far down its row of controls sits.
pub fn head(height: f32) -> (f32, f32) {
    // One row on the canvas, in a Mac's window, a browser's tab and full screen alike: a control
    // with the frame's gutter over and under it (theme::BAND). The traffic lights stand in it at
    // its start where the window has them, on the controls' own centre line, and nothing else
    // changes (theme::depth). A phone's page keeps its taller row.
    let (h, top) = if f::phone() && height >= SHORT { (56.0, 4.0) } else { (theme::BAND, 0.0) };
    // Under a phone's status bar.
    let safe = f::safe()[0];
    (h + safe, top + safe)
}

/// The same insets govern both drawing the band and fitting its contents.
fn band_insets(chrome: Chrome, last: bool) -> (f32, f32) {
    let (_, top) = head(chrome.height);
    let lead = if top < 20.0 { lights_lead(chrome) } else { 0.0 };
    let trail = if top < 20.0 && last { caption_trail(chrome) } else { 0.0 };
    ((f::dot_x() - f::target() / 2.0).max(lead), f::end() - 8.0 + trail)
}

/// The band: its row of controls, set on the list's own edges; all of it drags the window.
fn band(key: &str, chrome: Chrome, last: bool) -> (El, f32) {
    let (h, top) = head(chrome.height);
    let (x, end) = band_insets(chrome, last);
    let b = row().key(key.to_owned()).transition(rune::Transition::none()).instant_changes().w_full().h(h).pt(top).pl(x).pr(end).center_y().window_drag();
    // How far the first word starts past the glyph.
    (b, (f::text_x().max(x + f::target()) - x - f::target()).max(0.0))
}

/// The traffic lights' room at the band's start, from the tray's edge (the band is laid out on
/// the tray's edges, a gutter in from the window's), with air after them.
pub(crate) fn lights_lead(chrome: Chrome) -> f32 {
    if chrome.lights > 0.0 { (chrome.lights + LIGHTS_AIR - theme::depth::gutter()).max(0.0) } else { 0.0 }
}

/// Between the traffic lights and the band's first control: a hair over the 9 pt the lights keep
/// between themselves, so a well (search's field) stands off them as one more of the group. The
/// first words start a control's 8 pt padding further on, 18 pt from the lights: the same 18 pt
/// the lights keep from the window's top and side.
const LIGHTS_AIR: f32 = 10.0;

/// Whether the band's start is held off by the traffic lights (a Mac's window): its first words
/// then follow the lights, where in a browser's tab or full screen they stand on the rows' text.
fn lit(chrome: Chrome) -> bool {
    let (_, top) = head(chrome.height);
    top < 20.0 && lights_lead(chrome) > f::dot_x() - f::target() / 2.0
}

/// How far the band's first words start past its leading edge: on the rows' text column where
/// nothing holds the band off, at once where the traffic lights do (the old room before them was
/// the folders glyph's, and left the words stranded a glyph's width from the lights).
fn words_lead(chrome: Chrome, gap: f32) -> f32 {
    if lit(chrome) { 0.0 } else { (gap + f::target() - 8.0).max(0.0) }
}

/// Only the words clip beside the tabs: leave room for the sidebar key's shadow.
fn band_start(chrome: Chrome, gap: f32, toggle: Option<El>) -> El {
    let start = row().key("band-start").min_w(0.0).center_y();
    match toggle {
        Some(key) => start.child(key.mr(if lit(chrome) { 6.0 } else { (gap - 8.0).max(2.0) })),
        None => start.pl(words_lead(chrome, gap)),
    }
}

/// The caption buttons' room at the band's end (Windows), from the tray's edge.
fn caption_trail(chrome: Chrome) -> f32 {
    (chrome.trailing - theme::depth::gutter()).max(0.0)
}

/// Where the folders' glyph was at the band's start, in the inbox: how many are unread there, in
/// the band's quiet words ("1,204 unread"), and an account's lasting problem after it in its own
/// words, the stronger tone where only the person can fix it. A press opens the folders drawer
/// as the glyph did (← and G still do), where each account's line has its action (Ryan,
/// 2026-12-02: "get rid of the two dots here… show like how many unread").
/// The unread count's figures: the labels' type, with even-width digits so a rolling one never
/// moves its neighbours.
const UNREAD_FONT: rune::TextStyle = rune::TextStyle::new(13.5, 400.0).lh(19.0).features("'tnum' 1");

fn unread_button(k: &Kit, mail: &Mail, compact: bool) -> El {
    let i = theme::ink(k.dark);
    // The split on screen's unread, where the inbox has splits (Ryan, 2026-12-02: "this number
    // needs to reflect the currently selected category"); else the place's.
    let n = mail.tabs().into_iter().find(|t| t.active).map_or_else(|| mail.band_unread(), |t| t.unread);
    let count = if n > 0 {
        format!("{} unread", crate::mail::dir::grouped(n))
    } else if mail.first_coming_account().is_some() {
        mail.list_name()
    } else {
        "Nothing unread".to_owned()
    };
    let open = matches!(mail.overlay(), Overlay::Switcher { .. });
    let space = mail.space_for(mail.band_scope());
    let label = match space {
        Some(group) => format!("{}, {count}. Folders", group.name),
        None => format!("{count}. Folders"),
    };
    // The number rolls digit by digit as it changes (a split stepped to, mail read), and what's
    // after it slides with its width.
    let said = if compact {
        let label = if n == 0 && mail.first_coming_account().is_none() { "All read".to_owned() } else { count };
        text(label).font(UNREAD_FONT).color(i.muted).group_color(i.text).truncate().shrink().min_w(0.0)
    } else if n > 0 {
        row().key("band-unread").gap(5.0).center_y().child(turn::digits("band-unread", n, UNREAD_FONT, i.muted)).child(text("unread").key("band-unread-word").font(ty::UI).color(i.muted).group_color(i.text))
    } else {
        row().key("band-unread-none").center_y().child(text(count).font(ty::UI).color(i.muted).group_color(i.text))
    };
    let words = if let Some(group) = space.filter(|_| !mail.left_sidebar_on()) {
        let name = text(group.name.clone()).key("band-space").font(ty::TAB_ON).color(i.text).truncate().shrink().min_w(0.0).a11y_hidden();
        row().center_y().min_w(0.0).shrink().gap(8.0).clip_rounded(0.0).child(name)
            .children((n > 0 && !compact).then(|| turn::digits("band-space-unread", n, UNREAD_FONT, i.muted).a11y_hidden()))
    } else {
        row().center_y().min_w(0.0).shrink().clip_rounded(0.0).animated_changes().child(said.a11y_hidden())
    };
    let b = row()
        .key(FOLDERS_KEY)
        .role("button")
        .label(label)
        .help(if open || f::touch() { String::new() } else { "Folders".to_owned() })
        .shortcut_hint(if open { "Esc".to_owned() } else { "←".to_owned() })
        .h(f::target())
        .px(if compact && f::width() < 350.0 { 4.0 } else { 8.0 })
        .min_w(0.0)
        .center_y()
        .radius(8.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_group()
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(words)
        .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::ToggleSwitcher, tx));
    k.interactive(b)
}

/// Where the folders' sheet starts: under the band, on the tray's own top edge, so it floats over
/// the tray alone and its corners register with the tray's. The band, a Mac's traffic lights in
/// it, stays clear above it. (The sheet used to start a gutter from the window's top with a
/// glyph of its own in the band's row, a point under its top edge and beside the lights.)
pub fn drawer_top(chrome: Chrome) -> f32 {
    head(chrome.height).0
}

/// A place's name in the band, and how many in it are unread.
fn place(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let name = mail.title();
    let unread = mail.band_unread();
    row()
        .key("heading")
        .gap(8.0)
        .center_y()
        .min_w(0.0)
        .shrink()
        .child(text(name.clone()).key("title").font(ty::TAB_ON).color(i.text).truncate().shrink().role("heading").label(name))
        .children((unread > 0).then(|| text(crate::mail::dir::grouped(unread)).key("unread").font(ty::META).color(i.faint).mt(2.0).role("status").label(format!("{unread} unread"))))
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

/// The pills' track: its inset round the pills, and a pill's height and side padding.
const TRACK_INSET: f32 = theme::craft::WELL_INSET;
const PILL_H: f32 = 28.0;
const PILL_GAP: f32 = 2.0;
fn pill_pad() -> f32 {
    if f::phone() { 10.0 } else { 14.0 }
}
/// Every pill's name, the one on screen too: one weight, so only the raised pill (and the name's
/// ink) says which is chosen (Ryan, 2026-12-02: "the bold stuff is an anti-signal").
const PILL_FONT: rune::TextStyle = ty::UI;

/// A pill's width: its name, its count and the padding round them.
fn pill_wide(name: &str) -> f32 {
    2.0 * pill_pad() + measure_wide(name, PILL_FONT)
}

/// Caption buttons can take most of a narrow window. In that case a single
/// key opens all the same destinations, including pinned labels and saved splits.
fn split_picker(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let tabs = mail.tabs();
    let name = tabs.iter().find(|t| t.active).map_or("Splits", |t| t.name.as_str());
    let b = row().key("split-picker").role("button").label(format!("Choose split: {name}"))
        .h(f::target()).px(if f::width() < 350.0 { 5.0 } else { 10.0 }).gap(4.0).center_y().shrink().min_w(0.0).max_w(220.0)
        .radius(theme::craft::KEY).focusable(true).focus_ring(2.0, 1.0, i.accent)
        .cursor(rune::Cursor::Pointer).hover_group()
        .child(text(name.to_owned()).font(PILL_FONT).color(i.text).truncate().shrink().min_w(0.0).a11y_hidden())
        .child(icon(&icons::CHEVRON_DOWN, 11.0).color(i.muted).group_color(i.text).a11y_hidden())
        .on_press_tx(|s: &mut App, tx: &mut Tx| {
            let tabs = s.mail.tabs();
            let mut menu = crate::popup::Menu::new();
            for t in &tabs {
                menu = menu.item(rune::PopupItem::new(t.key.as_str(), t.name.as_str()).checked(t.active));
            }
            s.popup_menu(tx, menu, "split-picker", move |s: &mut App, picked, tx| {
                if let Some(tab) = tabs.iter().find(|t| Some(t.key.as_str()) == picked) {
                    s.send(tab.event.clone(), tx);
                }
            });
        });
    k.interactive(theme::craft::press(theme::craft::key(b, k.dark)))
}

/// The inbox's splits and the pinned labels as one centred control: a recessed track with a
/// pill a tab, the one on screen raised out of it (Ryan, 2026-12-02: "centered… like little
/// pods, like inset tabs"). The track is a well and the raised pill a key in it, as every
/// segmented control's are (`theme::craft`). Their names and unread counts as before;
/// where they're more than the band's room they scroll sideways.
///
/// The raised pill is one element in the track, under every name, that slides to the chosen
/// tab on a layout spring: a press mid-slide retargets it from where it is, at the speed it
/// has, and the names over it stay readable the whole way (a shared-element flight drew it
/// above the names, blanking them as it passed).
fn tabs(k: &Kit, mail: &Mail) -> Option<El> {
    let tabs = mail.tabs();
    if tabs.is_empty() {
        return None;
    }
    let i = theme::ink(k.dark);
    let widths: Vec<f32> = tabs.iter().map(|t| pill_wide(&t.name)).collect();
    // A well cut into the canvas; the chosen split is a key in it (theme::craft), its corners
    // concentric with the well's.
    let mut r = theme::craft::well(row().key("tabs-row").h(PILL_H + 2.0 * TRACK_INSET).padding(TRACK_INSET).gap(PILL_GAP).center_y().radius(theme::craft::WELL), k.dark);
    if let Some(at) = tabs.iter().position(|t| t.active) {
        let x = TRACK_INSET + widths[..at].iter().sum::<f32>() + PILL_GAP * at as f32;
        r = r.child(turn::tab_pill(k, [x, TRACK_INSET, widths[at], PILL_H]));
    }
    for (t, w) in tabs.into_iter().zip(widths) {
        let color = if t.active { i.text } else { i.muted };
        let label = if t.unread > 0 { format!("{}, {} unread", t.name, t.unread) } else { t.name.clone() };
        // Its name alone: how many are unread is said once, at the band's start, for the split on
        // screen (Ryan, 2026-12-02: "get rid of these numbers, they don't make sense").
        let words = text(t.name).font(PILL_FONT).color(color).group_color(i.text).a11y_hidden();
        let event = t.event;
        let active = t.active;
        r = r.child(
            row()
                .key(t.key)
                .role("tab")
                .label(label)
                .focus_selected(t.active)
                .w(w)
                .h(PILL_H)
                .center()
                .radius(theme::craft::CELL)
                .focusable(true)
                .focus_ring(2.0, 1.0, i.accent)
                .hover_group()
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(words)
                // Over an open conversation the pills are still the way between the splits: a
                // press goes back to the list, onto the split pressed.
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    if reading(&s.mail) {
                        s.send(Event::Back, tx);
                        if active {
                            return;
                        }
                    }
                    s.send(event.clone(), tx);
                }),
        );
    }
    // The band lands its changes at once; the tabs' pill moves.
    let r = r.animated_changes();
    // Where the command palette grows out of the track (turn::PaletteMotion::Morph), the track is
    // that shape: while the palette is open its room stays, empty, so nothing in the band moves,
    // and it flies back out of the palette as it closes.
    let r = if turn::palette_motion() == turn::PaletteMotion::Morph {
        if matches!(mail.overlay(), Overlay::Commands { .. }) {
            el().key("tabs-row-room").w(tabs_wide(mail)).h(PILL_H + 2.0 * TRACK_INSET).a11y_hidden()
        } else {
            r.matched(turn::PALETTE_SURFACE).matched_crop().motion(turn::LIFT)
        }
    } else {
        r
    };
    Some(row().key("tabs").role("tablist").label("Inbox").min_w(0.0).shrink().scroll_x().scroll_edge_fade(16.0).child(r))
}

/// The band's end, clipped to its region beside the pills so nothing in it runs under them. The
/// clip stands a gutter clear of the region above and below and 6 pt either side, in room the
/// band already has (the gutter over and under its controls, the pills' margin): a key's shadow
/// reaches past its edge, and a clip on the row's own box cut it off flat under the keys.
fn clip_side(end: El, side: f32) -> El {
    const AIR: f32 = 6.0;
    let g = theme::depth::GUTTER;
    end.w(side + 2.0 * AIR).mx(-AIR).px(AIR).h(f::target() + 2.0 * g).my(-g).py(g).min_w(0.0).clip_rounded(0.0)
}

/// Each side's region of the band beside the centred pills: half of what the pills and their
/// 12 pt margins leave of the band's inner width.
fn side_room(mail: &Mail, chrome: Chrome) -> f32 {
    let (start, end) = band_insets(chrome, true);
    let inner = f::width() - start - end;
    ((inner - tabs_wide(mail)) / 2.0 - 12.0).floor().max(0.0)
}

/// The pills' whole width, as `tabs` lays them out.
fn tabs_wide(mail: &Mail) -> f32 {
    let tabs = mail.tabs();
    if tabs.is_empty() {
        return 0.0;
    }
    tabs.iter().map(|t| pill_wide(&t.name)).sum::<f32>() + PILL_GAP * (tabs.len() - 1) as f32 + 2.0 * TRACK_INSET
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
        .radius(8.0)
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

/// Search and Compose, which end every band, and Settings where the right column that holds it
/// isn't shown. Nothing else (Superhuman's band is its tabs, search and compose): demo mail's
/// Add account is in the drawer's foot, the right column's and Settings.
fn band_end(s: &App, k: &Kit, a: Arrangement) -> El {
    let mail = &s.mail;
    let mut end = row().key("band-end").gap(4.0).center_y();
    end = end.child(glyph_button(k, "open-find", &glyphs::SEARCH, "Search", crate::keybindings::primary("find").as_ref().map(keys::label), false, Event::FindOpen));
    if sidebar::can_compose(mail) {
        end = end.child(glyph_button(k, "compose", &icons::COMPOSE, "New message", crate::keybindings::primary("compose").as_ref().map(keys::label), mail.composing_new(), Event::Compose(crate::compose::Mode::New)));
    }
    // A phone's width keeps the band to what's used most: Settings is at the drawer's foot.
    if a.side == 0.0 && !f::phone() {
        end = end.child(settings_glyph(k, mail, crate::native::update_state(s) == crate::native::Update::Ready));
    }
    end
}

/// Settings' glyph; with a new version ready (and no line saying so beside it), an accent dot on
/// it, as the folders' glyph carries an account's mark.
pub fn settings_glyph(k: &Kit, mail: &Mail, update: bool) -> El {
    let open = *mail.overlay() == Overlay::Settings;
    let b = glyph_button(k, "open-settings", &icons::SLIDERS, "Settings", crate::keybindings::primary("settings").as_ref().map(keys::label), open, Event::OpenSettings);
    if !update || open {
        return b;
    }
    let i = theme::ink(k.dark);
    b.label(format!("Settings. {}", crate::words::UPDATE_READY))
        .help(format!("Settings · {}", crate::words::UPDATE_READY))
        .child(el().key("settings-mark").size(7.0, 7.0).radius(3.5).fill(i.accent).border(1.5, i.canvas).pin(None, Some(6.0), Some(5.0), None).transition(crate::parts::bar::update_fade()).a11y_hidden())
}

/// The service is away (more than 3 s): said in the band, before what ends it.
fn away(s: &App, k: &Kit) -> Option<El> {
    let words = s.link_line()?;
    Some(text(words).key("link-line").font(ty::META).color(theme::ink(k.dark).muted).truncate().shrink().min_w(0.0).mr(10.0).role("status").label(words))
}

/// What the list's band has left for the screener's line (parts/clean.rs) once everything else
/// in it has its room: beside the centred pills, the half of the band past them; beside a
/// place's name, what's left after it.
fn line_room(s: &App, a: Arrangement, chrome: Chrome) -> f32 {
    let mail = &s.mail;
    let wide = |words: &str, font: rune::TextStyle| measure_wide(words, font);
    let (x, end) = band_insets(chrome, a.side == 0.0);
    let inner = f::width() - x - end;
    let away = s.link_line().map_or(0.0, |w| wide(w, ty::META) + 10.0);
    // The pills stand where cleanup and the screener don't put their names (parts/clean.rs title).
    if !mail.sender_overlay() && !mail.tabs().is_empty() {
        return (inner - tabs_wide(mail)) / 2.0 - 12.0 - away;
    }
    let words = wide(&mail.title(), ty::TAB_ON) + if mail.band_unread() > 0 { 8.0 + wide(&crate::mail::dir::grouped(mail.band_unread()), ty::META) } else { 0.0 };
    let start = f::text_x().max(x + f::target()) - x;
    // "3 new" after the name, and the service's line, with the gaps between.
    let n = mail.arrived();
    let chip = if n > 0 && list::scrolled() > 1.0 { 14.0 + 16.0 + 11.0 + 5.0 + wide(&format!("{n} new"), weight(ty::META, 520.0)) } else { 0.0 };
    inner - start - words - chip - 12.0 - away
}

/// Opt-in toggle in the Feed band to collapse repeated senders into expandable groups
/// (mail/feed_groups.rs). Styled as a Detent key at rest, latched into a well while active.
fn feed_group_toggle(s: &App, k: &Kit, side: f32) -> Option<El> {
    let mail = &s.mail;
    if !mail.on_feed_list() {
        return None;
    }
    // On a narrow desktop the view key disappears, leaving room for the layers glyph.
    // Reserve the reading controls before deciding whether the label also fits.
    let reserve = if super::split::active(s) && mail.split_key().is_some() && !mail.composing_new() {
        actions_wide(mail) - 2.0 * f::target() - KEY_GAP - STEP_GAP
    } else if !f::touch() && super::split::fits(s.window_width.get(), mail.left_sidebar_on()) {
        f::target()
    } else {
        0.0
    };
    let room = side - reserve - KEY_GAP;
    if room < f::target() {
        return None;
    }
    let on = mail.feed_grouped();
    let label = if on { "Show Feed as flat list" } else { "Group Feed by sender" };
    let i = theme::ink(k.dark);
    let btn = if room >= measure_wide("Group by sender", ty::UI) + 41.0 {
        let content = row()
            .px(10.0)
            .gap(6.0)
            .center_y()
            .child(icon(&icons::LAYERS, 15.0).color(if on { i.text } else { i.muted }).a11y_hidden())
            .child(text("Group by sender").font(ty::UI).color(if on { i.text } else { i.muted }).a11y_hidden());
        let b = crate::parts::bar::button::<App>(k, "feed-group-toggle", label, false, content, Event::ToggleFeedGroups)
            .h(f::target())
            .help(label.to_owned())
            .focus_selected(on);
        if on { theme::craft::well(b, k.dark) } else { theme::craft::press(theme::craft::key(b, k.dark)) }
    } else {
        glyph_button(k, "feed-group-toggle", &icons::LAYERS, label, None, on, Event::ToggleFeedGroups).focus_selected(on)
    };
    Some(btn.mr(KEY_GAP))
}

/// The list's band: the folders' glyph at its start, the inbox's splits centred on the window as
/// inset pills (a place without splits says its name after the glyph), and only what's
/// passing at its end (the screener's line, the service being away). Search, compose and
/// Settings aren't in it (Ryan, 2026-12-02: "nobody's going to click on this, so just hide
/// that"): they're keys (/, C, ⌘,), ⌘K, and the floating bar (dock.rs).
fn list_band(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    let mail = &s.mail;
    let (b, gap) = band("list-bar", chrome, a.side == 0.0);
    let side = side_room(mail, chrome);
    // The band's row height whether anything's in it or not: a conversation's actions leaving it
    // as one closes stay where they were drawn (an empty end was 0 high, and they dropped 16 pt
    // to its middle on their way out).
    let end = row()
        .key("band-end")
        .h(f::target())
        .center_y()
        .justify_end()
        .children(crate::parts::clean::new_senders(s, k, || line_room(s, a, chrome)))
        .children(away(s, k))
        // The first download, quietly, while the inbox is already in use (onboard::backfill: the
        // engine's numbers).
        .children(crate::onboard::backfill(s).map(|b| crate::onboard::kit::backfill(k, b)))
        // A scene's demo mail: what it is, and Add your mail.
        .children(s.onboard.demo.then(|| crate::onboard::kit::demo_band(k)))
        // Opt-in Feed sender grouping toggle (mail/feed_groups.rs).
        .children(feed_group_toggle(s, k, side))
        // Split view's conversation's actions, and the view button (shell/split.rs).
        .children(super::split::band_tail(s, k));
    let title = crate::parts::clean::title(k, mail);
    let toggle = sidebar::show_button(s, k);
    let leading = band_start(chrome, gap, toggle);
    match tabs(k, mail).filter(|_| title.is_none()) {
        // The pills stand on the band's centre, on top. Each side has its own fixed region, the
        // half of the band the pills leave, and what's in it is clipped and truncated inside it:
        // nothing in the band runs under the pills at any width (Ryan, 2026-12-02: an account's
        // error ran under them).
        Some(tabs) => {
            // Give Folders the unused end of the band before shrinking the tab
            // scroller. Otherwise 3 tabs and the caption buttons leave a 0 pt hit area.
            let compact = side < 136.0;
            let leading = if compact { leading.pl(0.0) } else { leading };
            let words = row().min_w(0.0).shrink().center_y().clip_rounded(0.0)
                .child(turn::lead_slot(unread_button(k, mail, compact).shrink().min_w(0.0)))
                .children(arrived(k, mail).map(|e| e.ml(14.0).shrink().min_w(0.0)));
            let min_start = if f::width() < 350.0 { 76.0 } else { 100.0 };
            let start_w = side.max(min_start);
            let start = leading.w(start_w).child(words);
            if 2.0 * side < min_start && f::phone() {
                return b.child(start).child(el().grow(1.0).min_w(6.0).a11y_hidden()).child(split_picker(k, mail));
            }
            let end = clip_side(end, (2.0 * side - start_w).max(0.0));
            b.child(start).child(el().grow(1.0).min_w(0.0).a11y_hidden()).child(tabs.mx(12.0)).child(el().grow(1.0).min_w(0.0).a11y_hidden()).child(end)
        }
        // Elsewhere (Sent, a label, cleanup) the place's name opens the drawer, in the glyph's
        // place. Account problems are the drawer's account lines', never the band's.
        None => {
            let name = title.unwrap_or_else(|| place(k, mail));
            let i = theme::ink(k.dark);
            let label = format!("{}. Folders", mail.title());
            let start = k.interactive(
                row()
                    .key(FOLDERS_KEY)
                    .role("button")
                    .label(label)
                    .help(if f::touch() { String::new() } else { "Folders".to_owned() })
                    .shortcut_hint("←".to_owned())
                    .h(f::target())
                    .px(8.0)
                    .gap(8.0)
                    .min_w(0.0)
                    .center_y()
                    .radius(8.0)
                    .focusable(true)
                    .focus_ring(2.0, 1.0, i.accent)
                    .cursor(rune::Cursor::Pointer)
                    .clip_rounded(0.0)
                    .child(name)
                    .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::ToggleSwitcher, tx)),
            );
            b.child(leading.shrink().child(turn::lead_slot(start)))
                .children(arrived(k, mail).map(|e| e.ml(14.0)))
                .child(el().key("spacer").grow(1.0).min_w(12.0).a11y_hidden())
                .child(end)
        }
    }
}

/// The band while searching: the field, on the rows' text, and close.
fn find_band(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    if s.mail.finder().is_none() {
        return el();
    }
    let i = theme::ink(k.dark);
    let (b, gap) = band("search-bar", chrome, a.side == 0.0);
    // It goes at once as search closes, with the results under it.
    // The field is a well in the canvas, as the splits' track is, at the same height and with
    // the same corners: its glyph over the rows' unread dots and its words on their text
    // (theme::craft).
    let nav_toggle = sidebar::show_button(s, k);
    let (left, right) = band_insets(chrome, a.side == 0.0);
    let nav = if nav_toggle.is_some() { f::target() + 8.0 } else { 0.0 };
    let room = a.main - left - right - nav - 10.0 - f::target();
    // Reserve Clear even before typing, so the caret stays put. Drop the decorative
    // glyph before the field pushes Clear out of the well and onto Close.
    let status = s.link_line().map_or(0.0, |w| measure_wide(w, ty::META) + 10.0);
    let compact = room - status < f::target() + gap + 80.0 + 26.0 + 6.0;
    let has_text = !s.find.text.is_empty();
    let clear = has_text.then(|| {
        let icon = icon(&icons::CLOSE, 13.0).color(i.muted).a11y_hidden();
        crate::parts::bar::button::<App>(k, "find-clear", "Clear search text", false, icon, Event::FindText(String::new()))
            .help("Clear search text").size(26.0, 26.0).center().radius(6.0)
    });
    let well = theme::craft::well(row().key("search-well").h(PILL_H + 2.0 * TRACK_INSET).grow(1.0).min_w(room.clamp(0.0, 122.0)).center_y().radius(theme::craft::WELL).pr(if has_text { 6.0 } else { 14.0 }), k.dark)
        .children((!compact).then(|| row().size(f::target(), f::target()).center().child(icon(&glyphs::SEARCH, 16.0).color(i.muted)).a11y_hidden()))
        .child(el().w(if compact { 10.0 } else { gap }).a11y_hidden())
        .child(places::find_field(s, k, compact))
        .children(clear);
    b.transition(rune::Transition::none())
        .children(nav_toggle.map(|t| t.mr(8.0)))
        .child(well)
        .child(el().w(10.0).a11y_hidden())
        .children(away(s, k))
        .child(glyph_button(k, "find-close", &icons::CLOSE, "Close search", Some("Esc".into()), false, Event::FindClose))
}

/// The band over the attachment browser: back to where it was opened, its name and how many.
fn files_band(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    let mail = &s.mail;
    let (b, gap) = band("files-bar", chrome, a.side == 0.0);
    let nav_toggle = sidebar::show_button(s, k);
    let gap = (gap - 8.0).max(8.0);
    let (left, right) = band_insets(chrome, a.side == 0.0);
    let key = f::target();
    let nav = if nav_toggle.is_some() { key + 6.0 } else { 0.0 };
    let room = a.main - left - right - nav - key - gap - 12.0;
    // A narrow Windows frame can leave just 28 pt for the heading with both keys.
    let paired = f::phone() && sidebar::can_compose(mail);
    let more = paired && room < 2.0 * key + 4.0 + 72.0;
    let actions = if paired && !more { 2.0 * key + 4.0 } else { key };
    let compact = f::phone() && room - actions < 120.0;
    b.children(nav_toggle.map(|t| t.mr(6.0)))
        .child(actions::back_glyph::<App>(k, &mail.browse_back_name()))
        .child(el().w(gap).a11y_hidden())
        .child(crate::parts::browse::title(k, mail, compact))
        .child(el().key("spacer").grow(1.0).min_w(12.0).a11y_hidden())
        .children(away(s, k))
        .child(if more { places::browse_more(k) } else { band_end(s, k, a) })
}

/// The list's band for what's on screen: search's field while searching, the attachment
/// browser's while it's open, else the list's own.
pub(super) fn list_band_for(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    let mail = &s.mail;
    if mail.browse_place().is_some() {
        files_band(s, k, a, chrome)
    } else if mail.finder().is_some() && mail.split_shown().is_none() {
        find_band(s, k, a, chrome)
    } else {
        list_band(s, k, a, chrome)
    }
}

/// The list, under the band. Under search's results, a conversation or a message being written
/// it stays as it was, out of reach of the keys, the pointer and assistive technology; under a
/// conversation it has faded out, its rows sunk a few points behind it (turn::list_fade, slot),
/// and they slot back up into their places once the conversation has gone.
pub(super) fn list_pane(s: &App, k: &Kit, chrome: Chrome, covered: bool) -> El {
    let mail = &s.mail;
    // A split of the person's own is a page of its own, its results over the whole of it: the
    // mailbox's list isn't built under them (it comes back with its own page).
    let page = mail.page();
    let own = mail.split_shown().is_some() && page.starts_with("own-");
    let mut room = col().key("list-room").w_full().h_full().min_h(0.0).children((!own && !mail.in_drafts()).then(|| list::message_list::<App>(k, mail)));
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
    if mail.sender_overlay() {
        body = body.child(crate::parts::clean::layer(s, k));
    }
    if mail.finder().is_some() {
        let results = places::find_results(s, k);
        // Keep the search scroll position, but only the Files grid takes input.
        body = body.child(if mail.browse_place().is_some() { results.inert().a11y_hidden() } else { results });
    }
    // The attachment browser takes the list's place, search's too (parts/browse.rs).
    if mail.browse_place().is_some() {
        body = body.child(crate::parts::browse::layer(s, k));
    }
    // An account whose mail isn't coming in is a notice once, then its own line's (Mail::present,
    // app::tend_troubles): nothing between the band and the list moves it.
    // The tab's page: what's under the band that belongs to the list on screen, the brief with it.
    let tabs: Vec<String> = mail.tabs().into_iter().map(|t| t.key).collect();
    let page = turn::page(&page, &tabs, crate::parts::brief::page(s, k, body));
    // The main landmark: F6 goes from the list to the morning brief and the panes beside it, and
    // comes back to the list it left. The band stands over its top (view), in its own layer.
    let _ = chrome;
    let pane = col().key("list-pane").role("main").label("Mail").w_full().h_full().min_h(0.0).transition(rune::Transition::none()).child(turn::pages(page));
    let pane = turn::list_fade(pane, covered);
    if covered { pane.inert().a11y_hidden() } else { pane }
}

/// Between the band's keys, and before the pair of steps at its end.
pub(super) const KEY_GAP: f32 = 6.0;
pub(super) const STEP_GAP: f32 = 14.0;

fn agents_wide(mail: &Mail) -> f32 {
    let agents: f32 = crate::contributed::hovering(mail).iter().map(|e| measure_wide(e.hover.as_deref().unwrap_or(""), ty::META) + 16.0).sum();
    if agents > 0.0 { agents + KEY_GAP } else { 0.0 }
}

/// What the conversation's actions take at the band's end, near enough: its agents' commands
/// (OpenCode), Done, Remind me and More, a gap, and Previous and Next.
fn actions_wide(mail: &Mail) -> f32 {
    let t = f::target();
    // Keys, 6 pt apart (reader_actions), a wider gap, and the pair of steps; then the view key
    // after another (shell/split.rs).
    agents_wide(mail) + 3.0 * t + 2.0 * KEY_GAP + STEP_GAP + 2.0 * t + KEY_GAP + STEP_GAP + t
}

/// Whether the band over a conversation keeps the pills, centred, with the conversation's actions
/// beside them: the list's band had them, and its end has room for the actions (a narrow window
/// gives the pills' place up to its actions, as it did before).
fn pills_stay(s: &App, chrome: Chrome) -> bool {
    let mail = &s.mail;
    mail.browse_place().is_none() && !mail.tabs().is_empty() && mail.finder().is_none() && !mail.sender_overlay() && side_room(mail, chrome) >= actions_wide(mail)
}

/// Back, where the unread count was and in its words' type: "‹ Important", the list's name,
/// the chevron over the rows' unread dots and the name where the count's first figure stood.
fn back_button(k: &Kit, mail: &Mail, lit: bool, compact: bool) -> El {
    let i = theme::ink(k.dark);
    let place = if mail.has_reply_source() {
        "Reply".to_owned()
    } else {
        mail.browse_place().map_or_else(|| mail.list_name(), |p| p.title.clone())
    };
    // The chevron's room before the name, beyond the 8 pt the count's button has.
    const CHEVRON: f32 = 14.0;
    const GAP: f32 = 4.0;
    const PAD: f32 = 6.0;
    let b = row()
        .key("band-back")
        .role("button")
        .label(format!("Back to {place}"))
        .help(if f::touch() { String::new() } else { format!("Back to {place}") })
        .shortcut_hint("Esc".to_owned())
        .h(f::target())
        .pl(if compact { (f::target() - CHEVRON) / 2.0 } else { PAD })
        .pr(if compact { (f::target() - CHEVRON) / 2.0 } else { 8.0 })
        // The chevron hangs out over the rows' unread dots; past the traffic lights it has no
        // room to, and the button starts where the band does.
        .ml(if lit || compact { 0.0 } else { 8.0 - PAD - CHEVRON - GAP })
        .gap(GAP)
        .min_w(0.0)
        .center_y()
        .radius(8.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_group()
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(icon(&icons::BACK, CHEVRON).color(i.muted).group_color(i.text).a11y_hidden())
        .children((!compact).then(|| text(place).font(ty::UI).color(i.muted).group_color(i.text).truncate().shrink().min_w(0.0).a11y_hidden()))
        .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::Back, tx));
    k.interactive(b)
}

/// The conversation's actions, at the band's end: the agents' commands (OpenCode), what's dealt
/// with at a glance (Done, Remind me), More, and Previous and Next. Keyed reader-bar, the bar
/// they had of their own before the band stayed (polish gate's opencode check).
fn reader_actions(s: &App, k: &Kit, room: f32) -> Option<El> {
    let mail = &s.mail;
    let key = mail.open_key().filter(|_| !mail.composing_new())?;
    reader_actions_for(s, k, key, Some(room))
}

/// Zen supplies the actual room after Back and the window controls. Split uses
/// its own fixed region and has the list beside the conversation in place of steps.
pub(super) fn reader_actions_for(s: &App, k: &Kit, key: &inbox_api::Key, zen_room: Option<f32>) -> Option<El> {
    let mail = &s.mail;
    let summary = mail.summary(key)?;
    let can_write = crate::compose::can_compose(mail.directory(), &key.account) != crate::compose::Can::No;
    let acts = actions::reading_actions(summary, mail.rights(key), can_write, thread::reaches_others(mail, key));
    let mut b = row().key("reader-bar").role("toolbar").label("Conversation").gap(KEY_GAP).center_y().transition(turn::reader_actions());
    // Keep More first in the budget, followed by Done, Remind me, then
    // Previous/Next as a pair. Contributed actions are also in More.
    let t = f::target();
    let mut left = zen_room.unwrap_or(f32::INFINITY) - t;
    let done = acts.iter().find(|a| matches!(a.event, Event::Archive)).filter(|_| left >= t + KEY_GAP);
    if done.is_some() {
        left -= t + KEY_GAP;
    }
    let remind = f::width() >= 440.0 && mail.can_remind(key) && left >= t + KEY_GAP;
    if remind {
        left -= t + KEY_GAP;
    }
    let steps = if zen_room.is_some() && left >= STEP_GAP + 2.0 * t + KEY_GAP { actions::step_buttons::<App>(k, mail) } else { None };
    if steps.is_some() {
        left -= STEP_GAP + 2.0 * t + KEY_GAP;
    }
    if left >= agents_wide(mail) {
        b = b.children(crate::parts::agents::hover_buttons::<App>(k, mail, key));
    }
    if let Some(a) = done {
        b = b.child(glyph_button(k, "reader-archive", a.icon, a.label, a.key.as_ref().map(keys::label), false, a.event.clone()));
    }
    if remind {
        b = b.child(glyph_button(k, "reader-remind", &icons::CLOCK, crate::words::REMIND, crate::keybindings::primary("remind").as_ref().map(keys::label), false, Event::CommandsWith(crate::mail::commands::REMIND_VERB.into())));
    }
    b = b.child(places::more_button(k, key.clone()));
    // Previous and next; where it stands ("7 of 30") is in their names, not beside them.
    if let Some(pair) = steps {
        b = b.child(el().w(STEP_GAP - 2.0 * KEY_GAP).a11y_hidden()).child(pair);
    }
    Some(b)
}

/// The band over a conversation (or a new message): the list's band, kept. The pills stay
/// centred on the split it came from, the unread count's place is Back to it, and the
/// conversation's actions are at its end, where the list's passing lines were (Ryan, 2026-12-02:
/// "we lose this up here… no structure carries over"). A window too narrow for the pills and the
/// actions both gives the pills' place up, and a short one puts the subject there, as before.
fn reading_band(s: &App, k: &Kit, a: Arrangement, chrome: Chrome) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let (b, gap) = band("list-bar", chrome, a.side == 0.0);
    let toggle = sidebar::show_button(s, k);
    let view = super::split::toggle(s, k);
    let (start, trail) = band_insets(chrome, a.side == 0.0);
    let t = f::target();
    let inner = f::width() - start - trail;
    let sidebar = if toggle.is_some() { t + KEY_GAP } else { 0.0 };
    let layout = if view.is_some() { t + STEP_GAP } else { 0.0 };
    // Short windows put the only subject here. Give it room between Back
    // and More before fitting the optional words and extra actions.
    let available = inner - sidebar - layout - 8.0;
    let title = if chrome.height < SHORT && mail.open_key().is_some() && !mail.composing_new() { (available - 2.0 * t).clamp(0.0, 120.0) } else { 0.0 };
    let compact = available - title < 100.0 + 2.0 * t + KEY_GAP;
    let lead = sidebar + if compact { t } else { 100.0 };
    let room = inner - lead - title - 8.0;
    let back = back_button(k, mail, lit(chrome) || toggle.is_some(), compact);
    let leading = band_start(chrome, gap, toggle);
    let leading = if compact { leading.pl(0.0) } else { leading };
    let end = row().key("band-end").center_y().justify_end().animated_changes().children(away(s, k)).children(reader_actions(s, k, room - layout)).children(view.map(|b| b.ml(STEP_GAP)));
    match tabs(k, mail).filter(|_| pills_stay(s, chrome)) {
        Some(tabs) => {
            let side = side_room(mail, chrome);
            let start = leading.w(side).child(row().min_w(0.0).shrink().center_y().clip_rounded(0.0).child(turn::lead_slot(back.shrink().min_w(0.0))));
            b.child(start).child(el().grow(1.0).min_w(0.0).a11y_hidden()).child(tabs.mx(12.0)).child(el().grow(1.0).min_w(0.0).a11y_hidden()).child(clip_side(end, side))
        }
        None => {
            let subject = mail.open_key().filter(|_| title > 0.0).map(|key| thread::conversation_title(mail, key, mail.summary(key)));
            b.child(leading.shrink().min_w(lead).child(turn::lead_slot(back.shrink().min_w(t))))
                .children(subject.map(|t| text(t.clone()).key("band-subject").font(weight(ty::UI, 600.0)).color(i.text).truncate().shrink().min_w((title - 6.0).max(0.0)).ml(6.0).role("heading").level(1).label(t.clone()).help(t)))
                .child(el().key("spacer").grow(1.0).min_w(8.0).a11y_hidden())
                .child(end.max_w(room.max(t)))
        }
    }
}

/// The conversation, or a new message, in the list's place, under the band: it fades in over
/// the list as it opens, whole and still, and out as it closes (turn::page_fade).
fn reader_pane(s: &App, k: &Kit, chrome: Chrome) -> El {
    let mail = &s.mail;
    // A short window's band carries the subject where the pills give way (reading_band).
    let short = chrome.height < SHORT && !mail.composing_new() && !pills_stay(s, chrome);
    let base = if mail.on_feed() { Layout::Column.feed() } else { Layout::Column.reader() };
    let look = crate::layout::ReaderLook { title_in_band: short, ..base };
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
    // It fades in whole as it comes, and out as it goes; inside it, the next conversation and
    // everything else are cuts (shell/turn.rs).
    turn::page_fade(col().key("reader-pane"))
        .instant_changes()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(col().key("reader-body").w_full().grow(1.0).min_h(0.0).child(body))
}

pub fn view(s: &App, k: &Kit, chrome: Chrome) -> El {
    // The first run, until an account of the person's own is here (onboard/: its tick shows it
    // whenever the directory has none).
    if let Some(page) = crate::onboard::view(s, k, chrome) {
        return page;
    }
    // Split view: the list in a column, the conversation beside it (shell/split.rs).
    if super::split::active(s) {
        return super::split::view(s, k, chrome);
    }
    let a = arrange(s, chrome.width);
    // The reader is laid out for the width it has this frame, not the last one's.
    thread::set_pane_now(Some(a.main));
    let shown = reader_visible(s);
    // One band over the list and the conversation alike, so what's in it stays put as a
    // conversation opens and closes (reading_band). First in the tree, for the keys, and
    // painted over the panes.
    // When the docked left sidebar is open, it sits under macOS's traffic lights; the mail band
    // beside it starts cleanly on the tray's own leading edge.
    let main_chrome = if a.nav > 0.0 { Chrome { lights: 0.0, ..chrome } } else { chrome };
    let band = if shown { reading_band(s, k, a, main_chrome) } else { list_band_for(s, k, a, main_chrome) };
    let (head, _) = head(chrome.height);
    let gutter = theme::depth::gutter();
    // The tray (tier 1): its ground and hairline, then what it holds, clipped a hair inside the
    // hairline so nothing in it (a day's heading held at the top, a designed message's own
    // ground) ever paints over the edge. The list and the conversation are both in it, so the
    // frame stays still as one takes the other's place.
    let ground = theme::depth::tray(el().key("tray").pin(Some(0.0), Some(head), Some(0.0), Some(0.0)), k.dark).a11y_hidden();
    let mut held = el().key("tray-held").pin(Some(1.0), Some(head + 1.0), Some(1.0), Some(1.0)).clip_rounded(theme::depth::TRAY - 1.0).child(list_pane(s, k, main_chrome, shown).absolute(0.0, 0.0));
    if shown {
        held = held.child(reader_pane(s, k, main_chrome));
    }
    let main = el().key("main").w(a.main).h_full().min_w(0.0).child(band.absolute(0.0, 0.0).paint_order(1)).child(ground).child(held);
    let nav_el = (a.nav > 0.0).then(|| sidebar::docked(s, k, chrome, crate::native::update_state(s) == crate::native::Update::Ready).mr(gutter));
    // The canvas (tier 0) is the window's own fill (shell/mod.rs): the tray (and docked sidebar
    // when open) stand a gutter in from its sides and foot, under the band.
    let split = row().key("split").w_full().h_full().px(gutter).pb(gutter + f::safe()[2].min(gutter)).children(nav_el).child(main);
    // Arriving from the first run's last step: the inbox rises in as the page lifts away.
    if s.onboard.arriving {
        return split.transition(rune::Transition::offset(0.0, 22.0).combined(rune::Transition::opacity()).springs(rune::SpringPair::new(rune::Spring::new(0.6, 0.0), rune::Spring::NONE))).enter_delay(0.2);
    }
    split
}
