//! The person's own splits in the frame (mail/splits.rs): the one quiet line of a split with
//! nothing in it, and Tab from a split's rows on to the next tab, as from the list.

use rune::{El, KeyEvent, Tx, col, text};
use rune_kit::Kit;

use super::places::RESULTS_KEY;
use crate::app::App;
use crate::host::Host;
use crate::mail::Event;
use crate::theme::{self, ty};

/// A split with nothing in it: one quiet line on the pane's optical centre, in the results' place
/// so the keys it had stay with it (Tab to the next tab).
pub fn nothing_here(k: &Kit, name: &str) -> El {
    let i = theme::ink(k.dark);
    let words = "Nothing here";
    col()
        .key(RESULTS_KEY)
        .role("listbox")
        .label(name.to_owned())
        .focusable(true)
        .no_focus_ring()
        .w_full()
        .h_full()
        .center()
        .pb(80.0)
        .transition(rune::Transition::none())
        .child(text(words).font(ty::UI).color(i.faint).wrap().role("status").label(words).transition(rune::Transition::none()))
        .on_key(tab_keys)
}

/// Tab and Shift-Tab on a split's rows: the next or previous tab.
pub fn tab_keys(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let m = ev.mods;
    if ev.key != rune::Key::Tab || m.cmd || m.alt || m.ctrl || s.mail.split_shown().is_none() || !s.mail.has_tabs() || !s.mail.list_shown() {
        return false;
    }
    if super::turn::stepping(tx) {
        s.send(Event::HoldTabs, tx);
    }
    s.send(Event::StepTab(if m.shift { -1 } else { 1 }), tx);
    true
}
