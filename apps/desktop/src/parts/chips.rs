//! Reply chips under a conversation's reply box (mail/chips.rs): each a quiet button with its
//! key, one press opening the reply with its words. They come after the box, at the page's end,
//! so arriving moves nothing already on screen.

use rune::{El, Tx, row, text};
use rune_kit::Kit;

use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::parts::keycap;
use crate::theme::{self, ty};

/// The keys that pick them, in order.
pub const KEYS: [&str; 3] = ["1", "2", "3"];

/// The line, when the open conversation's newest message has replies offered; None otherwise.
pub fn line<S: Host>(k: &Kit, mail: &Mail) -> Option<El> {
    let replies = mail.chips();
    if replies.is_empty() {
        return None;
    }
    let i = theme::ink(k.dark);
    let mut out = row().key("reply-chips").role("group").label(crate::words::CHIPS).w_full().pt(8.0).gap(8.0).wrap();
    for (n, reply) in replies.iter().enumerate().take(KEYS.len()) {
        let b = row()
            .key(format!("reply-chip-{n}"))
            .role("button")
            .label(crate::words::chip_label(reply))
            .shortcut_hint(KEYS[n])
            .h(32.0)
            .pl(12.0)
            .pr(8.0)
            .gap(10.0)
            .center_y()
            // Option tiles take radius 2 (contract.md, "Radii, corrected").
            .radius(theme::radius::ROW)
            .border(1.0, i.rule)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .max_w(320.0)
            .child(text(reply.clone()).font(ty::UI).color(i.text).truncate().shrink().a11y_hidden())
            .child(keycap::words(k, KEYS[n]))
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::Chip(n), tx));
        out = out.child(k.interactive(b));
    }
    Some(out)
}
