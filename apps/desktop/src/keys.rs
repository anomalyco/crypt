//! Keys between Rune and the core's keymap: a Rune key event as a core [`Hotkey`], and a
//! [`Hotkey`] as the keycaps the platform shows.

use inbox_core::{Hotkey, Key as K};
use rune::{Key, KeyEvent};

/// The key as the core's keymap names it, or None for keys it never binds (Option/Alt chords,
/// function keys, Tab).
pub fn hotkey(ev: &KeyEvent) -> Option<Hotkey> {
    let m = ev.mods;
    if m.alt {
        return None;
    }
    let named = |key| Some(Hotkey { key, shift: m.shift, primary: m.cmd });
    match &ev.key {
        Key::Text(t) => {
            let mut chars = t.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return None };
            // Shift counts only for letters: "#" is Shift-3, and binds as itself.
            let letter = c.is_alphabetic();
            Some(Hotkey { key: K::Char(c.to_lowercase().next().unwrap_or(c)), shift: m.shift && letter, primary: m.cmd })
        }
        Key::Command(c) => Some(Hotkey { key: K::Char(c.to_ascii_lowercase()), shift: m.shift, primary: true }),
        Key::Enter => named(K::Enter),
        Key::Escape => named(K::Escape),
        Key::Up => named(K::Up),
        Key::Down => named(K::Down),
        Key::Left => named(K::Left),
        Key::Right => named(K::Right),
        Key::Delete => named(K::Delete),
        Key::Backspace => named(K::Backspace),
        _ => None,
    }
}

/// Whether keys read as a Mac's: in a browser, as the person's own computer (or phone) has them.
pub fn mac() -> bool {
    rune::KeyPlatform::current() == rune::KeyPlatform::Mac
}

/// The keycaps for a key: "⌘", "K" on macOS; "Ctrl", "K" elsewhere.
pub fn keycaps(h: &Hotkey) -> Vec<String> {
    let mut caps = Vec::new();
    if h.primary {
        caps.push(if mac() { "⌘" } else { "Ctrl" }.to_owned());
    }
    if h.shift {
        caps.push(if mac() { "⇧" } else { "Shift" }.to_owned());
    }
    caps.push(match h.key {
        K::Char(c) => c.to_uppercase().to_string(),
        K::Enter => if mac() { "↩" } else { "Enter" }.to_owned(),
        K::Escape => "Esc".to_owned(),
        K::Up => "↑".to_owned(),
        K::Down => "↓".to_owned(),
        K::Left => "←".to_owned(),
        K::Right => "→".to_owned(),
        K::Delete => if mac() { "⌦" } else { "Del" }.to_owned(),
        K::Backspace => if mac() { "⌫" } else { "Backspace" }.to_owned(),
        K::Tab => if mac() { "⇥" } else { "Tab" }.to_owned(),
    });
    caps
}

/// The keycaps as one string for a tooltip: "⌘K", or "Ctrl+K".
pub fn label(h: &Hotkey) -> String {
    keycaps(h).join(if mac() { "" } else { "+" })
}

/// A key as Rune names it for a menu: "j", "shift+c", "mod+shift+n", "shift+3" for "#".
pub fn shortcut_of(h: Hotkey) -> Option<String> {
    let (key, shifted) = match h.key {
        K::Char(c) => match c {
            '!' => ("1".to_owned(), true),
            '@' => ("2".to_owned(), true),
            '#' => ("3".to_owned(), true),
            '$' => ("4".to_owned(), true),
            '%' => ("5".to_owned(), true),
            '^' => ("6".to_owned(), true),
            '&' => ("7".to_owned(), true),
            '*' => ("8".to_owned(), true),
            '(' => ("9".to_owned(), true),
            ')' => ("0".to_owned(), true),
            '?' => ("slash".to_owned(), true),
            ':' => ("semicolon".to_owned(), true),
            '<' => ("comma".to_owned(), true),
            '>' => ("period".to_owned(), true),
            '_' => ("minus".to_owned(), true),
            '+' => ("plus".to_owned(), false),
            '/' => ("slash".to_owned(), false),
            '\\' => ("backslash".to_owned(), false),
            ',' => ("comma".to_owned(), false),
            '.' => ("period".to_owned(), false),
            '-' => ("minus".to_owned(), false),
            ';' => ("semicolon".to_owned(), false),
            '[' => ("bracketleft".to_owned(), false),
            ']' => ("bracketright".to_owned(), false),
            c if c.is_ascii_alphanumeric() => (c.to_ascii_lowercase().to_string(), false),
            _ => return None,
        },
        K::Enter => ("enter".to_owned(), false),
        K::Escape => ("escape".to_owned(), false),
        K::Up => ("up".to_owned(), false),
        K::Down => ("down".to_owned(), false),
        K::Left => ("left".to_owned(), false),
        K::Right => ("right".to_owned(), false),
        K::Delete => ("delete".to_owned(), false),
        K::Backspace => ("backspace".to_owned(), false),
        K::Tab => ("tab".to_owned(), false),
    };
    let mut out = String::new();
    if h.primary {
        out.push_str("mod+");
    }
    if h.shift || shifted {
        out.push_str("shift+");
    }
    out.push_str(&key);
    Some(out)
}
