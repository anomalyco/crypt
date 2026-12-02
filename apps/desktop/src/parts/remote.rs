//! Settings › Remote access: the page, in the settings sheet's own style (`crate::remote` makes
//! the calls).

use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::settings::{dialog_button, heading, setting, switch};
use crate::host::Host;
use crate::mail::Mail;
use crate::native::{MacChange, MacState};
use crate::remote::{Act, Copied, Remote, State};
use crate::servers::Servers;
use crate::theme::{self, ty, weight};
use crate::words as w;

/// A QR module's side, in points, and the quiet zone round the code, in modules.
const MODULE: f32 = 4.0;
const QUIET: usize = 4;

/// A dialog's word button (`settings::dialog_button`): `strong` is the primary one, on
/// `primary`. One at a row's right end takes `.mr(-12.0)` so its words end where the text does.
pub(super) fn button<S: Host>(k: &Kit, key: &str, label: &str, strong: bool, act: Act) -> El {
    dialog_button::<S>(k, key, label, strong, true, move |s: &mut S, tx: &mut Tx| s.remote_act(act.clone(), tx))
}

/// An on or off setting's control: Superhuman's switch at the row's right end (`{key}-switch`). It
/// flips on Space or a press only, so no arrow key passing by opens the mail to the internet.
pub(super) fn on_off<S: Host>(k: &Kit, key: &str, label: &str, on: bool, pick: impl Fn(&mut S, bool, &mut Tx) + 'static) -> El {
    switch::<S>(k, &format!("{key}-switch"), label, on, move |s: &mut S, tx: &mut Tx| pick(s, !on, tx))
}

/// A dialog's field (Superhuman's `.Dialog-input`): no box, a 1 pt rule under it in `underline`,
/// `bar` while the keys are in it, `danger` on a problem. Its words are `field_type()`.
pub(super) fn underlined(k: &Kit, input: El, focused: bool, problem: bool) -> El {
    let i = theme::ink(k.dark);
    let rule = if problem {
        i.danger
    } else if focused {
        i.bar
    } else {
        i.underline
    };
    col().w_full().min_w(0.0).pt(6.0).pb(5.0).border_sides([0.0, 0.0, 1.0, 0.0], rule).child(input)
}

/// A dialog field's words: 12/20 at 600.
pub(super) fn field_type() -> rune::TextStyle {
    weight(ty::DIALOG_ROW, 600.0)
}

pub(super) fn line(key: &str) -> El {
    row().key(key.to_owned()).w_full().min_h(32.0).px(24.0).pb(6.0).gap(12.0).center_y()
}

/// The page's name: in a browser it's Remote access alone, the Macs being the Mac's own page's.
pub fn page_name() -> &'static str {
    if cfg!(target_arch = "wasm32") { w::REMOTE_ACCESS } else { w::SERVERS }
}

/// The settings sheet's row that opens the page: on a Mac, "Servers" and what they are, one line
/// (it said only "Servers").
pub fn row_in_settings<S: Host>(k: &Kit, remote: &Remote) -> Option<El> {
    if !remote.available {
        return None;
    }
    let i = theme::ink(k.dark);
    let note = (!cfg!(target_arch = "wasm32")).then_some(w::SERVERS_NOTE);
    // A dialog row (Superhuman's `.Dialog-item`): its name 12/20 at 600, its line 12/20 a tone back,
    // the chevron at the row's end; under the pointer or the keys, the dialog's hover fill.
    let words = col().grow(1.0).min_w(0.0).child(text(page_name()).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).a11y_hidden()).children(note.map(|n| text(n).font(ty::DIALOG_ROW).color(i.muted).truncate().a11y_hidden()));
    let open = row()
        .key("remote-open")
        .role("button")
        .label(page_name())
        .description(note.unwrap_or_default())
        .w_full()
        .min_h(44.0)
        .px(24.0)
        .py(6.0)
        .gap(12.0)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_fill(i.hover)
        .no_focus_ring()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .group_color(i.glyph_on)
        .cursor(rune::Cursor::Pointer)
        .child(words)
        .child(rune::icon(&crate::icons::CHEVRON_RIGHT, 12.0).color(i.glyph).a11y_hidden())
        .on_press_tx(|s: &mut S, tx: &mut Tx| s.remote_act(Act::Open, tx));
    Some(k.interactive(open))
}

/// This browser's session, at the settings' foot.
pub fn sign_out<S: Host>(k: &Kit, remote: &Remote) -> El {
    let problem = remote.problem.as_ref().map(|p| line("sign-out-problem").child(text(p.clone()).font(ty::DIALOG_ROW).color(theme::ink(k.dark).danger).role("alert").wrap().shrink()));
    col().w_full().child(setting(k, "sign-out", w::THIS_BROWSER, button::<S>(k, "sign-out-button", w::SIGN_OUT, true, Act::SignOut).mr(-12.0))).children(problem)
}

/// The page in a browser, with what a device may do: where remote access is, a link for another
/// device, and the devices. The choice, the password and the rest are the Mac's own.
fn device_page<S: Host>(k: &Kit, mail: &Mail, remote: &Remote) -> El {
    let i = theme::ink(k.dark);
    let mut c = col().key("remote-body").w_full().pt(8.0).pb(16.0);
    if let Some(url) = remote.access.as_ref().filter(|a| a.standing() == State::On).and_then(|a| a.url.clone()) {
        let copied = remote.copied == Some(Copied::Address);
        c = c.child(
            line("remote-line")
                .child(text(url).key("remote-address").font(ty::DIALOG_ROW).color(i.muted).truncate().grow(1.0).min_w(0.0).shrink().selectable(true))
                .child(button::<S>(k, "remote-copy", if copied { "Copied" } else { "Copy" }, false, Act::CopyAddress).mr(-12.0)),
        );
    }
    // A page on the Mac itself can't add a device (the service refuses its session): the app's
    // own window does.
    c = c.children(remote.pairs.then(|| pairing::<S>(k, remote))).child(devices::<S>(k, mail, remote, &Servers::default()));
    if let Some(p) = &remote.problem {
        c = c.child(line("remote-problem").pt(8.0).child(text(p.clone()).font(ty::DIALOG_ROW).color(i.danger).role("alert").wrap().shrink()));
    }
    c
}

pub fn page<S: Host>(k: &Kit, mail: &Mail, remote: &Remote, servers: &Servers, mac: &MacState) -> El {
    if cfg!(target_arch = "wasm32") {
        return device_page::<S>(k, mail, remote);
    }
    let i = theme::ink(k.dark);
    let mut c = col().key("remote-body").w_full().pt(8.0).pb(16.0);
    c = c.child(setting(k, "keep-running", w::KEEP_RUNNING, on_off::<S>(k, "keep-running", w::KEEP_RUNNING, mac.prefs.keep_running, |s, on, tx| s.set_mac(MacChange::KeepRunning(on), tx))));

    // No service this run: why, and nothing of it to set.
    if let Some(why) = &remote.failed {
        return c.child(line("remote-no-service").child(text(w::service_failed(why)).font(ty::DIALOG_ROW).color(i.muted).wrap().shrink().role("status")));
    }

    c = c.child(super::servers::macs::<S>(k, mail, servers));

    // Remote access: the choice, the one fact, and how it stands.
    let access = remote.access.as_ref();
    let on = remote.wanted.unwrap_or_else(|| access.is_some_and(|a| a.enabled));
    c = c.child(setting(k, "remote-access", w::REMOTE_ACCESS, on_off::<S>(k, "remote-access", w::REMOTE_ACCESS, on, |s, on, tx| s.remote_act(Act::Access(on), tx))));
    c = c.child(line("remote-fact").child(text(w::REMOTE_FACT).font(ty::DIALOG_ROW).color(i.muted).wrap().shrink()));
    let state = match (remote.wanted, access) {
        (Some(true), _) => State::Connecting,
        (Some(false), _) | (None, None) => State::Off,
        (None, Some(a)) => a.standing(),
    };
    // What it met, while it tries again (not a failure it stopped at, nor one from before the press).
    let trouble = remote.wanted.is_none().then(|| access.and_then(|a| a.reason.clone())).flatten();
    let status = |t: String, color: Color| text(t).key("remote-state").font(ty::DIALOG_ROW).color(color).role("status").wrap().shrink();
    match state {
        State::Off => {}
        State::SettingUp => c = c.child(line("remote-line").child(status(w::setting_up(remote.setting_up.map_or(0, |t| t.elapsed().as_secs()), trouble.as_deref()), i.muted))),
        State::Connecting => c = c.child(line("remote-line").child(status(w::connecting(trouble.as_deref()), i.muted))),
        State::Failed => {
            let why = access.and_then(|a| a.reason.clone()).unwrap_or_default();
            c = c.child(line("remote-line").child(status(w::remote_failed(&why), i.danger).grow(1.0)).child(button::<S>(k, "remote-again", "Try again", true, Act::Access(true)).mr(-12.0)));
        }
        State::On => {
            if let Some(url) = access.and_then(|a| a.url.clone()) {
                let copied = remote.copied == Some(Copied::Address);
                c = c.child(
                    line("remote-line")
                        .child(text(url).key("remote-address").font(ty::DIALOG_ROW).color(i.muted).truncate().grow(1.0).min_w(0.0).shrink().selectable(true))
                        .child(button::<S>(k, "remote-copy", if copied { "Copied" } else { "Copy" }, false, Act::CopyAddress).mr(-12.0)),
                );
            }
        }
    }

    c = c.child(pairing::<S>(k, remote));
    c = c.child(password::<S>(k, remote));
    c = c.child(devices::<S>(k, mail, remote, servers));
    if let Some(p) = &remote.problem {
        c = c.child(line("remote-problem").pt(8.0).child(text(p.clone()).font(ty::DIALOG_ROW).color(i.danger).role("alert").wrap().shrink()));
    }
    c
}

/// "Connect a device": its button, then the link as a code and an address, with the time left.
fn pairing<S: Host>(k: &Kit, remote: &Remote) -> El {
    let i = theme::ink(k.dark);
    let live = remote.pairing.as_ref().filter(|p| p.left() > 0);
    let label = match (&remote.pairing, remote.making) {
        (_, true) => w::MAKING_LINK,
        (None, _) => w::MAKE_LINK,
        _ => w::NEW_LINK,
    };
    let mut c = col().key("remote-pair").w_full().child(setting(k, "remote-connect", w::CONNECT_DEVICE, button::<S>(k, "remote-make", label, true, Act::Pair).mr(-12.0)));
    if remote.pairing.is_some() && live.is_none() {
        return c.child(line("remote-expired").child(text(w::LINK_EXPIRED).font(ty::DIALOG_ROW).color(i.muted).role("status")));
    }
    let Some(p) = live else { return c };
    let copied = remote.copied == Some(Copied::Link);
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .children(p.code.is_none().then(|| text(w::LINK_HERE_ONLY).key("remote-link-here").font(ty::DIALOG_ROW).color(i.muted).wrap().w_full()))
        .child(text(p.url.clone()).key("remote-link").font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).wrap_anywhere().w_full().selectable(true))
        .child(row().gap(12.0).center_y().child(button::<S>(k, "remote-link-copy", if copied { "Copied" } else { "Copy" }, true, Act::CopyLink)).child(text(w::time_left(p.left())).key("remote-left").font(ty::DIALOG_ROW).color(i.muted)));
    c = c.child(row().key("remote-link-row").w_full().px(24.0).pt(4.0).pb(14.0).gap(18.0).items_start().children(p.code.as_ref().map(code)).child(words));
    c
}

/// Flat black on white, whatever the theme: a camera reads it.
fn code(c: &crate::remote::Code) -> El {
    let side = (c.side + 2 * QUIET) as f32 * MODULE;
    let at = |n: usize| (n + QUIET) as f32 * MODULE;
    let mut q = el().key("remote-code").role("img").label(w::CODE_LABEL).w(side).h(side).min_w(side).fill(Color::WHITE);
    for &(x, y, n) in &c.runs {
        q = q.child(el().absolute(at(x), at(y)).w(n as f32 * MODULE).h(MODULE).fill(Color::BLACK));
    }
    q
}

fn password<S: Host>(k: &Kit, remote: &Remote) -> El {
    let i = theme::ink(k.dark);
    let value = |t: &str| text(t.to_owned()).font(ty::DIALOG_ROW).color(i.muted).truncate().shrink().min_w(0.0);
    let mut c = col().key("remote-password").w_full();
    c = c.child(setting(k, "remote-username", "Username", value("inbox").selectable(true)));
    let shown = remote.shown.then_some(remote.password.as_deref()).flatten();
    let copied = remote.copied == Some(Copied::Password);
    let controls = row()
        .gap(8.0)
        .center_y()
        .min_w(0.0)
        .shrink()
        .children(shown.is_none().then(|| value("••••••••••••").key("remote-password-hidden").label("Hidden")))
        .child(button::<S>(k, "remote-show", if remote.shown { "Hide" } else { "Show" }, false, Act::ShowPassword(!remote.shown)))
        .child(button::<S>(k, "remote-password-copy", if copied { "Copied" } else { "Copy" }, false, Act::CopyPassword))
        .child(button::<S>(k, "remote-password-new", w::NEW_PASSWORD, false, Act::NewPassword).mr(-12.0));
    c = c.child(setting(k, "remote-password-row", "Password", controls));
    // Whole, on a line of its own: 32 letters don't fit beside its buttons.
    if let Some(p) = shown {
        c = c.child(line("remote-password-line").child(text(p.to_owned()).key("remote-password-value").font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).wrap_anywhere().shrink().selectable(true)));
    }
    if remote.confirming {
        c = c.child(
            line("remote-confirm")
                .gap(8.0)
                .child(text(w::NEW_PASSWORD_ASK).font(ty::DIALOG_ROW).color(i.strong).role("alert").wrap().grow(1.0).shrink())
                .child(button::<S>(k, "remote-confirm-no", "Cancel", false, Act::CancelPassword))
                .child(button::<S>(k, "remote-confirm-yes", w::NEW_PASSWORD, true, Act::ConfirmPassword).mr(-12.0)),
        );
    }
    c
}

fn devices<S: Host>(k: &Kit, mail: &Mail, remote: &Remote, servers: &Servers) -> El {
    let i = theme::ink(k.dark);
    let c = col().key("remote-devices").w_full();
    let Some(list) = &remote.devices else { return c };
    let also = super::servers::also::<S>(k, servers, list);
    // This app's own way to the other Macs isn't a device to sign out.
    let list: Vec<&crate::remote::Device> = list.iter().filter(|d| servers.device.as_deref() != Some(d.id.as_str())).collect();
    if list.is_empty() && also.is_empty() {
        return c.child(setting(k, "remote-no-devices", "Devices", text("None yet").font(ty::DIALOG_ROW).color(i.muted)));
    }
    let mut out = col().key("remote-device-list").w_full().role("list");
    for d in list {
        let going = remote.removing.contains(&d.id);
        let seen = if d.current { w::THIS_BROWSER.to_owned() } else { d.seen_ms.map(|ms| w::last_seen(ms, mail.clock())).unwrap_or_default() };
        // With other Macs, the Mac that connected it.
        let seen = match servers.connected_by(&d.id) {
            Some(mac) if !d.current => w::connected_by(&mac, &seen),
            _ => seen,
        };
        let mut line = row().key(format!("device-{}", d.id)).role("listitem").label(format!("{}, {seen}", d.name)).w_full().min_h(44.0).px(24.0).py(4.0).gap(12.0).center_y().child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(d.name.clone()).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).truncate().a11y_hidden())
                .child(text(seen).font(ty::DIALOG_ROW).color(i.muted).truncate().a11y_hidden()),
        );
        line = line.child(if d.current {
            button::<S>(k, "device-sign-out", w::SIGN_OUT, false, Act::SignOut).mr(-12.0)
        } else if going {
            text("Signing out").font(ty::DIALOG_ROW).color(i.muted)
        } else if !remote.signs_out {
            // Another device is signed out from the Mac itself.
            el()
        } else {
            button::<S>(k, &format!("device-{}-remove", d.id), w::SIGN_OUT, false, Act::Remove(d.id.clone())).label(format!("Sign out {}", d.name)).mr(-12.0)
        });
        out = out.child(line);
    }
    c.child(heading(k, "remote-devices-heading", "Devices")).child(out.children(also))
}
