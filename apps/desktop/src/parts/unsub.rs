//! The reader's line for mail a list sent after the person unsubscribed from it: when they left,
//! in the header's quiet type, and Block beside it (mail/quiet.rs; Mark as spam where the account
//! can't block). `!` marks the conversation as spam either way.

use rune::{El, Tx, row, text};
use rune_kit::Kit;

use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::theme::{self, ty};

/// "Still sending after you unsubscribed on Nov 23" and Block (or Mark as spam), for message `id`
/// from `from` (their address): a line of its own under the header's second.
pub fn still_sending<S: Host>(k: &Kit, mail: &Mail, id: &str, from: Option<&str>, done: i64) -> El {
    let i = theme::ink(k.dark);
    let said = format!("Still sending after you unsubscribed on {}", mail.clock().day_month(done));
    // Block names the conversation's first sender: the list, unless someone else began it.
    let target = mail.reader().key.as_ref().filter(|key| mail.can_quiet(&key.account)).and_then(|key| mail.block_target(key));
    let target = target.filter(|(_, address)| from.is_some_and(|f| f.trim().eq_ignore_ascii_case(address.trim())));
    let blocked = target.as_ref().is_some_and(|(_, address)| mail.is_blocked(address));
    let (words, event) = match target {
        Some((name, _)) => (crate::words::block(&name), Event::Block(true)),
        None => (crate::words::SPAM.to_owned(), Event::Spam(true)),
    };
    let line = row()
        .key(format!("unsubscribe-{id}"))
        .gap(6.0)
        .items_center()
        .child(text(said.clone()).font(ty::UI).color(i.faint).role("status").label(said).shrink().truncate());
    // Blocked already: nothing to press. Its words' room is kept, so undoing a block only shows them.
    if blocked {
        return line.child(text(words).font(ty::UI).opacity(0.0).a11y_hidden());
    }
    // Its action as a link, as the reader's lines set theirs (Superhuman's: no box).
    let act = text(words.clone())
        .key(format!("unsub-block-{id}"))
        .font(ty::UI)
        .color(i.link)
        .role("button")
        .label(words)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .cursor(rune::Cursor::Pointer)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(event.clone(), tx));
    line.child(act)
}
