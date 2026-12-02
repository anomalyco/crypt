//! "Remind me if no reply": the reader's quiet line under the subject, and the composer's word for
//! one chosen while writing.
use rune::{El, Tx, row, text};
use rune_kit::Kit;

use crate::compose::Composer;
use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::theme::{self, ty};

/// Beside how many messages under the subject: when it comes back, or that no one has replied
/// since the person wrote.
pub fn byline(mail: &Mail, key: &inbox_api::Key) -> Option<String> {
    let f = mail.followup_of(key)?;
    let clock = mail.clock();
    Some(match f.state.as_str() {
        "returned" => crate::words::followup_back(&clock.list_date(f.after_ms)),
        _ => crate::words::followup_waiting(&clock.when(f.until_ms)),
    })
}

/// In the composer's foot, quiet: the reminder chosen for this message. Pressed, it goes.
pub fn compose_word<S: Host>(k: &Kit, mail: &Mail, c: &Composer) -> Option<El> {
    let (id, at) = c.followup.as_ref()?;
    if c.draft.as_ref().is_none_or(|d| d.id != *id) {
        return None;
    }
    let i = theme::ink(k.dark);
    let words = crate::words::followup_waiting(&mail.clock().when(*at));
    let b = row()
        .key("compose-followup")
        .role("button")
        .label(words.clone())
        .help(crate::words::UNFOLLOW)
        .h(34.0)
        .px(10.0)
        .center_y()
        .radius(theme::radius::CARD)
        .shrink()
        .min_w(0.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(text(words).font(ty::UI).color(i.muted).truncate().shrink().min_w(0.0).a11y_hidden())
        .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::Unfollow, tx));
    Some(k.interactive(b))
}
