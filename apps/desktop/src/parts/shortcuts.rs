//! The keyboard shortcuts (?): every key Crypt has, wherever it acts, grouped as Superhuman's
//! help is (`mail::commands::sheet`, which reads each line's keys from the keys the commands
//! bind, so what it says is what works), each line its words and then its keys as keycaps, "then"
//! inside a pair and "or" between choices. As Superhuman's shortcuts help (spec.md 3.3): a pane
//! at the window's right, the right pane's width and the whole height, on the sidebar's ground
//! with a soft shadow, over the right pane with nothing dimmed; a close glyph, a filter field
//! that narrows the lines as it's typed in, then the groups. Shown whole in one frame.
//!
//! Keys: it opens on its body, which takes them: J, K and the arrows scroll a row, Space and
//! Shift-Space a page; Escape or ? closes it; letters never reach the mailbox behind. Tab reaches
//! the filter, whose Escape closes too.

use std::cell::Cell;

use rune::{Color, El, Shadow, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::host::Host;
use crate::icons;
use crate::mail::{Event, Mail, Overlay};
use crate::parts::keycap;
use crate::theme::{self, frame as f, ty};

/// The pane's scroll viewport.
const KEY: &str = "shortcuts-scroll";
/// The filter field.
const FILTER_KEY: &str = "shortcuts-filter";
/// A line (Superhuman's 24); J and K scroll by one.
const ROW_H: f32 = 24.0;
/// The pane's shadow: 0 0 30 black at 15% (spec.md 3.3, `.ShortcutsHelp`).
const SHADOW: Shadow = Shadow { x: 0.0, y: 0.0, blur: 30.0, spread: 0.0, color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.15 }, inset: false };

thread_local! {
    /// Where the body is scrolled: (offset, end, viewport height).
    static SCROLL: Cell<Option<(f32, f32, f32)>> = const { Cell::new(None) };
    /// A scene's ask: open scrolled to the end.
    static TO_END: Cell<bool> = const { Cell::new(false) };
    /// The filter hasn't been typed in since the pane opened: it shows empty (the field shares
    /// the command menu's edit, which may still hold what was typed there).
    static FRESH: Cell<bool> = const { Cell::new(true) };
}

/// For a scene: the sheet open now is shown scrolled to its end.
pub fn open_at_end() {
    TO_END.set(true);
}

/// Superhuman's 70% (a line's words): between the text's 90 and muted's 65 of the theme.
fn seventy(i: &theme::Ink) -> Color {
    let m = |a: f32, b: f32| a + (b - a) * 0.2;
    Color { r: m(i.muted.r, i.text.r), g: m(i.muted.g, i.text.g), b: m(i.muted.b, i.text.b), a: m(i.muted.a, i.text.a) }
}

/// A key's caps: on a Mac its modifiers one by one and the key ("⌘", "⇧", "A"); elsewhere
/// the parts of "Ctrl+Shift+A".
fn split_caps(key: &str) -> Vec<String> {
    if !crate::keys::mac() && key.len() > 1 && key.contains('+') {
        return key.split('+').filter(|p| !p.is_empty()).map(str::to_owned).collect();
    }
    let mut caps = Vec::new();
    let mut rest = key;
    while let Some(c) = rest.chars().next().filter(|c| matches!(c, '⌘' | '⇧' | '⌥' | '⌃')).filter(|_| rest.chars().count() > 1) {
        caps.push(c.to_string());
        rest = &rest[c.len_utf8()..];
    }
    caps.push(rest.to_owned());
    caps
}

/// The keys as keycaps: "then" between a pair's keys ("G then I"), "or" between choices.
pub(crate) fn caps(k: &Kit, keys: &str) -> El {
    // A narrow window (or a large text size) still has a keyboard: only a finger hides them.
    if theme::frame::finger() {
        return el();
    }
    let i = theme::ink(k.dark);
    let word = |w: &str| text(w.to_owned()).font(ty::META).color(i.faint);
    // At their natural width on one line: the words give way to them.
    let mut r = row().key("shortcut-keys").gap(4.0).center_y().a11y_hidden();
    for (n, choice) in keys.split(" or ").enumerate() {
        if n > 0 {
            r = r.child(word("or"));
        }
        for (m, key) in choice.split(' ').filter(|p| !p.is_empty()).enumerate() {
            // "1, 2, 3": keys side by side.
            let key = key.trim_end_matches(',');
            if m > 0 && !choice.contains(',') {
                r = r.child(word("then"));
            }
            for cap in split_caps(key) {
                r = r.child(keycap::chip(k, &cap));
            }
        }
    }
    r
}

/// A line, one line 24 tall: its words 2rem in, taking all the room its keys leave (an ellipsis
/// only where they still don't fit, the whole name in the tooltip and the accessible name); its
/// keys as keycaps 4 apart, right-aligned at the pane's padding at their natural width; the line
/// under the pointer on white at 5%. Spoken "words, keys".
fn shortcut_row(k: &Kit, key: String, words: &str, keys: &str) -> El {
    let i = theme::ink(k.dark);
    row()
        .key(key)
        .role("listitem")
        .label(format!("{words}, {keys}"))
        .help(words.to_owned())
        .w_full()
        .h(ROW_H)
        .pl(2.0 * f::rem())
        .center_y()
        .hover(i.hover)
        .child(text(words.to_owned()).key("shortcut-name").font(ty::DIALOG_ROW).color(seventy(&i)).truncate().grow(1.0).shrink().min_w(0.0).mr(8.0).a11y_hidden())
        .child(caps(k, keys))
}

/// A group's title: 12/20 at 600 in the strong tone, 2rem in.
fn heading(k: &Kit, key: String, name: &str, first: bool) -> El {
    let i = theme::ink(k.dark);
    row().key(key).w_full().pt(if first { 0.0 } else { 16.0 }).pb(4.0).pl(2.0 * f::rem()).child(text(name.to_owned()).font(ty::HEADING.lh(20.0)).color(i.strong).role("heading"))
}

/// The groups with a line whose words or keys hold `filter`, each with only those lines.
fn column(k: &Kit, groups: &[(usize, crate::mail::commands::SheetGroup)], filter: &str) -> El {
    let q = filter.trim().to_lowercase();
    let mut c = col().w_full();
    let mut first = true;
    for (n, (name, lines)) in groups {
        let shown: Vec<_> = lines.iter().enumerate().filter(|(_, (w, k))| q.is_empty() || w.to_lowercase().contains(&q) || k.to_lowercase().contains(&q)).collect();
        if shown.is_empty() {
            continue;
        }
        let mut list = col().key(format!("shortcuts-list-{n}")).role("list").label(*name).w_full();
        for (m, (words, keys)) in shown {
            list = list.child(shortcut_row(k, format!("shortcut-{n}-{m}"), words, keys));
        }
        c = c.child(heading(k, format!("shortcuts-group-{n}"), name, first)).child(list);
        first = false;
    }
    if first {
        let i = theme::ink(k.dark);
        c = c.child(row().key("shortcuts-none").w_full().min_h(ROW_H).pl(2.0 * f::rem()).child(text(format!("No keys match “{}”", filter.trim())).font(ty::DIALOG_ROW).color(i.muted).wrap().role("status")));
    }
    c
}

/// The body scrolled by the keys: a row for J, K and the arrows, a page less two rows for
/// Space (Shift-Space back), as the reader pages.
fn scroll_keys<S: Host>(_s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    let (y, max, view) = SCROLL.get().unwrap_or((0.0, f32::INFINITY, 400.0));
    let page = (view - 2.0 * ROW_H).max(ROW_H);
    let to = match &ev.key {
        rune::Key::Down => y + ROW_H,
        rune::Key::Up => y - ROW_H,
        rune::Key::Text(t) if t == " " => {
            if ev.mods.shift {
                y - page
            } else {
                y + page
            }
        }
        rune::Key::Text(t) if t == "j" && !ev.mods.shift => y + ROW_H,
        rune::Key::Text(t) if t == "k" && !ev.mods.shift => y - ROW_H,
        _ => return false,
    };
    // On the grid, whatever a trackpad left it at.
    let to = (to / ROW_H).round() * ROW_H;
    tx.scroll_to_instant(KEY, 0.0, to.clamp(0.0, max.max(0.0)));
    true
}

/// Mounts the pane in `layer` while it's open; `query` is the edit its filter shares with the
/// command menu (closed while this is open).
pub fn sheet<S: Host>(k: &Kit, mail: &Mail, query: &TextEdit, layer: &mut Vec<El>) {
    if *mail.overlay() != Overlay::Shortcuts {
        // Each opening starts at the top, its filter empty.
        SCROLL.set(None);
        TO_END.set(false);
        FRESH.set(true);
        return;
    }
    let i = theme::ink(k.dark);
    let title = crate::words::KEYBOARD_SHORTCUTS;
    let rem = f::rem();
    // The right pane's width (`frame::side`, the contract's clamp), so the two never drift.
    let w = f::side(f::window());
    let blank = TextEdit::new("");
    let shown = if FRESH.get() { &blank } else { query };
    let groups: Vec<_> = crate::mail::commands::sheet(mail).into_iter().enumerate().collect();
    let body = col().key("shortcuts-body").w_full().pb(ROW_H * 2.0).child(column(k, &groups, &shown.text));
    // The filter: 28 tall, 16/24, a 1 pt underline in the field's colours (no bar at its edge:
    // the contract's standing exception), Escape closing as it does from the body.
    let field = rune::text_input(shown, ty::SEARCH)
        .key(FILTER_KEY)
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(i.name)
        .placeholder("Filter", i.faint)
        .caret(i.text, k.selection())
        .label("Filter keyboard shortcuts")
        .on_edit(|s: &mut S| {
            let e = s.query_edit();
            // The first edit since opening starts from nothing.
            if FRESH.replace(false) {
                let focused = e.focused;
                *e = TextEdit::new("");
                e.focused = focused;
            }
            e
        })
        .on_input_change(|_s: &mut S, tx: &mut Tx| {
            tx.scroll_to_instant(KEY, 0.0, 0.0);
        })
        .on_input_key(|s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            if matches!(ev.key, rune::Key::Escape) {
                s.send(Event::CloseOverlay, tx);
                return true;
            }
            false
        });
    // The underline takes the bar's colour while the keys are in the field.
    let filtering = !FRESH.get() && query.focused;
    let header = row()
        .key("header")
        .w_full()
        .h(28.0)
        .mt(28.0)
        .mb(24.0)
        .gap(12.0)
        .center_y()
        .child(
            col()
                .key("shortcuts-filter-row")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h(28.0)
                .child(row().w_full().h(27.0).center_y().child(field))
                .child(el().w_full().h(1.0).fill(if filtering { i.bar } else { i.underline }).a11y_hidden()),
        )
        .child(
            row()
                .key("shortcuts-close")
                .role("button")
                .label("Close")
                .help("Close · Esc")
                .size(20.0, 20.0)
                // The glyph's own edge 2rem from the pane's.
                .mr(-4.0)
                .center()
                .radius(10.0)
                .focusable(true)
                .focus_ring(2.0, 1.0, i.accent)
                .cursor(rune::Cursor::Pointer)
                .child(icon(&icons::CLOSE, 12.0).color(i.glyph).a11y_hidden())
                .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::CloseOverlay, tx)),
        );
    // Opens on its body, as before: the keys scroll it and nothing is armed.
    let scroll = col()
        .key(KEY)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        // A scene's (open_at_end): held at the end from its first frame.
        .scroll(rune::ScrollSpec { stick_bottom: TO_END.get() })
        .scroll_edge_fade(6.0)
        .focusable(true)
        .tab_index(-1)
        .autofocus()
        .no_focus_ring()
        .on_scroll_offset(|at: rune::ScrollPos| SCROLL.set(Some((at.offset[1], at.max[1], at.viewport[1]))))
        .on_key(scroll_keys::<S>)
        .child(body.transition(rune::Transition::none()));
    let pane = col()
        .key("shortcuts-dialog")
        .role("dialog")
        .label(title)
        .w(w)
        .h_full()
        .px(2.0 * rem)
        .fill(i.sidebar)
        // Shown whole in one frame and gone in one; nothing dimmed behind it.
        .transition(rune::Transition::none())
        .instant_changes()
        .modal(true, |s: &mut S| s.send_quiet(Event::CloseOverlay))
        .modal_click_outside(true)
        .child(header)
        .child(k.scroll_bar(scroll.transition(rune::Transition::none())));
    let pane = theme::shadow::apply(pane, &[SHADOW]);
    layer.push(col().key("shortcuts-layer").absolute(0.0, 0.0).w_full().h_full().pt(f::safe()[0]).items_end().transition(rune::Transition::none()).child(pane));
}
