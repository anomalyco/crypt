//! Settings › Advanced › OpenCode: the server new mail is read by, in the Accounts pattern (a name,
//! one action), with the one sentence that says what goes to it and, connected, the model new mail
//! is sorted with as one menu. Off until Connect; another server's address and password are typed
//! here when this Mac's OpenCode isn't running.

use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

use super::remote::{field_type, underlined};
use super::settings::{dialog_button, setting};
use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::theme::{self, ty, weight};
use crate::words as w;

/// A dialog's word button (`settings::dialog_button`): `strong` is the primary one.
fn button<S: Host>(k: &Kit, key: &str, label: &str, strong: bool, enabled: bool, event: Event) -> El {
    dialog_button::<S>(k, key, label, strong, enabled, move |s: &mut S, tx: &mut Tx| s.send(event.clone(), tx))
}

/// The model new mail is sorted with, on a menu of the ones the server offers (named, the one in
/// use checked); its name alone where there's no other to choose.
fn models<S: Host>(k: &Kit, status: &inbox_api::OpenCode, model: &str) -> El {
    let i = theme::ink(k.dark);
    if status.models.len() < 2 {
        return text(model.to_owned()).key("opencode-model").font(ty::DIALOG_ROW).color(i.muted).truncate();
    }
    let current = status.model.as_ref().map(|m| (m.provider.clone(), m.id.clone()));
    let items: Vec<(String, String, String, bool)> = status.models.iter().map(|m| (m.provider.clone(), m.id.clone(), m.name.clone(), current.as_ref() == Some(&(m.provider.clone(), m.id.clone())))).collect();
    // Superhuman's select-like field (`.GenericDropdown`): no box, padding 8 / 0 / 7 over a 1 pt
    // rule, its value 12/16, the caret a quiet glyph that steps up under the pointer.
    row()
        .key("opencode-model")
        .role("button")
        .label(w::opencode_sorting(model))
        .w(220.0)
        .pt(8.0)
        .pb(7.0)
        .gap(10.0)
        .center_y()
        .justify_between()
        .border_sides([0.0, 0.0, 1.0, 0.0], i.underline)
        .radius(theme::radius::ROW)
        .focusable(true)
        // Superhuman's keyboard focus on a dropdown: a quiet fill behind it, no ring.
        .focus_fill(i.hover)
        .no_focus_ring()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .group_color(i.glyph_on)
        .cursor(rune::Cursor::Pointer)
        .child(text(model.to_owned()).font(ty::UI).color(i.text).truncate().shrink().min_w(0.0).a11y_hidden())
        .child(rune::icon(&crate::icons::CHEVRON_DOWN, 10.0).color(i.glyph).a11y_hidden())
        .on_press_tx(move |_s: &mut S, tx: &mut Tx| {
            use rune::{PopupItem, PopupMenu};
            let mut menu = PopupMenu::new();
            for (n, (_, _, name, on)) in items.iter().enumerate() {
                menu = menu.item(PopupItem::new(n.to_string(), name.as_str()).checked(*on));
            }
            let items = items.clone();
            tx.popup_menu(menu, "opencode-model", move |s: &mut S, picked, tx| {
                if let Some((provider, id, _, _)) = picked.and_then(|p| p.parse::<usize>().ok()).and_then(|n| items.get(n)) {
                    s.send(Event::OpenCodeModel { provider: provider.clone(), id: id.clone() }, tx);
                }
            });
        })
}

/// One quiet line under the row: what is sent, or how it stands; a problem in the danger red.
fn note(k: &Kit, key: &str, words: String, problem: bool) -> El {
    let i = theme::ink(k.dark);
    let mut line = text(words)
        .font(ty::DIALOG_ROW)
        .color(if problem { i.danger } else { i.muted })
        .wrap()
        .shrink();
    if problem {
        // Read as it appears: what to fix, not a passing status.
        line = line.role("alert");
    }
    row()
        .key(key.to_owned())
        .w_full()
        .px(24.0)
        .pb(8.0)
        .child(line)
}

pub fn section<S: Host>(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let state = mail.opencode();
    let status = state.status.clone().unwrap_or(inbox_api::OpenCode {
        on: false,
        model: None,
        models: Vec::new(),
        address: None,
        absent: false,
        problem: None,
        resumes_at_ms: None,
    });
    let model = status
        .model
        .as_ref()
        .map_or_else(String::new, |m| m.name.clone());
    let action = if status.on {
        Some(button::<S>(
            k,
            "opencode-disconnect",
            "Disconnect",
            false,
            !state.busy,
            Event::OpenCodeDisconnect,
        ).mr(-12.0))
    } else if state.remote {
        // The form below has the only one: Connect, to that server.
        None
    } else {
        Some(button::<S>(
            k,
            "opencode-connect",
            "Connect",
            true,
            !state.busy,
            Event::OpenCodeConnect,
        ).mr(-12.0))
    };
    // The Accounts pattern's first row: its name, and the one action.
    // Its name 12/20 at 600 and how it stands 12/20 a tone back, the action at the row's end.
    let mut c = col().key("opencode-section").w_full().child(
        row()
            .key("opencode-row")
            .w_full()
            .min_h(52.0)
            .px(24.0)
            .py(6.0)
            .gap(16.0)
            .center_y()
            .justify_between()
            .child(col().grow(1.0).min_w(0.0).child(text(w::OPENCODE).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong)).child(text(match (status.on, status.address.as_deref()) {
                (true, Some(a)) => w::fill("Connected to {server}", &[("server", a)]),
                (true, None) => "Connected".to_owned(),
                (false, _) => "Not connected".to_owned(),
            }).key("opencode-state-line").font(ty::DIALOG_ROW).color(i.muted).truncate()))
            .children(action),
    );
    // What leaves this Mac while it's connected, in one sentence, on or off.
    c = c.child(note(k, "opencode-sends", w::OPENCODE_GOES.to_owned(), false));
    if status.on {
        // The free tier's end, while it waits for it.
        let now = mail.clock().now_ms;
        if let Some(until) = status.resumes_at_ms.filter(|t| *t > now) {
            c = c.child(note(k, "opencode-state", w::opencode_limit(&mail.clock().time(until)), false));
        }
        // Its registration or its answers are gone: said while it is on too, since nothing is
        // being sorted then.
        if status.absent {
            c = c.child(note(k, "opencode-absent", w::OPENCODE_NOT_RUNNING.to_owned(), false));
        }
        // The model new mail is sorted with, as one menu of the server's models.
        if !model.is_empty() {
            c = c.child(setting(k, "opencode-model-row", w::OPENCODE_SORTS_WITH, models::<S>(k, &status, &model)));
        }
        return c;
    }
    // Off: why this Mac's own server isn't the way, or what it said when it was asked.
    if status.absent {
        c = c.child(note(
            k,
            "opencode-absent",
            w::OPENCODE_NOT_RUNNING.to_owned(),
            false,
        ));
    }
    if let Some(problem) = status.problem {
        c = c.child(note(
            k,
            "opencode-problem",
            w::opencode_problem(problem).to_owned(),
            true,
        ));
    }
    if !state.remote {
        return c.child(
            row().key("opencode-other").w_full().px(24.0).pt(4.0).pb(8.0).child(
                button::<S>(
                    k,
                    "opencode-other-button",
                    w::OPENCODE_OTHER,
                    false,
                    !state.busy,
                    Event::OpenCodeRemote,
                )
                // Its words line up with the sentence above it, not its button's box.
                .ml(-12.0),
            ),
        );
    }
    // Another server: its address and password, then Connect.
    let address = rune::text_input(&state.address, field_type())
        .key("opencode-address")
        .single_line()
        .w_full()
        .color(i.strong)
        .caret(i.strong, k.selection())
        .label("Address")
        .on_edit(|s: &mut S| &mut s.opencode_edit().address);
    let password = rune::text_input(&state.password, field_type())
        .key("opencode-password")
        .single_line()
        .secure()
        .w_full()
        .color(i.strong)
        .caret(i.strong, k.selection())
        .label("Password")
        .on_edit(|s: &mut S| &mut s.opencode_edit().password);
    c.child(setting(
        k,
        "opencode-address-row",
        "Address",
        field(underlined(k, address, state.address.focused, false)),
    ))
    .child(setting(
        k,
        "opencode-password-row",
        "Password",
        field(underlined(k, password, state.password.focused, false)),
    ))
    .child(setting(
        k,
        "opencode-connect-row",
        "",
        button::<S>(
            k,
            "opencode-connect-to",
            "Connect",
            true,
            !state.busy,
            Event::OpenCodeConnect,
        )
        .mr(-12.0),
    ))
}

/// A field at a setting row's end: as wide as the row leaves it, never under 140.
fn field(f: El) -> El {
    col().grow(1.0).min_w(140.0).child(f)
}
