//! The band's shared controls: a quiet button, Add account while the mail is the demo's, and
//! Restart to update once a new version is ready.

use rune::{El, TextStyle, Tx, el, row, text};
use rune_kit::Kit;

use crate::host::Host;
use crate::mail::{Event, Mail, Overlay};
use crate::theme;

/// A quiet button in a band: hover fill, a soft fill while `on`, a name for screen readers.
pub fn button<S: Host>(k: &Kit, key: &str, label: &str, on: bool, content: El, event: Event) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(32.0)
        .gap(8.0)
        .center_y()
        .radius(theme::radius::CARD)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(content)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(event.clone(), tx));
    let b = k.interactive(b);
    if on { b.fill(i.pressed) } else { b }
}

/// "Add account", in the band while the mail on screen is the demo's: adding one's own is the
/// first thing to do, so it's in sight and one press away. Gone once an account is added.
pub fn add_account<S: Host>(k: &Kit, mail: &Mail, font: TextStyle) -> Option<El> {
    let dir = mail.directory();
    if !dir.ready || !dir.demo() {
        return None;
    }
    let i = theme::ink(k.dark);
    let open = matches!(mail.overlay(), Overlay::AddAccount { .. });
    let content = row().px(10.0).center_y().child(text("Add account").font(font).color(i.text).a11y_hidden());
    Some(button::<S>(k, "band-add-account", "Add account", open, content, Event::AddAccount))
}

/// "Restart to update", where Settings sits (the right column's foot, the drawer's), once a new
/// version is downloaded and checked: one quiet line with an accent dot, the app's one action for
/// it (the app menu has it too; quitting installs it anyway). `lead` is the room before the dot,
/// `gap` between it and the words.
pub fn update_line<S: Host>(k: &Kit, key: &str, lead: f32, gap: f32) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(format!("{} {}", crate::words::UPDATE_READY, crate::words::RESTART_TO_UPDATE))
        .help(crate::words::UPDATE_READY)
        .h(28.0)
        .pl(lead)
        .pr(10.0)
        .gap(gap)
        .center_y()
        .radius(theme::radius::CARD)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover(i.hover)
        .press(i.pressed)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(el().size(6.0, 6.0).radius(3.0).fill(i.accent).a11y_hidden())
        .child(text(crate::words::RESTART_TO_UPDATE).font(theme::ty::UI).color(i.text).a11y_hidden())
        .on_press_tx(|s: &mut S, tx: &mut Tx| s.set_mac(crate::native::MacChange::Update, tx));
    // It comes while the person is doing something else: a fade, not a pop (the reveal's springs).
    k.interactive(b).transition(update_fade())
}

/// How the update line and the dot on Settings come and go.
pub fn update_fade() -> rune::Transition {
    use crate::parts::reveal::{LEAVE, REVEAL};
    rune::Transition::opacity().springs(rune::SpringPair::new(REVEAL, LEAVE))
}
