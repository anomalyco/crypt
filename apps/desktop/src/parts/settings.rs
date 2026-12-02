//! Settings, with live effect: a list in the side pane (`list`; a pane of its own over the
//! window's right side where there is no side pane), one row a setting, a switch at the end of
//! every on/off row; a row that needs more opens its section as a dialog (`dialog`: 550 wide on a
//! scrim, in the look's own mode). Sections: Accounts (each account opening its own page: its
//! folders, the addresses it sends from and their signatures) and adding one, Saved replies,
//! General (this Mac's notifications, badge, login and email links), Appearance (a small preview,
//! then mode, theme, accent, density, text size, conversations and the side pane), Inbox, Rules,
//! the senders whose images always show, Agents, and Advanced (OpenCode, servers, Google clients
//! in use). The add account form and the rule sheet open in the same dialog.
//!
//! Keys: the list takes J / K and the arrows, Return opens or flips a row, Escape closes it; in a
//! dialog Tab walks the controls in order, each with its ring; every choice is one Tab stop, the
//! swatches included, moved through with the arrow keys, which pick as they go; Escape goes back
//! to the list (or to the mail when the dialog was opened directly).

use inbox_core::{Accent, Appearance, Density, PresetId, TextSize, Theme, ThemeId};
use rune::{El, Span, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::accounts::Accounts;
use crate::host::Host;
use crate::mail::{Event, Mail, Overlay};
use crate::native::{MacChange, MacState, Notify};
use crate::parts::accounts;
use crate::theme::{self, ty, weight};

/// A dialog's width (Superhuman's settings dialogs), or the window's less its margins.
pub const DIALOG_W: f32 = 550.0;
/// A dialog's padding: 20 above and below, 32 at the sides. The sections' rows keep their own 24
/// at the sides, so the body adds the rest.
const DIALOG_PAD_Y: f32 = 20.0;
const DIALOG_PAD_X: f32 = 32.0;
const ROW_PAD: f32 = 24.0;
/// A setting's row in a dialog (Superhuman's 44 pt setting row).
const ROW_H: f32 = 44.0;
/// A swatch's press target.
const TARGET: f32 = 26.0;
/// The list's rows: 12/16 on a 24 pt pitch.
const LIST_ROW: f32 = 24.0;

/// A setting's row in a dialog: its name (12/20 at 600) for the eye, and the control at the
/// row's right end, which carries the same name for a screen reader (said once, not twice).
pub(super) fn setting(k: &Kit, key: &str, label: &str, control: El) -> El {
    let i = theme::ink(k.dark);
    // A phone's dialog hasn't the width for a name and wide choices side by side.
    if theme::frame::phone() && matches!(key, "mode" | "theme" | "accent" | "density" | "text-size" | "conversations" | "bundles" | "notify" | "badge") {
        return col()
            .key(key.to_owned())
            .role("presentation")
            .w_full()
            .px(ROW_PAD)
            .py(8.0)
            .gap(8.0)
            .child(text(label.to_owned()).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).a11y_hidden())
            .child(control);
    }
    row()
        .key(key.to_owned())
        .role("presentation")
        .w_full()
        .min_h(ROW_H)
        .px(ROW_PAD)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(text(label.to_owned()).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).shrink().min_w(0.0).a11y_hidden())
        .child(control)
}

/// A section header inside a dialog: 12/16 at 600 in the quiet tone, 8 under it.
pub(super) fn heading(k: &Kit, key: &str, label: &str) -> El {
    let i = theme::ink(k.dark);
    // The section ⌘K's "Settings: …" opened Settings at: its heading in the accent, so it's found
    // wherever the scroll could bring it.
    let marked = MARKED.with(|m| m.borrow().as_deref() == Some(key));
    row().key(key.to_owned()).w_full().px(ROW_PAD).pt(20.0).pb(8.0).child(text(label.to_owned()).font(ty::HEADING).color(if marked { i.link } else { i.faint }).role("heading"))
}

thread_local! {
    /// The section Settings was opened at (`mark_section`), while it stays open.
    static MARKED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Settings opened at a section (⌘K's "Settings: Inbox"): its heading is marked until it closes.
pub fn mark_section(key: Option<String>) {
    MARKED.with(|m| *m.borrow_mut() = key);
}

/// Choices as option tiles: each its words with padding 7 / 12, a 1 pt edge and radius 2; the
/// chosen one edged in `button` (`primary`) on the chosen fill, its words at 600.
/// One Tab stop (a radio group); the arrows move and pick.
pub(super) fn tiles<S: Host>(k: &Kit, label: &str, words: &[&str], selected: Option<usize>, pick: impl Fn(&mut S, usize, &mut Tx) + Clone + 'static) -> El {
    let i = theme::ink(k.dark);
    let n = words.len();
    let mut group = row().role("radiogroup").label(label.to_owned()).focus_group().gap(8.0).center_y().flex_wrap().justify_end();
    for (at, w) in words.iter().enumerate() {
        let on = selected == Some(at);
        let p = pick.clone();
        let tile = row()
            .key(format!("segment{at}"))
            .role("radio")
            .label((*w).to_owned())
            .checked(on)
            .position_in_set(at + 1, n)
            .focusable(true)
            .focus_selected(on)
            .focus_ring(2.0, 1.0, i.bar)
            .px(12.0)
            .py(7.0)
            .center()
            .radius(theme::radius::ROW)
            // The chosen tile's edge is the glyph tone under the pointer (3:1 on the dialog), so the
            // choice shows without relying on its fill, which sits close to the dialog's.
            .border(1.0, if on { i.glyph_on } else { i.rule })
            .fill(if on { i.chosen } else { rune::Color::TRANSPARENT })
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .child(text((*w).to_owned()).key("label").font(if on { ty::UI_MEDIUM } else { ty::UI }).color(if on { i.strong } else { i.muted }).a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| p(s, at, tx));
        let tile = if on { tile } else { tile.hover(i.hover) };
        group = group.child(tile);
    }
    group
}

/// A switch: a 30 x 16 fully round track (`switch_on`, the accent, / `switch_off`) with a 12 pt
/// thumb in the page's colour (`thumb`) that moves 14 in 100 ms. A switch for a screen reader (its name, on or off); Space
/// or Return flips it, as a press does.
pub fn switch<S: Host>(k: &Kit, key: &str, label: &str, on: bool, flip: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let thumb = el().key("thumb").size(12.0, 12.0).radius(6.0).fill(i.thumb).absolute(2.0, 2.0).offset(if on { 14.0 } else { 0.0 }, 0.0).offset_motion(theme::motion::SWITCH).a11y_hidden();
    let track = el().key("track").size(30.0, 16.0).radius(8.0).fill(if on { i.switch_on } else { i.switch_off }).a11y_hidden().child(thumb);
    let b = row()
        .key(key.to_owned())
        .role("switch")
        .label(label.to_owned())
        .checked(on)
        .focusable(true)
        .focus_ring(3.0, 1.0, i.bar)
        .radius(8.0)
        .cursor(rune::Cursor::Pointer)
        .child(track)
        .on_press_tx(flip);
    k.interactive(b)
}

/// A checkbox in a settings row (Superhuman's `.SolidCheckbox`): a 15 pt square at radius 2,
/// its 1 pt frame in `check_frame`; on, filled with `button` (`primary`) and a check in
/// `on_button`. Its words after it; a checkbox for a screen reader, Space flips it. `fixed`: on and
/// not to be changed (shown at the quiet tone).
pub fn checkbox<S: Host>(k: &Kit, key: &str, label: &str, on: bool, fixed: bool, flip: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let mut square = row().key("box").size(15.0, 15.0).center().radius(theme::radius::ROW).a11y_hidden();
    square = if on { square.fill(if fixed { i.check_frame } else { i.button }).child(icon(&rune_kit::glyphs::CHECK_SMALL, 11.0).color(i.on_button)) } else { square.border(1.0, i.check_frame) };
    let mut b = row()
        .key(key.to_owned())
        .role("checkbox")
        .label(label.to_owned())
        .checked(on)
        .h(24.0)
        .gap(8.0)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(!fixed)
        .focus_ring(2.0, 2.0, i.bar)
        .child(square)
        .child(text(label.to_owned()).font(ty::DIALOG_ROW).color(if fixed { i.faint } else { i.strong }).a11y_hidden());
    if fixed {
        b = b.disabled(true);
    } else {
        b = b.cursor(rune::Cursor::Pointer).on_press_tx(flip);
    }
    k.interactive(b)
}

/// A dialog's word button: 28 tall, padding 6 / 12, radius 4, its words 12/16 at 600 as written.
/// At rest no fill and its words in the text's tone; the primary one is the surface's one solid
/// action (`primary`, its words `on_primary`, edged with `primary_edge` in dark). Under the
/// pointer the kit's hover; under the keys the accent's ring and, in dark, the `primary` fill
/// (Rune can't recolour words on keyboard focus, and light's `primary` is the ink itself). Add
/// account, the rule sheet and "Delete label?" use it too.
pub fn dialog_button<S: 'static>(k: &Kit, key: &str, label: &str, primary: bool, enabled: bool, press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let words = text(label.to_owned()).key("label").font(ty::BUTTON).color(if !enabled { i.faint } else if primary { i.on_button } else { i.text }).a11y_hidden();
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(28.0)
        .py(6.0)
        .px(12.0)
        .center()
        .radius(theme::radius::CARD)
        .focusable(enabled)
        .focus_ring(2.0, 1.0, i.bar)
        .disabled(!enabled)
        .child(words);
    if primary && enabled {
        b = b.fill(i.button).border(1.0, i.primary_edge);
    } else if k.dark {
        b = b.focus_fill(i.button);
    }
    if enabled {
        b = b.hover_motion(theme::motion::FADE, theme::motion::FADE).cursor(rune::Cursor::Pointer).on_press_tx(press);
    }
    k.interactive(b)
}

fn segments<S: Host, T: Copy + PartialEq + 'static>(k: &Kit, label: &str, options: &[T], current: T, name: fn(T) -> &'static str, event: fn(T) -> Event) -> El {
    let words: Vec<&str> = options.iter().map(|o| name(*o)).collect();
    let selected = options.iter().position(|o| *o == current);
    let options = options.to_vec();
    tiles::<S>(k, label, &words, selected, move |s: &mut S, at: usize, tx: &mut Tx| {
        if let Some(o) = options.get(at) {
            s.send(event(*o), tx);
        }
    })
}

/// Text size's choices. Picking one scales the whole window, dialog included: the row is brought
/// into view in the new size, so the control just used is still there to use again.
fn text_sizes<S: Host>(k: &Kit, current: TextSize) -> El {
    let words: Vec<&str> = TextSize::ALL.iter().map(|o| o.name()).collect();
    let selected = TextSize::ALL.iter().position(|o| *o == current);
    tiles::<S>(k, "Text size", &words, selected, move |s: &mut S, at: usize, tx: &mut Tx| {
        if let Some(o) = TextSize::ALL.get(at) {
            s.send(Event::SetTextSize(*o), tx);
            tx.scroll_into_view("text-size");
        }
    })
}

fn mac_segments<S: Host, T: Copy + PartialEq + 'static>(k: &Kit, label: &str, options: &[T], current: T, name: fn(T) -> &'static str, change: fn(T) -> MacChange) -> El {
    let words: Vec<&str> = options.iter().map(|o| name(*o)).collect();
    let selected = options.iter().position(|o| *o == current);
    let options = options.to_vec();
    tiles::<S>(k, label, &words, selected, move |s: &mut S, at: usize, tx: &mut Tx| {
        if let Some(o) = options.get(at) {
            s.set_mac(change(*o), tx);
        }
    })
}

/// An on/off setting in a dialog: its name, and a switch at the row's right end.
fn toggle<S: Host>(k: &Kit, key: &str, label: &str, on: bool, event: fn(bool) -> Event) -> El {
    setting(k, key, label, switch::<S>(k, &format!("{key}-switch"), label, on, move |s: &mut S, tx: &mut Tx| s.send(event(!on), tx)))
}

/// One quiet line under a Mac setting (why it isn't on yet), with the way to fix it: the words
/// start where the settings' names do, the action ends where their controls do (as Email links'
/// buttons), never straight after the words.
fn mac_note<S: Host>(k: &Kit, key: &str, line: &str, action: Option<(&str, MacChange)>) -> El {
    let i = theme::ink(k.dark);
    let mut r = row().key(key.to_owned()).w_full().px(ROW_PAD).pb(8.0).gap(16.0).center_y().justify_between().child(text(line.to_owned()).font(ty::DIALOG_ROW).color(i.muted).wrap().grow(1.0).shrink().min_w(0.0));
    if let Some((label, change)) = action {
        // Its words end where the controls do (a word button's optical alignment).
        r = r.child(dialog_button::<S>(k, &format!("{key}-open"), label, false, true, move |s: &mut S, tx: &mut Tx| s.set_mac(change.clone(), tx)).mr(-12.0));
    }
    r
}

/// General: which new mail notifies, the Dock badge, opening at login, which app opens email links
/// (this Mac's own). Each says plainly when the system is what keeps it off.
fn this_mac<S: Host>(k: &Kit, mac: &MacState) -> El {
    use inbox_mac::{LoginItem, Permission};
    let mut c = col().key("mac-settings").w_full().child(el().key("mac-heading").a11y_hidden());
    c = c.child(setting(k, "notify", "New mail", mac_segments::<S, Notify>(k, "New mail", &Notify::ALL, mac.prefs.notify, Notify::name, MacChange::Notify)));
    // Notifications refused: one line for them, and for the Dock badge when it's on too (macOS
    // shows an app's badge only with its notifications allowed).
    #[cfg(target_os = "macos")]
    let notify_off = mac.permission == Permission::Refused && mac.prefs.notify != Notify::Off;
    #[cfg(target_os = "macos")]
    if notify_off {
        let words = if mac.badge_hidden() { "Notifications and the Dock badge for Crypt are off in System Settings." } else { "Notifications for Crypt are off in System Settings." };
        c = c.child(mac_note::<S>(k, "notify-off", words, Some(("Open System Settings", MacChange::OpenNotificationSettings))));
    }
    #[cfg(target_os = "windows")]
    if mac.permission == Permission::Refused && mac.prefs.notify != Notify::Off {
        c = c.child(mac_note::<S>(k, "notify-off", "Notifications for Crypt are off in Windows Settings.", Some(("Open Settings", MacChange::OpenNotificationSettings))));
    }
    #[cfg(target_os = "linux")]
    if matches!(mac.permission, Permission::Refused | Permission::Unavailable) && mac.prefs.notify != Notify::Off {
        c = c.child(mac_note::<S>(k, "notify-off", "No desktop notification service is running.", None));
    }
    #[cfg(not(target_os = "linux"))]
    {
        c = c.child(setting(k, "badge", crate::words::BADGE_LABEL, mac_segments::<S, crate::native::Badge>(k, crate::words::BADGE_LABEL, &crate::native::Badge::ALL, mac.prefs.badge_choice(), crate::native::Badge::name, MacChange::Badge)));
    }
    // The badge chosen but the system won't show it, and the line above hasn't said so: why,
    // and the way to turn it on (it read as a setting that does nothing).
    #[cfg(target_os = "macos")]
    if mac.badge_hidden() && !notify_off {
        let words = if mac.permission == Permission::Refused { "Notifications for Crypt are off in System Settings, so the Dock badge can't show." } else { "The Dock badge for Crypt is off in System Settings (Badge application icon)." };
        c = c.child(mac_note::<S>(k, "badge-off", words, Some(("Open System Settings", MacChange::OpenNotificationSettings))));
    }
    if mac.login != LoginItem::Unavailable {
        let on = matches!(mac.login, LoginItem::On | LoginItem::NeedsApproval);
        c = c.child(setting(k, "login", "Open at login", switch::<S>(k, "login-switch", "Open at login", on, move |s: &mut S, tx: &mut Tx| s.set_mac(MacChange::Login(!on), tx))));
        #[cfg(target_os = "macos")]
        if mac.login == LoginItem::NeedsApproval {
            c = c.child(mac_note::<S>(k, "login-approve", "To open at login, allow Crypt in System Settings › Login Items.", Some(("Open Login Items", MacChange::OpenLoginItems))));
        } else if mac.login_error.is_some() {
            // The system's own reason (logged by native/) reads as code; what to do is the same.
            c = c.child(mac_note::<S>(k, "login-error", "Crypt couldn't be set to open at login. Allow it in System Settings › Login Items.", Some(("Open Login Items", MacChange::OpenLoginItems))));
        }
        #[cfg(target_os = "windows")]
        if mac.login_error.is_some() {
            c = c.child(mac_note::<S>(k, "login-error", "Crypt couldn't be set to open at login.", Some(("Open Startup Apps", MacChange::OpenLoginItems))));
        }
        #[cfg(target_os = "linux")]
        if mac.login_error.is_some() {
            c = c.child(mac_note::<S>(k, "login-error", "Crypt couldn't update its autostart entry.", None));
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(control) = mail_links::<S>(k, &mac.mail_links) {
        c = c.child(setting(k, "mail-links", "Email links", control));
    }
    c
}

/// A setting's explanation: one quiet line under it, starting where the settings' names do.
pub(super) fn note(k: &Kit, key: &str, words: &str) -> El {
    let i = theme::ink(k.dark);
    row().key(key.to_owned()).w_full().px(ROW_PAD).pb(10.0).child(text(words.to_owned()).font(ty::DIALOG_ROW).color(i.muted).wrap().w_full())
}

/// A word button that puts a part of the settings back.
fn reset<S: Host>(k: &Kit, key: &str, label: String, event: Event) -> El {
    row().w_full().px(ROW_PAD).pt(4.0).child(quiet::<S>(k, key, label, event))
}

/// A word button at the start of a row (Reset appearance, Open themes folder): its words start
/// where the names do (a tertiary dialog button's optical alignment).
fn quiet<S: Host>(k: &Kit, key: &str, label: String, event: Event) -> El {
    dialog_button::<S>(k, key, &label, false, true, move |s: &mut S, tx: &mut Tx| s.send(event.clone(), tx)).ml(-12.0)
}

/// A group of choices that is one Tab stop: the arrow keys move through it and pick as they go
/// (radios), Home and End reach its ends, and the chosen one is the stop Tab lands on. Settings
/// // OpenCode's models are one too.
pub(super) fn choices(key: &str, label: &str, items: impl Iterator<Item = El>) -> El {
    row().key(key.to_owned()).gap(0.0).center_y().role("radiogroup").label(label.to_owned()).focus_group().children(items)
}

/// One choice in a group: a radio with a full target, pressed or reached by the arrows.
pub(super) fn choice<S: Host>(k: &Kit, key: String, label: String, on: bool, at: (usize, usize), event: Event) -> El {
    let i = theme::ink(k.dark);
    row()
        .key(key)
        .role("radio")
        .label(label)
        .checked(on)
        .position_in_set(at.0 + 1, at.1)
        .h(TARGET)
        .center()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_selected(on)
        .focus_ring(2.0, 0.0, i.bar)
        .hover_motion(theme::motion::FADE, theme::motion::FADE).cursor(rune::Cursor::Pointer)
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(event.clone(), tx))
}

/// The accents: nine colours as Superhuman's account colour swatches (14 pt squares, radius 2, 12
/// apart, each in a press target), the current one ringed; its name after them. The colour is the
/// window's look's (`look`), not the dialog's.
fn accents<S: Host>(k: &Kit, look_dark: bool, current: Accent) -> El {
    let i = theme::ink(k.dark);
    let n = Accent::ALL.len();
    let items = Accent::ALL.iter().enumerate().map(|(at, &a)| {
        let on = current == a;
        let mut dot = el().size(14.0, 14.0).radius(theme::radius::ROW).fill(theme::accent(a, look_dark)).a11y_hidden();
        if on {
            dot = dot.outline(1.5, 2.0, i.strong);
        }
        choice::<S>(k, format!("accent-{}", a.name().to_lowercase()), a.name().to_owned(), on, (at, n), Event::SetAccent(a)).w(TARGET).help(a.name().to_owned()).child(dot)
    });
    row().gap(12.0).center_y().child(choices("accent-choices", "Accent", items)).children((!theme::frame::phone()).then(|| text(current.name().to_owned()).font(ty::UI).color(i.muted).w(64.0).a11y_hidden()))
}

/// The themes: the built-ins, then the person's theme files, three to a line, each with a swatch of
/// its page and accent in light (left) and dark (right); the current one raised like a segmented
/// control's chosen segment, its name at 600. One Tab stop; the arrows move and pick.
fn themes<S: Host>(k: &Kit, current: &ThemeId) -> El {
    let i = theme::ink(k.dark);
    let loaded = crate::themes::loaded();
    let mut all: Vec<(ThemeId, String, theme::ThemeRef, Accent)> = Theme::ALL.iter().map(|&t| (ThemeId::of(t), t.name().to_owned(), theme::ThemeRef::built_in(t), t.accent())).collect();
    for (at, t) in loaded.themes.iter().enumerate() {
        all.push((ThemeId(t.id.clone()), t.name.clone(), theme::ThemeRef { base: t.extends, user: Some((at as u32, loaded.generation)) }, t.accent));
    }
    let n = all.len();
    let gap = 16.0;
    let half = |r: theme::ThemeRef, accent: Accent, dark: bool, corners: [f32; 4]| {
        let ti = theme::palette(theme::Look { theme: r, accent, dark, ..theme::look() });
        row().w(11.0).h_full().center().corners(corners).fill(ti.page).child(el().size(5.0, 5.0).radius(2.5).fill(ti.accent))
    };
    let chips: Vec<El> = all
        .into_iter()
        .enumerate()
        .map(|(at, (id, name, r, accent))| {
            let on = *current == id;
            let swatch = row().size(22.0, 16.0).radius(theme::radius::ROW).border(1.0, i.rule).a11y_hidden().child(half(r, accent, false, [theme::radius::ROW - 1.0, 0.0, 0.0, theme::radius::ROW - 1.0])).child(half(r, accent, true, [0.0, theme::radius::ROW - 1.0, theme::radius::ROW - 1.0, 0.0]));
            // The theme picker's option: padding 7 / 12, a 1 pt edge, radius 2; the chosen one
            // edged in `button` (`primary`) on the chosen fill, its words at 600.
            choice::<S>(k, format!("theme-{}", id.as_str()), name.clone(), on, (at, n), Event::SetTheme(id))
                .h(30.0)
                .px(12.0)
                .gap(8.0)
                .justify_start()
                .help(name.clone())
                .border(1.0, if on { i.button } else { i.rule })
                .fill(if on { i.chosen } else { rune::Color::TRANSPARENT })
                .child(swatch)
                .child(text(name).font(if on { ty::UI_MEDIUM } else { ty::UI }).color(if on { i.strong } else { i.muted }).truncate().shrink().min_w(0.0).a11y_hidden())
        })
        .collect();
    row().key("theme-choices").gap(gap).flex_wrap().justify_end().role("radiogroup").label("Theme").focus_group().children(chips)
}

/// Under the themes: a line for each theme file left out (which, and why) and each that loaded
/// with colours under WCAG AA (which pairs), then the folder and a new theme to start from.
fn theme_notes<S: Host>(k: &Kit) -> El {
    let i = theme::ink(k.dark);
    let loaded = crate::themes::loaded();
    let line = |key: String, file: &str, words: String| {
        row()
            .key(key)
            .w_full()
            .px(ROW_PAD)
            .pt(2.0)
            .pb(4.0)
            .role("status")
            .child(text(format!("{file} {words}")).font(ty::DIALOG_ROW).color(i.muted).wrap().grow(1.0).shrink().min_w(0.0))
    };
    let mut out = col().key("theme-notes").w_full();
    for (file, why) in &loaded.problems {
        out = out.child(line(format!("theme-problem-{file}"), file, format!("isn't loaded: {why}")));
    }
    for t in &loaded.themes {
        if let Some(w) = &t.warning {
            out = out.child(line(format!("theme-warning-{}", t.id), &t.file, format!("loaded, but {w}.")));
        }
    }
    let folder = loaded.folder.is_some();
    out.children(folder.then(|| {
        row()
            .key("theme-actions")
            .w_full()
            .px(ROW_PAD)
            .pt(2.0)
            .gap(20.0)
            .child(quiet::<S>(k, "themes-folder", crate::words::THEMES_FOLDER.to_owned(), Event::ThemesFolder))
            .child(quiet::<S>(k, "new-theme", crate::words::NEW_THEME.to_owned(), Event::NewTheme))
    }))
}

/// The theme's row: as [`setting`]'s, as tall as its lines of choices, the name beside the first.
fn theme_setting(k: &Kit, control: El) -> El {
    if theme::frame::phone() {
        return setting(k, "theme", "Theme", control);
    }
    let i = theme::ink(k.dark);
    row()
        .key("theme")
        .role("presentation")
        .w_full()
        .min_h(ROW_H)
        .px(ROW_PAD)
        .py(7.0)
        .gap(16.0)
        .items_start()
        .justify_between()
        .child(row().h(30.0).center_y().child(text("Theme").font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).a11y_hidden()))
        .child(control.shrink().min_w(0.0))
}

/// The look in miniature: an unread row under the cursor, a read row, a focused button and a
/// word of selected text, on the page tone.
fn preview(k: &Kit) -> El {
    let i = theme::ink(k.dark);
    let line = |dot: bool, who: &str, w: f32, subject: &str, snippet: &str, fill: Option<rune::Color>| {
        let mut r = row()
            .w_full()
            .h(34.0)
            .px(10.0)
            .gap(10.0)
            .center_y()
            .radius(theme::radius::ROW)
            .child(row().w(6.0).h(16.0).center().children(dot.then(|| el().size(6.0, 6.0).radius(3.0).fill(i.accent))))
            .child(text(who.to_owned()).font(weight(ty::UI, w)).color(i.text).w(96.0).truncate())
            .child(text(subject.to_owned()).font(ty::UI).color(i.text))
            .child(text(snippet.to_owned()).font(ty::UI).color(i.muted).truncate_fade().grow(1.0).shrink());
        if let Some(f) = fill {
            r = r.fill(f);
        }
        r
    };
    let words = "Can we move it to Friday?";
    let picked = text(words.to_owned()).font(ty::UI).color(i.text).spans(vec![Span::new(15, 24).bg(k.selection(), 1.0)]);
    let button = row()
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(theme::radius::CARD)
        .fill(i.chip)
        .outline(2.0, 2.0, i.accent)
        .child(text("Reply").font(weight(ty::UI, 520.0)).color(i.text));
    col()
        .key("preview")
        .w_full()
        .padding(8.0)
        .gap(2.0)
        .radius(theme::radius::CARD)
        .fill(i.page)
        .border(1.0, i.edge)
        .a11y_hidden()
        .child(line(true, "Sasha Ellis", 600.0, "Sunday afternoon", "Mum says she can take Pip", Some(i.cursor)))
        .child(line(false, "Marcus Bell", 460.0, "Lunch?", "Thai place or the ramen counter", None))
        .child(row().w_full().h(40.0).px(10.0).gap(14.0).center_y().child(el().w(6.0)).child(button).child(picked))
}

/// Mounts Settings in `layer` while it's open: its list in a pane of the right pane's width
/// (`side`, or the width the right pane would have where there's none) over the window's right side, and
/// a section's dialog over it (or alone, opened straight away); the add account form and the rule
/// sheet in the same dialog. `width` and `height` are the window's.
#[allow(clippy::too_many_arguments)]
pub fn settings_dialog<S: Host>(k: &Kit, mail: &Mail, accounts: &Accounts, mac: &MacState, composer: &crate::compose::Composer, remote: &crate::remote::Remote, servers: &crate::servers::Servers, width: f32, height: f32, side: f32, layer: &mut Vec<El>, agents: &crate::agents::Agents) {
    // A section's mark lasts while Settings stays open.
    if *mail.overlay() != Overlay::Settings {
        mark_section(None);
    }
    let dk = theme::dialog_kit();
    let dialog_w = (width - 32.0).min(DIALOG_W);
    match mail.overlay() {
        Overlay::Settings => {
            // The section on screen: the one asked for, else a page a scene or a press opened.
            let at = mail.settings_at().or_else(|| remote.page.then_some("advanced")).or_else(|| accounts.detail.is_some().then_some("accounts"));
            // The right pane hosts the list (shell/aside.rs, body); a window without one has it
            // laid over its right side.
            if side == 0.0 && !(mail.settings_direct() && at.is_some()) {
                let pane = list::<S>(k, mail, accounts, mac, remote, agents, false);
                list_pane::<S>(k, pane, width, at.is_none(), layer);
            }
            let Some(at) = at else { return };
            let (title, body, back) = if remote.page && let Some(j) = &servers.joining {
                (crate::parts::servers::joining_title(j), crate::parts::servers::joining::<S>(&dk, mail, servers, j), true)
            } else if remote.page {
                (crate::parts::remote::page_name().to_owned(), crate::parts::remote::page::<S>(&dk, mail, remote, servers, mac), true)
            } else if let Some(id) = &accounts.detail
                && let Some(body) = accounts::detail::<S>(&dk, mail, accounts, composer, id)
            {
                // An account's own page, while the account is here.
                let a = mail.directory().account(id);
                (a.and_then(|a| a.info.address.clone()).or_else(|| a.map(|a| a.info.name.clone())).unwrap_or_default(), body, true)
            } else {
                (section_title(at).to_owned(), section::<S>(&dk, k, at, mail, accounts, composer, mac, remote, agents, dialog_w), false)
            };
            dialog::<S>(&dk, Dialog { key: "settings-dialog", title: &title, back, on_body: true, tint: None }, body, height, layer);
        }
        Overlay::AddAccount { .. } => {
            // Adding an account, once Crypt knows whose mail the address is: the dialog takes that
            // provider's colour (and keeps it through its steps, a failure included).
            let tint = accounts.form.look.as_ref().and_then(|l| crate::parts::mark::brand_color(&l.id));
            dialog::<S>(&dk, Dialog { key: "settings-dialog", title: &accounts::form_title(accounts), back: false, on_body: false, tint }, accounts::form::<S>(&dk, accounts), height, layer);
        }
        Overlay::Rule { .. } => {
            dialog::<S>(&dk, Dialog { key: "settings-dialog", title: &crate::parts::rules::title(mail), back: false, on_body: false, tint: None }, crate::parts::rules::sheet::<S>(&dk, mail, height), height, layer);
        }
        _ => {}
    }
}

/// "Delete “Receipts”?": what it does to the label's conversations (none are deleted), with
/// Cancel and Delete label, in the dialog skin. Return deletes, Escape or a click outside keeps it.
pub fn delete_label_dialog<S: Host>(_k: &Kit, mail: &Mail, height: f32, layer: &mut Vec<El>) {
    let Overlay::DeleteLabel { name, label, impact, stale, .. } = mail.overlay() else { return };
    let dk = theme::dialog_kit();
    let i = theme::dialog_ink();
    // No number the app knows to be stale: while changes to the label are on their way the
    // engine's count leaves them out.
    let impact = impact.filter(|_| !*stale && !mail.label_settling(label));
    let (title, body) = crate::words::delete_label_question(name, impact);
    let cancel = dialog_button::<S>(&dk, "delete-label-cancel", "Cancel", false, true, |s: &mut S, tx: &mut Tx| s.send(Event::CloseOverlay, tx)).mr(8.0);
    let delete = dialog_button::<S>(&dk, "delete-label-confirm", "Delete label", true, true, |s: &mut S, tx: &mut Tx| s.send(Event::LabelDeleteConfirm, tx)).mr(-12.0).autofocus();
    let body = col()
        .key("delete-label")
        .w_full()
        .px(DIALOG_PAD_X - ROW_PAD)
        .child(text(body).key("delete-label-body").font(ty::DIALOG_ROW).color(i.muted).wrap().w_full().min_w(0.0).px(ROW_PAD))
        .child(row().pt(32.0).px(ROW_PAD).w_full().justify_end().child(cancel).child(delete));
    dialog::<S>(&dk, Dialog { key: "delete-label-dialog", title: &title, back: false, on_body: false, tint: None }, body, height, layer);
}

/// What a dialog is: its key and title; Back before the title (a page inside a section); whether
/// it opens with the keys on its body (Settings' sections: the arrows scroll, Tab reaches the first
/// control) rather than its first control; a provider's tint (Add account).
pub struct Dialog<'a> {
    pub key: &'a str,
    pub title: &'a str,
    pub back: bool,
    pub on_body: bool,
    pub tint: Option<rune::Color>,
}

/// A dialog: 550 wide (less 16 a side in a narrow window), padding 20 / 32, radius 4,
/// `shadow::dialog()`, on the scrim (black 50% in Slate) that fades in 200 ms, in the look's own
/// mode: `k` is `theme::dialog_kit()`, and its fill `dialog_ink().dialog`. Its title
/// 16/20 at 400 with 16 under it; the close glyph 12 pt, 24 from the top and 32 from the right;
/// the body scrolls when the window is short. Escape, the scrim or the glyph answers an open
/// confirm first, goes back from a page or to Settings' list, then closes (`close_sheet`). The
/// sections' rows keep 24 at the sides, so the body adds 8 to make the dialog's 32.
pub fn dialog<S: Host>(k: &Kit, d: Dialog, body: El, height: f32, layer: &mut Vec<El>) {
    let i = theme::dialog_ink();
    let fill = d.tint.map_or(i.dialog, |c| crate::parts::mark::tinted(i.dialog, i.edge, c).0);
    // On a provider's tint the fill moves a tenth towards the brand's colour, which can take the
    // resting glyph tone under 3:1 (a bright brand on the dark dialog, a dark one on the light):
    // there the glyphs take the next tone up, which holds 3:1 on any such tint.
    let (glyph, glyph_over) = if d.tint.is_some() { (i.glyph_on, i.muted) } else { (i.glyph, i.glyph_on) };
    let back = d.back.then(|| {
        let b = row()
            .key("settings-back")
            .role("button")
            .label("Back")
            .size(24.0, 24.0)
            .ml(-6.0)
            .center()
            .radius(theme::radius::ROW)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.bar)
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .group_color(glyph_over)
            .cursor(rune::Cursor::Pointer)
            .child(icon(&crate::icons::BACK, 13.0).color(glyph).a11y_hidden())
            .on_press(|s: &mut S| {
                s.remote_back();
            });
        k.interactive(b)
    });
    let close = k.interactive(
        row()
            .key("sheet-close")
            .role("button")
            .label("Close")
            .size(24.0, 24.0)
            .center()
            .radius(theme::radius::ROW)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.bar)
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .group_color(glyph_over)
            .cursor(rune::Cursor::Pointer)
            .child(icon(&crate::icons::CLOSE, 12.0).color(glyph).a11y_hidden())
            .on_press(|s: &mut S| close_sheet(s)),
    );
    // The dialog carries the name; the title isn't said a second time.
    let head = row().key("header").w_full().pr(32.0).pb(16.0).gap(6.0).center_y().children(back).child(text(d.title.to_owned()).key("title").font(ty::DIALOG_TITLE).color(i.strong).truncate().shrink().min_w(0.0).a11y_hidden());
    let safe = theme::frame::safe();
    let top = safe[0] + if height < 760.0 { 24.0 } else { (height * 0.12).round() };
    let room = (height - top - safe[2] - 24.0 - 2.0 * DIALOG_PAD_Y - 36.0).max(160.0);
    // The body scrolls when the window is shorter than the dialog: a fade at its foot and a scroll
    // bar say it goes on; a control Tab reaches stops clear of the fade.
    let mut scroll = col().key("settings-scroll").w_full().max_h(room).scroll(rune::ScrollSpec { stick_bottom: false }).scroll_edge_fade(28.0).scroll_margin(36.0).child(body.px(DIALOG_PAD_X - ROW_PAD).transition(rune::Transition::none()));
    if d.on_body {
        scroll = scroll.focusable(true).tab_index(-1).autofocus().no_focus_ring();
    }
    let panel = col()
        .key(d.key.to_owned())
        .role("dialog")
        .label(d.title.to_owned())
        .w_full()
        .max_w(DIALOG_W)
        .pt(DIALOG_PAD_Y)
        .pb(DIALOG_PAD_Y)
        .radius(theme::radius::CARD)
        .fill(fill)
        .clip_rounded(theme::radius::CARD)
        // The dialog shows whole in one frame and goes in one; only the scrim under it fades,
        // so its words are never drawn through the page's.
        .transition(rune::Transition::none())
        .token_motion(k.motion.disclosure)
        .modal(true, close_sheet::<S>)
        .modal_click_outside(true)
        .child(head.px(DIALOG_PAD_X).transition(rune::Transition::none()).instant_changes())
        .child(k.scroll_bar(scroll.transition(rune::Transition::none()).instant_changes()))
        .child(close.pin(None, Some(18.0), Some(26.0), None));
    let panel = theme::shadow::apply(panel, theme::shadow::dialog());
    layer.push(el().key(format!("{}-scrim", d.key)).absolute(0.0, 0.0).w_full().h_full().fill(k.c.scrim).opacity_motion(theme::motion::SCRIM).a11y_hidden());
    layer.push(col().key(format!("{}-layer", d.key)).absolute(0.0, 0.0).w_full().h_full().px(16.0).pt(top).items_center().transition(rune::Transition::none()).child(panel));
}

/// The section a key of Settings belongs to (its dialog): ⌘K's "Settings: …" keys, the keys a
/// part asks to be shown (an account's addresses, OpenCode's row, a hook), and the sections' own.
pub fn section_of(key: &str) -> &'static str {
    match key {
        "accounts" | "accounts-heading" | "signatures" => "accounts",
        "replies" | "snippets" | "snippets-heading" => "replies",
        "general" | "mac-heading" | "notify" | "badge" | "login" | "mail-links" | "updates" => "general",
        "appearance" | "appearance-heading" | "mode" | "theme" | "accent" | "density" | "text-size" | "conversations" => "appearance",
        "inbox" | "inbox-heading" | "bundles" | "codes-done" | "morning-brief" | "screener" | "blocked" | "blocked-heading" => "inbox",
        "images" | "auto-images" | "images-exceptions" | "pictures" | "pictures-heading" | "contact-pictures" | "gravatar" => "images",
        k if k == crate::mail::rules::SECTION || k.starts_with("rule") => "rules",
        k if k.starts_with("agent") => "agents",
        k if k.starts_with("account") || k.starts_with("signature") => "accounts",
        k if k.starts_with("snippet") => "replies",
        _ => "advanced",
    }
}

/// A section's dialog title.
fn section_title(at: &str) -> &'static str {
    match at {
        "accounts" => "Accounts",
        "replies" => crate::words::SNIPPETS,
        "general" => crate::words::GENERAL,
        "appearance" => "Appearance",
        "inbox" => "Inbox",
        "images" => "Images and pictures",
        "rules" => "Rules",
        "agents" => crate::words::AGENTS,
        _ => crate::words::ADVANCED,
    }
}

/// A section's dialog body, drawn with the dialog's kit (`k`); `window` is the window's, for what shows
/// the window's own look (Appearance's preview and accents).
#[allow(clippy::too_many_arguments)]
fn section<S: Host>(k: &Kit, window: &Kit, at: &str, mail: &Mail, accounts: &Accounts, composer: &crate::compose::Composer, mac: &MacState, remote: &crate::remote::Remote, agents: &crate::agents::Agents, dialog_w: f32) -> El {
    let view = mail.view();
    let settings = mail.settings();
    let body = col().key(format!("settings-{at}")).w_full();
    match at {
        "accounts" => body.child(el().key("accounts-heading").a11y_hidden()).child(accounts::section::<S>(k, mail, accounts)),
        "replies" => body.child(crate::parts::snippets::section::<S>(k, mail, composer)),
        "general" => {
            let mut body = body;
            if !cfg!(target_arch = "wasm32") {
                body = body.child(this_mac::<S>(k, mac));
            }
            if let Some((line, action)) = update_line(mac) {
                body = body.child(mac_note::<S>(k, "updates", &line, action.map(|a| (a, MacChange::Update))));
            }
            body
        }
        "appearance" => {
            let mut body = body.child(el().key("appearance-heading").a11y_hidden()).child(row().w_full().px(ROW_PAD).pb(8.0).child(preview(window)));
            body = body.child(setting(k, "mode", "Mode", segments::<S, Appearance>(k, "Mode", &Appearance::ALL, settings.appearance, Appearance::name, Event::SetAppearance)));
            body = body.child(theme_setting(k, themes::<S>(k, &settings.theme))).child(theme_notes::<S>(k));
            body = body.child(setting(k, "accent", "Accent", accents::<S>(k, window.dark, settings.accent)));
            body = body.child(setting(k, "density", "Density", segments::<S, Density>(k, "Density", &Density::ALL, view.density, Density::name, Event::SetDensity)));
            body = body.child(setting(k, "text-size", "Text size", text_sizes::<S>(k, settings.text_size)));
            // How a conversation between people reads (parts/thread/turns.rs): turns, or every
            // message with its header.
            use inbox_core::settings::ReaderStyle;
            let style = segments::<S, ReaderStyle>(k, "Conversations", &[ReaderStyle::Turns, ReaderStyle::Classic], settings.reader, |r| if r == ReaderStyle::Turns { "Turns" } else { "Classic" }, Event::SetReaderStyle);
            body = body.child(setting(k, "conversations", "Conversations", style));
            // What the pane beside the list shows (shell/aside.rs); the reader always has the person.
            use inbox_core::settings::SidePane;
            let pane = segments::<S, SidePane>(k, "Side pane", &SidePane::ALL, settings.side_pane, SidePane::name, Event::SetSidePane);
            body = body.child(setting(k, "side-pane", "Side pane", pane));
            if !settings.is_appearance_default() {
                body = body.child(reset::<S>(k, "reset-appearance", "Reset appearance".to_owned(), Event::ResetAppearance));
            }
            body
        }
        "inbox" => {
            let mut body = body.child(el().key("inbox-heading").a11y_hidden());
            // How the inbox is laid out, in the default layout (every saved layout opens in it):
            // split into Important, Feed and Other, or one list by day whose receipts,
            // deliveries, promotions and the like collect into bundles (the bundles setting,
            // `set_bundles`: on is One list).
            if view.spec.id == PresetId::Column {
                let on = mail.bundles();
                let choice = segments::<S, bool>(k, crate::words::INBOX_LAYOUT, &[false, true], on, crate::words::inbox_layout, Event::SetBundles);
                body = body.child(setting(k, "bundles", crate::words::LAYOUT, choice)).child(note(k, "bundles-note", crate::words::inbox_layout_note(on)));
                body = body.child(toggle::<S>(k, "codes-done", crate::words::CODES_DONE, crate::mail::smart::done_after_copy(), |b| Event::Glance(crate::mail::smart::Act::DoneAfterCopy(b))));
                body = body.child(toggle::<S>(k, "morning-brief", crate::words::MORNING_BRIEF, settings.morning_brief, Event::SetMorningBrief));
            }
            body = body.child(toggle::<S>(k, "screener", crate::words::SCREENER, mail.screener_on(), |b| Event::Screen(crate::mail::screen::Act::Turn(b))));
            body.children(crate::parts::quiet::blocked::<S>(k, mail))
        }
        "images" => body.child(images::<S>(k, mail, composer)).child(pictures::<S>(k, mail)),
        "rules" => body.child(crate::parts::rules::section::<S>(k, mail)),
        "agents" => body.child(crate::parts::agents::section::<S>(k, mail, agents)),
        _ => {
            let mut body = body.child(el().key("advanced").a11y_hidden());
            if !cfg!(target_arch = "wasm32") {
                body = body.child(crate::parts::opencode::section::<S>(k, mail));
            }
            body = body.children(crate::parts::remote::row_in_settings::<S>(k, remote));
            body = body.children(accounts::clients_block::<S>(k, mail, accounts, dialog_w - 160.0));
            body = body.children(providers(k, mail));
            if cfg!(target_arch = "wasm32") {
                body = body.child(crate::parts::remote::sign_out::<S>(k, remote));
            }
            body
        }
    }
}

/// A build that updates itself: where that stands, and its one action.
fn update_line(mac: &MacState) -> Option<(String, Option<&'static str>)> {
    match mac.update {
        crate::native::Update::Off => None,
        crate::native::Update::Idle => Some((crate::native::name_and_version(), Some(crate::words::CHECK_FOR_UPDATES))),
        crate::native::Update::Checking => Some((crate::words::CHECKING_FOR_UPDATES.to_owned(), None)),
        crate::native::Update::Current => Some((crate::words::UP_TO_DATE.to_owned(), Some(crate::words::CHECK_FOR_UPDATES))),
        crate::native::Update::Ready => Some((crate::words::UPDATE_READY.to_owned(), Some(crate::words::RESTART_TO_UPDATE))),
    }
}

/// Settings' list (Superhuman's `.Footer-settings-menu`), for the right pane: "Settings" (16/20, padding
/// 36 / 2rem / 16), then the sections' headers (12/16 at 600, 20 above and 8 below) and rows
/// (12/16 on a 24 pt pitch, words at the quiet 70%). Every plain on/off setting is a row with a
/// switch at its end; anything bigger is a row that opens its section's dialog. One list for the
/// keys: J / K and the arrows move, Return opens a row or flips its switch, Escape closes.
/// in_pane: the right pane's body (it scrolls it, and its foot has the gear); else its own pane
/// over the window's right side (list_pane), which scrolls and has a close glyph.
#[allow(clippy::too_many_arguments)]
pub fn list<S: Host>(k: &Kit, mail: &Mail, accounts: &Accounts, mac: &MacState, remote: &crate::remote::Remote, agents: &crate::agents::Agents, in_pane: bool) -> El {
    let i = theme::ink(k.dark);
    let settings = mail.settings();
    let mut keys: Vec<String> = Vec::new();
    let mut rows = col().key("settings-rows").w_full();
    let header = |key: &str, words: &str| row().key(key.to_owned()).w_full().pt(20.0).pb(8.0).child(text(words.to_owned()).font(ty::HEADING).color(i.strong).role("heading"));
    let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };

    // Mail: the accounts and what's written with.
    let dir = mail.directory();
    let accounts_value = if dir.demo() { "Demo".to_owned() } else { count(dir.accounts.len(), "account", "accounts") };
    rows = rows.child(header("list-mail", "Mail"));
    rows = rows.child(open_row::<S>(k, &mut keys, "list-accounts", "Accounts", Some(accounts_value), "accounts"));
    let replies = settings.snippets.len();
    rows = rows.child(open_row::<S>(k, &mut keys, "list-replies", crate::words::SNIPPETS, Some(if replies == 0 { "None".to_owned() } else { replies.to_string() }), "replies"));
    let _ = accounts;

    // General: this Mac's notifications, badge, login and email links.
    if !cfg!(target_arch = "wasm32") {
        rows = rows.child(header("list-general", crate::words::GENERAL));
        let notify = mac.prefs.notify;
        rows = rows.child(switch_row::<S>(k, &mut keys, "list-notify", crate::words::NEW_MAIL_NOTIFICATIONS, notify != Notify::Off, move |s: &mut S, tx: &mut Tx| s.set_mac(MacChange::Notify(if notify == Notify::Off { Notify::People } else { Notify::Off }), tx)));
        #[cfg(not(target_os = "linux"))]
        {
            let (on, all) = (mac.prefs.badge, mac.prefs.badge_all);
            rows = rows.child(switch_row::<S>(k, &mut keys, "list-badge", crate::words::BADGE_LABEL, on, move |s: &mut S, tx: &mut Tx| {
                use crate::native::Badge;
                s.set_mac(MacChange::Badge(if on { Badge::Off } else if all { Badge::All } else { Badge::Important }), tx);
            }));
        }
        // What the system keeps off, said once, with the way there.
        #[cfg(target_os = "macos")]
        {
            use inbox_mac::Permission;
            let refused = mac.permission == Permission::Refused && (mac.prefs.notify != Notify::Off || mac.badge_hidden());
            if refused || mac.badge_hidden() {
                let words = if refused { "Off in System Settings" } else { "Dock badge off in System Settings" };
                rows = rows.child(action_row::<S>(k, &mut keys, "list-notify-off", words, None, "Open", MacChange::OpenNotificationSettings, true));
            }
        }
        if mac.login != inbox_mac::LoginItem::Unavailable {
            let on = matches!(mac.login, inbox_mac::LoginItem::On | inbox_mac::LoginItem::NeedsApproval);
            rows = rows.child(switch_row::<S>(k, &mut keys, "list-login", "Open at login", on, move |s: &mut S, tx: &mut Tx| s.set_mac(MacChange::Login(!on), tx)));
        }
        #[cfg(target_os = "macos")]
        match &mac.mail_links {
            inbox_mac::MailLinks::Other(app) => rows = rows.child(action_row::<S>(k, &mut keys, "list-mail-links", "Email links", Some(app.clone()), "Use Crypt", MacChange::UseForMailLinks, false)),
            inbox_mac::MailLinks::Inbox => rows = rows.child(value_row(k, "list-mail-links", "Email links", "Crypt")),
            inbox_mac::MailLinks::Unknown => {}
        }
        let what = format!("{} · {}", Notify::name(notify), crate::native::Badge::name(mac.prefs.badge_choice()));
        rows = rows.child(open_row::<S>(k, &mut keys, "list-general-more", crate::words::NOTIFICATION_CHOICES, Some(what), "general"));
    }

    // Appearance.
    rows = rows.child(header("list-appearance", "Appearance"));
    let theme_name = Theme::ALL.iter().find(|t| ThemeId::of(**t) == settings.theme).map(|t| t.name().to_owned()).or_else(|| crate::themes::loaded().themes.iter().find(|t| t.id == settings.theme.as_str()).map(|t| t.name.clone())).unwrap_or_default();
    rows = rows.child(open_row::<S>(k, &mut keys, "list-appearance-open", "Theme", Some(format!("{theme_name}, {}", settings.appearance.name())), "appearance"));

    // Inbox.
    rows = rows.child(header("list-inbox", "Inbox"));
    if mail.view().spec.id == PresetId::Column {
        rows = rows.child(open_row::<S>(k, &mut keys, "list-layout", crate::words::LAYOUT, Some(crate::words::inbox_layout(mail.bundles()).to_owned()), "inbox"));
        let codes = crate::mail::smart::done_after_copy();
        rows = rows.child(switch_row::<S>(k, &mut keys, "list-codes-done", crate::words::CODES_DONE, codes, move |s: &mut S, tx: &mut Tx| s.send(Event::Glance(crate::mail::smart::Act::DoneAfterCopy(!codes)), tx)));
        let brief = settings.morning_brief;
        rows = rows.child(switch_row::<S>(k, &mut keys, "list-morning-brief", crate::words::MORNING_BRIEF, brief, move |s: &mut S, tx: &mut Tx| s.send(Event::SetMorningBrief(!brief), tx)));
    }
    let screener = mail.screener_on();
    rows = rows.child(switch_row::<S>(k, &mut keys, "list-screener", crate::words::SCREENER, screener, move |s: &mut S, tx: &mut Tx| s.send(Event::Screen(crate::mail::screen::Act::Turn(!screener)), tx)));
    let rules = mail.rules().kept.as_ref().map_or(0, |r| r.rules.len());
    rows = rows.child(open_row::<S>(k, &mut keys, "list-rules", "Rules", Some(if rules == 0 { "None".to_owned() } else { rules.to_string() }), "rules"));
    let blocked = mail.quiet().blocked.len();
    if blocked > 0 {
        rows = rows.child(open_row::<S>(k, &mut keys, "list-blocked", crate::words::BLOCKED_SENDERS, Some(blocked.to_string()), "inbox"));
    }

    // Images and pictures.
    rows = rows.child(header("list-images", "Images and pictures"));
    let auto = mail.auto_images();
    rows = rows.child(switch_row::<S>(k, &mut keys, "list-auto-images", "Load images", auto, move |s: &mut S, tx: &mut Tx| s.send(Event::SetAutoImages(!auto), tx)));
    rows = rows.child(open_row::<S>(k, &mut keys, "list-images-more", "Always show images from", None, "images"));
    let contacts = settings.contact_pictures;
    rows = rows.child(switch_row::<S>(k, &mut keys, "list-contact-pictures", "Pictures from Contacts", contacts, move |s: &mut S, tx: &mut Tx| s.send(Event::SetContactPictures(!contacts), tx)));
    let gravatar = settings.gravatar;
    rows = rows.child(switch_row::<S>(k, &mut keys, "list-gravatar", "Pictures from Gravatar", gravatar, move |s: &mut S, tx: &mut Tx| s.send(Event::SetGravatar(!gravatar), tx)));

    // Agents, and the rest.
    rows = rows.child(header("list-more", "More"));
    if !cfg!(target_arch = "wasm32") && remote.available {
        let n = agents.clients.as_deref().map_or(0, <[_]>::len);
        rows = rows.child(open_row::<S>(k, &mut keys, "list-agents", crate::words::AGENTS, Some(if n == 0 { "None yet".to_owned() } else { count(n, "connected", "connected") }), "agents"));
    }
    rows = rows.child(open_row::<S>(k, &mut keys, "list-advanced", crate::words::ADVANCED, None, "advanced"));
    rows = rows.child(action_row::<S>(k, &mut keys, "list-report-issue", "Help", None, crate::words::REPORT_ISSUE, MacChange::ReportIssue, false));
    if let Some((line, action)) = update_line(mac) {
        rows = match action {
            Some(a) => rows.child(action_row::<S>(k, &mut keys, "list-updates", &line, None, a, MacChange::Update, false)),
            None => rows.child(value_row(k, "list-updates", &line, "")),
        };
    }

    let pad = theme::frame::side_pad();
    // Its own pane closes on a glyph where the shortcuts pane has it (the right pane has the gear).
    let close = (!in_pane).then(|| {
        k.interactive(
            row()
                .key("settings-list-close")
                .role("button")
                .label("Close")
                .help("Close · Esc")
                .size(20.0, 20.0)
                .mr(-4.0)
                .center()
                .radius(10.0)
                .focusable(true)
                .focus_ring(2.0, 1.0, i.bar)
                .cursor(rune::Cursor::Pointer)
                .child(icon(&crate::icons::CLOSE, 12.0).color(i.glyph).a11y_hidden())
                .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::CloseOverlay, tx)),
        )
    });
    let title = row().key("settings-title").w_full().pt(36.0).pb(16.0).px(pad).center_y().justify_between().child(text("Settings").font(ty::DIALOG_TITLE).color(i.strong).role("heading")).children(close);
    let rows = rows.px(pad).pb(24.0);
    let order = keys.clone();
    let root = col()
        .key("settings-list")
        .role("list")
        .label("Settings")
        .w_full()
        .focus_group()
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .autofocus()
        // J and K as the arrows (the group's own); Return and Space press the row's control.
        .on_key(move |_s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
                return false;
            }
            let step = match &ev.key {
                rune::Key::Text(c) if c.eq_ignore_ascii_case("j") => 1,
                rune::Key::Text(c) if c.eq_ignore_ascii_case("k") => -1,
                rune::Key::Down if tx.focused() == Some("settings-list") => 1,
                rune::Key::Up if tx.focused() == Some("settings-list") => -1,
                _ => return false,
            };
            let at = tx.focused().and_then(|f| order.iter().position(|k| k == f));
            let next = match at {
                Some(n) => (n as i32 + step).clamp(0, order.len() as i32 - 1) as usize,
                None => if step > 0 { 0 } else { order.len().saturating_sub(1) },
            };
            if let Some(key) = order.get(next) {
                tx.focus(key.clone(), true);
                tx.scroll_into_view(key.clone());
            }
            true
        })
        .child(title);
    if in_pane {
        return root.child(rows);
    }
    root.h_full().child(k.scroll_bar(col().key("settings-list-scroll").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).scroll_edge_fade(6.0).child(rows)))
}

/// Settings' list where the window has no right pane (narrow, or hidden with the shortcut): laid
/// over the window's right side as the shortcuts pane is, the right pane's width (frame::side) and
/// the whole height, on the sidebar's ground with its soft shadow (0 0 30 black at 15%), nothing
/// dimmed. keys: it has the keys (no dialog over it): Escape or a click outside closes it.
pub fn list_pane<S: Host>(k: &Kit, list: El, width: f32, keys: bool, layer: &mut Vec<El>) {
    let i = theme::ink(k.dark);
    let w = theme::frame::side(width).min(width);
    let mut pane = col().key("settings-pane").role("dialog").label("Settings").w(w).h_full().fill(i.sidebar).transition(rune::Transition::none()).child(list);
    pane = theme::shadow::apply(pane, &[PANE_SHADOW]);
    if keys {
        pane = pane.modal(true, |s: &mut S| s.send_quiet(Event::CloseOverlay)).modal_click_outside(true);
    }
    layer.push(col().key("settings-pane-layer").absolute(0.0, 0.0).w_full().h_full().pt(theme::frame::safe()[0]).items_end().transition(rune::Transition::none()).child(pane));
}

/// The pane's shadow, the shortcuts pane's (spec.md 3.3).
const PANE_SHADOW: rune::Shadow = rune::Shadow { x: 0.0, y: 0.0, blur: 30.0, spread: 0.0, color: rune::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.15 }, inset: false };

/// A row of Settings' list.
fn list_row(key: &str) -> El {
    row().key(key.to_owned()).w_full().h(LIST_ROW).gap(8.0).center_y()
}

/// A list row that opens its section's dialog: its name, what it's set to (quieter), a chevron.
fn open_row<S: Host>(k: &Kit, keys: &mut Vec<String>, key: &str, label: &str, value: Option<String>, at: &'static str) -> El {
    let i = theme::ink(k.dark);
    keys.push(key.to_owned());
    let b = list_row(key)
        .role("button")
        .label(label.to_owned())
        .description(value.clone().unwrap_or_default())
        .px(8.0)
        .mx(-8.0)
        .radius(theme::radius::ROW)
        .focusable(true)
        // The keys' row: the list cursor's fill, no bar (Ryan's standing rule).
        .focus_fill(i.list_cursor)
        .hover(i.hover)
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        // The name keeps its width in a narrow pane; what it's set to gives way.
        .child(text(label.to_owned()).font(ty::UI).color(i.muted).a11y_hidden())
        .child(el().grow(1.0).a11y_hidden())
        // Quiet, at the tone that holds on the cursor's fill too.
        .children(value.map(|v| text(v).font(ty::UI).color(i.dim).truncate().shrink().min_w(0.0).a11y_hidden()))
        .child(icon(&crate::icons::CHEVRON_RIGHT, 10.0).color(i.glyph).a11y_hidden())
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::SettingsAt(Some(at)), tx));
    k.interactive(b)
}

/// A list row with a switch at its end; the row's name is the switch's.
fn switch_row<S: Host>(k: &Kit, keys: &mut Vec<String>, key: &str, label: &str, on: bool, flip: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let control = format!("{key}-switch");
    keys.push(control.clone());
    list_row(key).role("presentation").child(text(label.to_owned()).font(ty::UI).color(i.muted).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden()).child(switch::<S>(k, &control, label, on, flip))
}

/// A list row that says something with no control: its name and value.
fn value_row(k: &Kit, key: &str, label: &str, value: &str) -> El {
    let i = theme::ink(k.dark);
    list_row(key).role("group").label(format!("{label} {value}")).child(text(label.to_owned()).font(ty::UI).color(i.muted).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden()).child(text(value.to_owned()).font(ty::UI).color(i.faint).truncate().a11y_hidden())
}

/// A list row with words (or a value) and one action at its end, in the link colour: the system's
/// notifications, email links, updates. `quiet`: the words are a note (the faint tone).
#[allow(clippy::too_many_arguments)]
fn action_row<S: Host>(k: &Kit, keys: &mut Vec<String>, key: &str, label: &str, value: Option<String>, action: &str, change: MacChange, quiet: bool) -> El {
    let i = theme::ink(k.dark);
    let button = format!("{key}-action");
    keys.push(button.clone());
    let b = row()
        .key(button)
        .role("button")
        .label(action.to_owned())
        .h(LIST_ROW)
        .px(6.0)
        .mr(-6.0)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_fill(i.list_cursor)
        .hover(i.hover)
        .cursor(rune::Cursor::Pointer)
        .child(text(action.to_owned()).font(ty::UI_MEDIUM).color(i.link).a11y_hidden())
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.set_mac(change.clone(), tx));
    list_row(key)
        .role("group")
        .label(label.to_owned())
        .child(text(label.to_owned()).font(ty::UI).color(if quiet { i.faint } else { i.muted }).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden())
        .children(value.map(|v| text(v).font(ty::UI).color(i.faint).truncate().shrink().a11y_hidden()))
        .child(k.interactive(b))
}

/// Pictures beside people's names in a conversation's turns (mail/faces.rs): from Contacts
/// (macOS asks once, when it's turned on here, never before) and from Gravatar, both off by
/// default; a brand's own logo, BIMI and initials need no choice.
fn pictures<S: Host>(k: &Kit, mail: &Mail) -> El {
    let s = mail.settings();

    use crate::mail::faces::ContactsAccess as A;
    let access = match crate::mail::faces::contacts_access() {
        A::Denied | A::Restricted if s.contact_pictures => "macOS doesn't let Crypt read Contacts. Allow it in System Settings › Privacy & Security › Contacts.",
        A::NotAsked if s.contact_pictures => "macOS asks you once.",
        _ => "The pictures you've set for people in Contacts, read on this computer.",
    };
    col()
        .key("pictures")
        .w_full()
        .pb(8.0)
        .child(heading(k, "pictures-heading", "Pictures"))
        .child(toggle::<S>(k, "contact-pictures", "From Contacts", s.contact_pictures, Event::SetContactPictures))
        .child(note(k, "contact-pictures-note", access))
        .child(toggle::<S>(k, "gravatar", "From Gravatar", s.gravatar, Event::SetGravatar))
        .child(note(k, "gravatar-note", "Asks Gravatar for each sender's picture, which tells Gravatar whose mail you read. Companies' own logos (BIMI) and initials need nothing."))
}

/// Images: automatic remote image loading (on by default; trackers, Spam and suspicious mail
/// stay blocked), with the "Always show images from" exception list shown when automatic loading
/// is off or senders are already saved: a sub-header (12/20) and rows as Superhuman's block list
/// (each sender 12/20 at 600, Remove a word button at the row's end).
fn images<S: Host>(k: &Kit, mail: &Mail, composer: &crate::compose::Composer) -> El {
    let i = theme::ink(k.dark);
    let auto = mail.auto_images();
    let mut section = col()
        .key("images")
        .w_full()
        .pb(8.0)
        .child(heading(k, "images-heading", "Images"))
        // Its words are the control's name (it read "Load images" under "Load images
        // automatically"), and short enough to leave the control inside the sheet.
        .child(toggle::<S>(k, "auto-images", "Load images", auto, Event::SetAutoImages));
    if let Some(list) = composer.outbox.image_senders.as_ref()
        && (!auto || !list.is_empty())
    {
        if list.is_empty() {
            section = section.child(
                row()
                    .key("images-exceptions")
                    .w_full()
                    .min_h(ROW_H)
                    .px(ROW_PAD)
                    .gap(16.0)
                    .center_y()
                    .justify_between()
                    .child(text("Always show images from").font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).shrink().min_w(0.0))
                    .child(text("No one yet").font(ty::DIALOG_ROW).color(i.muted)),
            );
        } else {
            let mut out = col().key("images-list").w_full().role("list");
            for entry in list {
                let sender = entry.sender.clone();
                // A whole domain is "@x.com" in the engine; said as people read it.
                let shown = match sender.strip_prefix('@') {
                    Some(domain) => format!("Anyone at {domain}"),
                    None => sender.clone(),
                };
                let a = sender.clone();
                // Its words end where the dialog's do (a last button's optical alignment).
                let remove = dialog_button::<S>(k, &format!("trusted-{sender}-remove"), "Remove", false, true, move |s: &mut S, tx: &mut Tx| s.send(Event::TrustSender(a.clone(), false), tx))
                    .label(format!("Stop always showing images from {shown}"))
                    .no_focus_ring()
                    .mr(-12.0);
                out = out.child(
                    row()
                        .key(format!("trusted-{sender}"))
                        .role("listitem")
                        .label(shown.clone())
                        .w_full()
                        .min_h(36.0)
                        .px(ROW_PAD)
                        .gap(12.0)
                        .center_y()
                        .justify_between()
                        .child(text(shown).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).truncate().shrink().min_w(0.0).a11y_hidden())
                        .child(remove),
                );
            }
            section = section.child(
                col()
                    .key("images-exceptions")
                    .w_full()
                    .child(row().w_full().px(ROW_PAD).pt(8.0).pb(4.0).child(text("Always show images from").font(ty::DIALOG_ROW).color(i.strong)))
                    .child(out),
            );
        }
    }
    section
}


/// Optional providers (the providers lane adds them): a group of its own above Advanced, shown only
/// while there is something in it. Nothing yet.
fn providers(_k: &Kit, _mail: &Mail) -> Option<El> {
    None
}

/// What lives in Settings' Advanced part, by key: asked to show one, Settings opens it first.
pub fn in_advanced(key: &str) -> bool {
    key == "advanced" || ["opencode", "remote-open", "client-", "clients-", "ms-client"].iter().any(|p| key.starts_with(p))
}

/// A signature per address the person writes from (on an account's page, that account's): one row
/// each, its first line or "None", in
/// order of use (the most sent from first; the address new mail goes from first on a tie, then
/// those with a signature; 97, round 12). A press opens that one's
/// editor in place (one at a time): a plain field (Return breaks the line), saved as it's typed;
/// the conventional "-- " line always goes above it. New messages get it under their text,
/// replies and forwards above the quote; it follows From while untouched.
pub(super) fn signatures<S: Host>(k: &Kit, mail: &Mail, composer: &crate::compose::Composer, only: Option<&str>) -> Option<El> {
    let i = theme::ink(k.dark);
    let mut ids = crate::compose::identities(mail.directory());
    // On an account's own page, its own addresses.
    if let Some(a) = only {
        ids.retain(|(account, _, _)| account == a);
    }
    if ids.is_empty() {
        return None;
    }
    let settings = mail.settings();
    let defaults: Vec<String> = mail.directory().accounts.iter().flat_map(|a| a.identities.iter().filter(|x| x.default).map(|x| x.address.to_lowercase())).collect();
    let has_text = |addr: &str| settings.signatures.get(&addr.to_lowercase()).is_some_and(|s| !s.text.trim().is_empty());
    // By use: the address with the most in Sent first (the engine's SentCounts, asked as Settings
    // opens); on a tie the default address, then those with a signature, then account order.
    let used = |addr: &str| composer.outbox.sent_counts.get(&addr.to_lowercase()).copied().unwrap_or(0);
    ids.sort_by_key(|(_, addr, _)| (std::cmp::Reverse(used(addr)), !defaults.contains(&addr.to_lowercase()), !has_text(addr)));
    // Every address the person can send from, each with its signature: the address first (six
    // send-as addresses often share one name), the default marked; one Gmail hasn't verified is
    // listed as one that can't be used, and why (round 15, item 3). The default is Gmail's to
    // change (the engine has no command for it).
    let mut out = col().key("signatures").w_full().child(heading(k, "signatures-heading", "Addresses you send from"));
    let listed: Vec<String> = ids.iter().map(|(_, a, _)| a.to_lowercase()).collect();
    let all_named_alike = {
        let mut n: Vec<String> = mail.directory().accounts.iter().flat_map(|a| a.identities.iter().map(|x| x.name.trim().to_lowercase())).filter(|n| !n.is_empty()).collect();
        n.sort();
        n.dedup();
        n.len() <= 1
    };
    for (account, address, _) in ids {
        let key = address.to_lowercase();
        let Some(edit) = composer.signatures.get(&key) else { continue };
        let open = composer.signature_open.as_deref() == Some(key.as_str());
        let first = edit.text.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned);
        let identity = mail.directory().account(&account).and_then(|a| a.identities.iter().find(|x| x.address.eq_ignore_ascii_case(&address)));
        // "Default" only where the account has more than one address to choose from.
        let several = mail.directory().account(&account).is_some_and(|a| a.identities.len() > 1);
        let default = several && defaults.contains(&key);
        // Its name only where names differ (a person with six addresses all named alike reads
        // the addresses).
        let name = identity.map(|x| x.name.trim().to_owned()).filter(|n| !n.is_empty() && !all_named_alike);
        let mut facts: Vec<String> = Vec::new();
        if default {
            facts.push("Default".to_owned());
        }
        if let Some(n) = name {
            facts.push(n);
        }
        let label = address.clone();
        // The engine's last identities check of it failed: said in its place, in red.
        let failed = mail.directory().account(&account).and_then(|a| a.identity_facts.iter().find(|f| f.address.eq_ignore_ascii_case(&address))).filter(|f| f.passed == Some(false)).map(|f| crate::words::identity_check_failed(f.why.as_deref()));
        let k0 = key.clone();
        // Superhuman's 44 pt setting row: the address at 600 in `strong`, its facts and first line
        // at 400 a tone back (12/20 each); the fill bleeds 12 past the words; focus is a fill
        // step (no bar).
        let line = row()
            .key(format!("signature-row-{key}"))
            .role("button")
            .label(format!("Signature for {address}"))
            .description({
                let mut d = facts.clone();
                d.push(failed.map_or_else(|| first.clone().unwrap_or_else(|| "No signature".to_owned()), str::to_owned));
                d.join(", ")
            })
            .expanded(open)
            .w_full()
            .min_h(ROW_H)
            .px(12.0)
            .py(2.0)
            .gap(12.0)
            .center_y()
            .radius(theme::radius::ROW)
            .focusable(true)
            .focus_fill(i.selected)
            .no_focus_ring()
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .child(
                col().grow(1.0).min_w(0.0)
                    .child(text(label).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).truncate().a11y_hidden())
                    .child({
                        let lead = if facts.is_empty() { String::new() } else { format!("{}  ·  ", facts.join("  ·  ")) };
                        match &first {
                            _ if let Some(why) = failed => text(format!("{lead}{why}")).font(ty::DIALOG_ROW).color(k.c.danger.fg).wrap().a11y_hidden(),
                            Some(l) => text(format!("{lead}{l}")).font(ty::DIALOG_ROW).color(i.muted).truncate().a11y_hidden(),
                            None => text(format!("{lead}No signature")).font(ty::DIALOG_ROW).color(i.faint).a11y_hidden(),
                        }
                    }),
            )
            .child(icon(if open { &crate::icons::CHEVRON_DOWN } else { &crate::icons::CHEVRON_RIGHT }, 12.0).color(i.glyph).a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.signature_open((!open).then(|| k0.clone()), tx))
            // Return opens it too, as Space does (a disclosure, not a default button).
            .on_key({
                let k3 = key.clone();
                move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
                    if ev.key == rune::Key::Enter && !ev.mods.cmd && !ev.mods.alt && !ev.mods.ctrl && !ev.mods.shift {
                        s.signature_open((!open).then(|| k3.clone()), tx);
                        return true;
                    }
                    false
                }
            });
        let mut item = col().key(format!("signature-item-{key}")).w_full().px(12.0).child(k.interactive(line));
        if open {
            let (k1, k2, k4, k5) = (key.clone(), key.clone(), key.clone(), key.clone());
            // Superhuman's `.Dialog-input`: no box, 12/20 at 600 on a 1 pt underline (`bar` while
            // the keys are in it), "No signature" at the AA floor.
            let field = rune::text_input(edit, weight(ty::DIALOG_ROW, 600.0))
                .key(format!("signature-{key}"))
                .w_full()
                .min_h(2.0 * ty::DIALOG_ROW.line_px())
                .pb(4.0)
                .color(i.strong)
                .placeholder("No signature", i.faint)
                .caret(i.strong, k.selection())
                .label(format!("Signature for {address}"))
                .spellcheck(settings.spellcheck)
                .on_edit(move |s: &mut S| s.signature_edit(&k1))
                .on_input_change(move |s: &mut S, tx: &mut Tx| s.signature_changed(&k2, tx))
                .on_submit(move |s: &mut S, tx: &mut Tx| {
                    s.signature_edit(&k4).insert("\n");
                    s.signature_changed(&k4, tx);
                })
                // A signature in Arabic or Hebrew lines up on the right, paragraph by paragraph.
                .dir_by_paragraph()
                .border_sides([0.0, 0.0, 1.0, 0.0], if edit.focused { i.bar } else { i.underline });
            // Done, the primary, at the end (its words end where the field does); Make default, a
            // tertiary, at the start (its words start where the field's do).
            let done = dialog_button::<S>(k, &format!("signature-done-{key}"), "Done", true, true, move |s: &mut S, tx: &mut Tx| {
                s.signature_open(None, tx);
                tx.focus(format!("signature-row-{k5}"), true);
            })
            .no_focus_ring()
            .mr(-12.0);
            // Another of the account's addresses: it can be the one new mail starts from.
            let make = (several && !default).then(|| {
                let (acc, addr) = (account.clone(), address.clone());
                dialog_button::<S>(k, &format!("signature-default-{key}"), crate::words::MAKE_DEFAULT, false, true, move |s: &mut S, tx: &mut Tx| s.set_default_from(&acc, &addr, tx)).no_focus_ring().ml(-12.0)
            });
            item = item.child(col().w_full().px(12.0).pt(4.0).pb(12.0).gap(12.0).child(field).child(row().w_full().gap(8.0).center_y().children(make).child(el().grow(1.0)).child(done)));
        }
        out = out.child(item);
    }
    // Addresses Gmail lists for a sending account but that can't be used in From yet: listed,
    // with why, and nothing to press.
    for a in mail.directory().accounts.iter().filter(|a| crate::compose::can_account(a) == crate::compose::Can::Yes && only.is_none_or(|x| x == a.info.id)) {
        // Not one already listed as usable (the same address verified on another account).
        // And those the engine says it once had and Gmail no longer lists (identity_facts).
        let gone: Vec<(String, crate::words::IdentityWhy)> = a.identity_facts.iter().filter(|f| f.unusable == Some("goneFromAccount")).map(|f| (f.address.clone(), crate::words::IdentityWhy::Gone)).collect();
        let unverified: Vec<(String, crate::words::IdentityWhy)> = a.identities.iter().filter(|x| !x.verified).map(|x| (x.address.clone(), crate::words::IdentityWhy::NotVerified)).collect();
        for (address, reason) in unverified.into_iter().chain(gone).filter(|(x, _)| !listed.contains(&x.to_lowercase())) {
            let why = crate::words::identity_unusable(reason);
            out = out.child(
                col().key(format!("identity-unusable-{}", address.to_lowercase())).w_full().px(12.0).child(
                    col()
                        .w_full()
                        .min_h(ROW_H)
                        .px(12.0)
                        .py(2.0)
                        .justify_center()
                        .role("group")
                        .label(format!("{address}: {why}"))
                        .child(text(address.clone()).font(weight(ty::DIALOG_ROW, 600.0)).color(i.muted).truncate().a11y_hidden())
                        .child(text(why).font(ty::DIALOG_ROW).color(i.faint).wrap().w_full().a11y_hidden()),
                ),
            );
        }
    }
    Some(out)
}


/// Escape, a click outside or Close: answers an open "Remove account?" or a rule's Delete
/// confirm first, goes back from a page or to Settings' list, then closes (4N3).
fn close_sheet<S: Host>(s: &mut S) {
    // The sheet's modal takes Escape before the app's keys do, so the rule sheet's own Escape
    // (`Overlay::Rule` in commands.rs) never runs: its Delete confirm shrinks back here.
    if matches!(s.mail().overlay(), Overlay::Rule { .. }) && s.mail().rules().sheet.as_ref().is_some_and(|x| x.confirm) {
        s.send_quiet(Event::Rule(crate::mail::rules::Act::AskDelete(false)));
        return;
    }
    if !s.cancel_remove() && !s.remote_back() {
        // A section's dialog goes back to Settings' list (or closes, opened straight away).
        if *s.mail().overlay() == Overlay::Settings && s.mail().settings_at().is_some() {
            s.send_quiet(Event::SettingsAt(None));
        } else {
            s.send_quiet(Event::CloseOverlay);
        }
    }
}

/// Email links: which app opens them, and the way to make it Inbox (the system asks the person
/// to confirm). Nothing until the system says.
#[cfg(target_os = "macos")]
fn mail_links<S: Host>(k: &Kit, links: &inbox_mac::MailLinks) -> Option<El> {
    use inbox_mac::MailLinks;
    let i = theme::ink(k.dark);
    let (line, other) = match links {
        MailLinks::Unknown => return None,
        MailLinks::Inbox => ("Open in Crypt".to_owned(), false),
        MailLinks::Other(app) => (format!("Open in {app}"), true),
    };
    // Named as its setting, as the segmented controls are: `setting` keeps its label from VoiceOver.
    let mut r = row().role("group").label("Email links".to_owned()).gap(12.0).center_y().child(text(line).font(ty::UI).color(i.muted));
    if other {
        let label = "Use Crypt";
        let b = row()
            .key("mail-links-use")
            .role("button")
            .label(label.to_owned())
            .h(30.0)
            .px(10.0)
            .center_y()
            .radius(theme::radius::CARD)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .child(text(label.to_owned()).font(ty::UI).color(i.text).a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.set_mac(MacChange::UseForMailLinks, tx));
        r = r.child(k.interactive(b));
    }
    Some(r)
}
