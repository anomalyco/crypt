//! Keys shown where the eye already is: a keycap chip, and a hint (a keycap and what it does).
//! Drawn for the eye only; the control they sit on carries the shortcut for screen readers.

use inbox_core::Hotkey;
use rune::{Color, El, row, text};
use rune_kit::Kit;

use crate::keys;
use crate::theme::{self, ty, weight};

/// A keycap chip: "E", "⌘K", "Esc".
pub fn chip(k: &Kit, label: &str) -> El {
    chip_on(k, label, theme::ink(k.dark).chip)
}

/// A keycap on a fill of its own (the command menu's, a step darker than its panel). As
/// Superhuman's keys: radius 3, padding 1 / 5 / 5 round 12/12 at 600 (18 tall), at least 19
/// wide, its letters at 80.
pub fn chip_on(k: &Kit, label: &str, fill: Color) -> El {
    let i = theme::ink(k.dark);
    row()
        .min_w(19.0)
        .h(18.0)
        .pt(1.0)
        .px(5.0)
        .pb(5.0)
        .center()
        .radius(theme::radius::KEY)
        .fill(fill)
        .child(text(label.to_owned()).font(ty::KEY).color(i.name))
        .a11y_hidden()
}

/// Keys as quiet words at a row's end: "E", "⌘K", "G I".
pub fn words(k: &Kit, label: &str) -> El {
    // A phone or a touch screen has no keys to show.
    if theme::frame::touch() {
        return rune::el();
    }
    text(label.to_owned()).font(ty::META).color(theme::ink(k.dark).faint).a11y_hidden()
}

pub fn words_for(k: &Kit, key: &Hotkey) -> El {
    words(k, &keys::keycaps(key).join(if keys::mac() { "" } else { " " }))
}

/// A keycap and a word: "E Archive". Quiet, for the row under the cursor.
pub fn hint(k: &Kit, key: &str, word: &str) -> El {
    let i = theme::ink(k.dark);
    let mut r = row().gap(6.0).center_y().child(chip(k, key));
    if !word.is_empty() {
        r = r.child(text(word.to_owned()).font(weight(ty::META, 450.0)).color(i.faint));
    }
    r.a11y_hidden()
}
