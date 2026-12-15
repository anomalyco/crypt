//! The menu bar's key equivalents, run through the app's own queue (inbox-mac's keys.rs says
//! why: Rune drops a menu action whose bar changed between the key and its turn). At the key's
//! turn, as Rune orders it: a text field that has the keys gets its own chords back (⌘Z);
//! then the window's key handling (`app::on_key`), as for any key; then the menu item as it is
//! now. An item that is off now, or gone, refuses the key the way the Mac refuses a dimmed
//! item's: the system beep. Each kept key acts once: the menu bar never sees it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use inbox_mac::{Chord, ChordKey};
use rune::{AppHandle, KeyEvent, Tx};

use crate::app::App;

/// The chords the menus own now (every keyed item's, on or off), from the last build.
static OWNED: Mutex<Vec<Chord>> = Mutex::new(Vec::new());
/// A field has the keys (mirrored each poll for the monitor, which runs outside it).
static TYPING: AtomicBool = AtomicBool::new(false);
/// How many times the bar has been given to Rune: a press and its turn on different counts
/// are the moment Rune's path would have dropped it.
pub(super) static BARS: AtomicU64 = AtomicU64::new(0);
/// When the bar was last given to Rune (ms since the epoch).
pub(super) static BAR_AT_MS: AtomicU64 = AtomicU64::new(0);
/// Each kept key's bar count at the press, and how long before it the bar last changed, for
/// the log.
static AT_PRESS: Mutex<Option<HashMap<u64, (u64, u64)>>> = Mutex::new(None);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The bar was given to Rune.
pub(super) fn bar_set() {
    BARS.fetch_add(1, Ordering::Relaxed);
    BAR_AT_MS.store(now_ms(), Ordering::Relaxed);
}

/// A text field's own chords: they go back to it when it has the keys.
fn fields_own(c: &Chord) -> bool {
    c.cmd && !c.ctrl && !c.alt && c.key == ChordKey::Char('z')
}

pub(super) fn install(handle: AppHandle<App>) {
    // A debug build can run without it, to see Rune's own path drop keys (round 12's proof).
    if cfg!(debug_assertions) && std::env::var_os("INBOX_KEYS_RUNE").is_some() {
        return;
    }
    inbox_mac::on_key_equivalent(move |c, seq| {
        let owned = OWNED.lock().is_ok_and(|o| o.iter().any(|k| same(k, &c)));
        if !owned {
            return false;
        }
        if TYPING.load(Ordering::Relaxed) && fields_own(&c) {
            if std::env::var_os("INBOX_METRICS").is_some() {
                eprintln!("inbox: key equivalent {c:?} left to the text field that has the keys");
            }
            return false;
        }
        if let Ok(mut at) = AT_PRESS.lock() {
            at.get_or_insert_with(HashMap::new).insert(seq, (BARS.load(Ordering::Relaxed), now_ms().saturating_sub(BAR_AT_MS.load(Ordering::Relaxed))));
        }
        handle.update(move |s: &mut App, tx: &mut Tx| turn(s, tx, c, seq));
        true
    });
}

/// The menus were built: the chords they own.
pub(super) fn owned(chords: Vec<Chord>) {
    if let Ok(mut o) = OWNED.lock() {
        *o = chords;
    }
}

pub(super) fn tend(s: &App) {
    TYPING.store(s.native.typing, Ordering::Relaxed);
}

/// A menu item's shortcut ("mod+shift+a", "ctrl+mod+f", "mod+comma", "mod+enter") as a chord.
pub(super) fn parse(shortcut: &str) -> Option<Chord> {
    let mut c = Chord { cmd: false, shift: false, alt: false, ctrl: false, key: ChordKey::Enter };
    let mut key = None;
    for part in shortcut.split('+') {
        match part {
            "mod" | "cmd" => c.cmd = true,
            "shift" => c.shift = true,
            "alt" | "option" => c.alt = true,
            "ctrl" => c.ctrl = true,
            "enter" | "return" => key = Some(ChordKey::Enter),
            "comma" => key = Some(ChordKey::Char(',')),
            "plus" => key = Some(ChordKey::Char('+')),
            "minus" => key = Some(ChordKey::Char('-')),
            "period" => key = Some(ChordKey::Char('.')),
            one => key = one.chars().next().filter(|_| one.chars().count() == 1).map(|ch| ChordKey::Char(ch.to_ascii_lowercase())),
        }
    }
    c.key = key?;
    (c.cmd || c.ctrl).then_some(c)
}

/// Whether `pressed` is `item`'s chord. "+" is ⌘= as well as ⇧⌘= (the key it's on), as AppKit
/// matches it.
pub(super) fn same(item: &Chord, pressed: &Chord) -> bool {
    if item.cmd != pressed.cmd || item.ctrl != pressed.ctrl || item.alt != pressed.alt {
        return false;
    }
    match (item.key, pressed.key) {
        (ChordKey::Char('+'), ChordKey::Char('+' | '=')) => true,
        (a, b) => a == b && item.shift == pressed.shift,
    }
}

fn name(c: &Chord) -> String {
    let mut s = String::new();
    if c.ctrl {
        s.push('⌃');
    }
    if c.alt {
        s.push('⌥');
    }
    if c.shift {
        s.push('⇧');
    }
    if c.cmd {
        s.push('⌘');
    }
    match c.key {
        ChordKey::Enter => s.push('↩'),
        ChordKey::Char(ch) => s.push(ch.to_ascii_uppercase()),
    }
    s
}

/// The key's turn.
fn turn(s: &mut App, tx: &mut Tx, c: Chord, seq: u64) {
    let pressed_at = AT_PRESS.lock().ok().and_then(|mut at| at.as_mut().and_then(|m| m.remove(&seq)));
    let moved = pressed_at.is_some_and(|(b, _)| b != BARS.load(Ordering::Relaxed));
    let since = pressed_at.map_or(u64::MAX, |(_, ms)| ms);
    let log = |what: &str| {
        if std::env::var_os("INBOX_METRICS").is_some() {
            let when = if since < 1000 { format!(" (pressed {since} ms after the bar changed)") } else { String::new() };
            eprintln!("inbox: key {} #{seq}: {what}{when}{}", name(&c), if moved { " (and again before its turn)" } else { "" });
        }
    };
    // A field that has the keys now takes its own chords, as it would have.
    if fields_own(&c) && crate::app::typing(tx) {
        let back = inbox_mac::repost_key(seq);
        log(if back { "back to the field" } else { "for the field, but no longer held" });
        return;
    }
    let ev = KeyEvent {
        key: match c.key {
            ChordKey::Enter => rune::Key::Enter,
            ChordKey::Char(ch) if c.cmd => rune::Key::Command(ch),
            ChordKey::Char(ch) => rune::Key::Text(ch.to_string()),
        },
        mods: rune::Mods { shift: c.shift, cmd: c.cmd, alt: c.alt, ctrl: c.ctrl, logo: c.cmd },
    };
    if crate::app::on_key(s, &ev, tx) {
        log("taken by the window's keys");
        return;
    }
    match super::menu::run_chord(s, tx, &c) {
        super::menu::Ran::Done(id) => log(&format!("ran {id}")),
        super::menu::Ran::Off(title) => {
            inbox_mac::beep();
            log(&format!("refused: {title} is off now"));
        }
        super::menu::Ran::Gone => {
            inbox_mac::beep();
            log("refused: no item has it now");
        }
    }
}
