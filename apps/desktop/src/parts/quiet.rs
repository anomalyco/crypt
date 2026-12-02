//! Mute and block on screen: the reader's word for a muted conversation, and Settings' blocked
//! senders, each with Unblock.
use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::theme::{self, ty, weight};

/// Beside how many messages under the subject: "Muted".
pub fn byline(mail: &Mail, key: &inbox_api::Key) -> Option<String> {
    mail.is_muted(key).then(|| crate::words::MUTED.to_owned())
}

/// Settings › Blocked senders, while anyone is (nothing to manage otherwise): each by name and
/// address (12/20 at 600, Superhuman's block list row), with Unblock as a word button at the row's
/// end.
pub fn blocked<S: Host>(k: &Kit, mail: &Mail) -> Option<El> {
    let list = &mail.quiet().blocked;
    if list.is_empty() {
        return None;
    }
    let i = theme::ink(k.dark);
    let mut out = col().key("blocked-list").w_full().role("list");
    for b in list {
        let shown = if b.name.trim().is_empty() || b.name == b.address { b.address.clone() } else { format!("{} · {}", b.name, b.address) };
        let address = b.address.clone();
        // Its words end where the dialog's do (a last button's optical alignment).
        let unblock = super::settings::dialog_button::<S>(k, &format!("blocked-{}-unblock", b.address), crate::words::UNBLOCK, false, true, move |s: &mut S, tx: &mut Tx| s.send(Event::Unblock(address.clone()), tx))
            .label(crate::words::unblock(if b.name.trim().is_empty() { &b.address } else { &b.name }))
            .no_focus_ring()
            .mr(-12.0);
        out = out.child(row().key(format!("blocked-{}", b.address)).role("listitem").label(shown.clone()).w_full().min_h(36.0).px(24.0).gap(12.0).center_y().justify_between().child(text(shown).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).truncate().shrink().min_w(0.0).a11y_hidden()).child(unblock));
    }
    Some(col().key("blocked").w_full().pb(8.0).child(super::settings::heading(k, "blocked-heading", crate::words::BLOCKED_SENDERS)).child(out))
}
