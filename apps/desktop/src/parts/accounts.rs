//! Settings › Accounts and the add account form. Each account on one row: its mark, name,
//! address and kind, and where its mail stands in plain words, with Sync now (Sign in again
//! when it needs it) and Remove (which grows into its confirm in place, the row tinted a dim
//! red). The address and the state share the line under the name when both fit; when they
//! don't, the state takes a line of its own under the address, which never gives way to it.
//! With only the demo mail there's one line and Add account. The form asks which kind:
//! an IMAP server's details, with the port and username filled in as it can and a test before
//! adding; or Google, one button that signs in in the browser, a quiet wait, and a field to
//! paste into only when the browser can't hand the sign-in back. What went wrong is one
//! sentence beside the buttons.

use inbox_api::{Account, BackfillState, Fault, SyncState};
use rune::{Color, El, TextEdit, Tx, col, el, row, text};
use rune_kit::{Kit, TextInput};

use crate::accounts::{Accounts, Action, Field, Form, Kind, NO_GOOGLE, Security, Status};
use crate::host::Host;
use crate::mail::dir::{Rights, kind_name, sentence};
use crate::mail::Mail;
use crate::parts::mark::account_mark;
use crate::theme::{self, ty, weight};

/// Every form control is this wide, as Settings' are.
/// The form's labels: the longest of them ("Email address") and a little.
const LABEL_W: f32 = 100.0;

/// A quiet text button; `strong` fills it, `danger` makes it the one red thing.
fn button<S: Host>(k: &Kit, key: &str, label: &str, strong: bool, danger: bool, enabled: bool, action: Action) -> El {
    let i = theme::ink(k.dark);
    let (fill, ink) = match (strong, danger) {
        (_, true) => (Some(k.c.danger.icon), Color::WHITE),
        (true, false) => (Some(i.chip), i.text),
        (false, false) => (None, i.muted),
    };
    let mut b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(30.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .focusable(enabled)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
        .child(text(label.to_owned()).font(if strong || danger { ty::UI_MEDIUM } else { ty::UI }).color(ink).a11y_hidden());
    if let Some(f) = fill {
        b = b.fill(f);
    }
    if !enabled {
        return b.disabled(true).layer_opacity(0.5);
    }
    // Remove grows into Cancel and Remove in place: the keys go with it to Cancel, so a Return
    // already on its way cancels rather than deletes.
    let focus = matches!(&action, Action::AskRemove(_)).then_some("cancel-remove");
    // Return presses it as Space does (round 18: the read-only step's "Not now" ignored Return).
    let on_return = action.clone();
    k.interactive(b)
        .on_key(move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift);
            if plain && ev.key == rune::Key::Enter && !tx.key_repeat() {
                // Letters just typed on this control: this Return ends the word, as the first
                // Space does; the next one presses (style.md "Keys not acted on" 8).
                if burst::<S>(false)(s, ev, tx) {
                    return true;
                }
                s.account(on_return.clone(), tx);
                if let Some(key) = focus {
                    tx.focus_when_shown(key, true);
                }
                return true;
            }
            false
        })
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            s.account(action.clone(), tx);
            if let Some(key) = focus {
                tx.focus_when_shown(key, true);
            }
        })
}

/// A quiet text button that isn't one of the form's actions.
fn quiet<S: Host>(k: &Kit, key: &str, label: &str, press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(30.0)
        .px(12.0)
        .center()
        .radius(8.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(text(label.to_owned()).font(ty::UI).color(i.muted).a11y_hidden());
    k.interactive(b).on_press_tx(move |s: &mut S, tx: &mut Tx| press(s, tx))
}

/// Where an account's mail stands, in a few words, and whether that's a problem: with the Mac it
/// comes through, where that isn't this one.
pub fn state_words(mail: &Mail, a: &Account, accounts: &Accounts) -> (String, bool) {
    use crate::servers::Through;
    let (words, problem) = state_here(mail, a, accounts);
    match accounts.through.get(&a.info.id) {
        _ if problem => (words, problem),
        Some(Through::AsOf(ms, mac)) => (crate::words::as_of(&mail.clock().list_date(*ms), mac), false),
        // In step, the Mac says more than the time.
        Some(Through::Mac(mac)) => (crate::words::through(if words.starts_with("Up to date at") { "Up to date" } else { &words }, mac), false),
        None => (words, false),
    }
}

fn state_here(mail: &Mail, a: &Account, accounts: &Accounts) -> (String, bool) {
    // Google refused the account's client (the engine names why): that, not only "sign in".
    if let Some(t) = &a.trouble
        && let Some(reason) = t.reason
        && let Some((words, _)) = crate::words::client_problem(reason)
    {
        return (words.to_owned(), true);
    }
    let id = &a.info.id;
    // A full disk stops every account's sync and changes (engine: DirectoryPage.disk_full);
    // that's the one thing to say, not "Syncing" or "Couldn't sync" (3W5).
    if mail.directory().disk_full && a.sync != SyncState::Removed {
        return ("Paused: the disk is full".to_owned(), true);
    }
    // The engine's word on a failing sync (Account.trouble), in the shared words
    // (`words::trouble`): before a failed Sync now's fault, which says less.
    if let Some(t) = &a.trouble {
        return (crate::words::trouble(t, mail.clock(), crate::words::server_of(a)), crate::words::trouble_acts(t));
    }
    if let Some((_, f)) = accounts.failed.iter().find(|(x, _)| x == id) {
        // Red only for what the person must act on; a failed Sync now that can simply be tried
        // again is a state, in the quiet tone.
        let act = matches!(f, Fault::AuthRequired | Fault::Credentials | Fault::Certificate);
        return (if *f == Fault::Invalid { "Couldn't sync. Check this account's server settings.".to_owned() } else { format!("Couldn't sync. {}", sentence(*f)) }, act);
    }
    let progress = mail.directory().progress(id);
    // Changes still reaching the server, in the engine's own count (Account.pending_changes,
    // round 6; batched to Gmail now), gone when done (5W7). Not while offline: that line says it.
    let offline = a.prefetch.path == inbox_api::NetworkPath::Offline;
    if a.trouble.is_none() && !offline && matches!(a.sync, SyncState::Idle | SyncState::Syncing { .. }) && a.pending_changes > 1 {
        let to = if a.info.kind == "google" { "Gmail" } else { "the server" };
        return (crate::words::fill(&crate::words::plural_grouped(a.pending_changes, "Sending {n} change to {to}", "Sending {n} changes to {to}"), &[("to", to)]), false);
    }
    // Older mail waits for a better network (metered, Low Data Mode); new mail still comes.
    if let Some(reason) = a.inventory.paused
        && a.backfill != BackfillState::Complete
        && matches!(a.sync, SyncState::Idle | SyncState::Syncing { .. })
    {
        return (crate::words::backfill_paused(reason).to_owned(), false);
    }
    match &a.sync {
        // The newest mail is in; the rest of the mailbox is still on its way.
        // A check this run, or (from launch) a check since older mail started downloading.
        // How much is here, in the engine's numbers, while the rest downloads.
        SyncState::Syncing { .. } if progress.checked_ms.is_some() || (a.backfill == BackfillState::Partial && a.last_checked_ms.is_some()) => (crate::words::older_mail(crate::mail::dir::eta_secs(a, &progress, now_ms()), crate::mail::dir::downloaded(a).as_deref()), false),
        SyncState::Syncing { .. } if crate::mail::dir::downloaded(a).is_some() => (format!("Syncing · {}", crate::mail::dir::downloaded(a).unwrap_or_default()), false),
        SyncState::Syncing { .. } if progress.added == 1 => ("Syncing, 1 message so far".to_owned(), false),
        SyncState::Syncing { .. } if progress.added > 0 => (format!("Syncing, {} messages so far", progress.added), false),
        SyncState::Syncing { .. } => ("Syncing".to_owned(), false),
        SyncState::Retry { cause: Fault::RateLimited(_), .. } => ("The server asked Crypt to slow down".to_owned(), false),
        // The system says there's no network: offline, without waiting for a sync to fail.
        SyncState::Idle | SyncState::Retry { cause: Fault::Offline, .. } if a.prefetch.path == inbox_api::NetworkPath::Offline || matches!(a.sync, SyncState::Retry { .. }) => match a.pending_changes {
            0 => ("Offline".to_owned(), false),
            n => (crate::words::plural_grouped(n, "Offline · {n} change waiting", "Offline · {n} changes waiting"), false),
        },
        SyncState::Retry { cause: Fault::AuthRequired | Fault::Credentials, .. } => ("Needs to be signed in again".to_owned(), true),
        SyncState::Retry { cause: Fault::Certificate, .. } => ("The server's certificate isn't trusted".to_owned(), true),
        // The sidebar's word, the same here (111); the time comes with the engine's trouble.
        SyncState::Retry { .. } => ("Not syncing".to_owned(), false),
        SyncState::Removed => ("Removing".to_owned(), false),
        SyncState::SignInNeeded => ("Needs to be signed in again".to_owned(), true),
        SyncState::Idle if crate::mail::dir::downloaded(a).is_some() => (crate::words::older_mail(crate::mail::dir::eta_secs(a, &progress, now_ms()), crate::mail::dir::downloaded(a).as_deref()), false),
        SyncState::Idle => match a.last_synced_ms.or(progress.synced_ms) {
            // A sync kept from an earlier day says which day.
            Some(ms) if mail.clock().start_of_day(ms) == mail.clock().start_of_day(now_ms()) => (format!("Up to date at {}", mail.clock().time(ms)), false),
            Some(ms) => (format!("Last synced {}", mail.clock().full_date(ms)), false),
            None => ("Up to date".to_owned(), false),
        },
    }
}

/// How wide an account row's words can be in a Settings sheet `sheet_w` wide: the sheet less
/// its border, the list's and the row's insets, the mark, the gaps and the widest its two
/// buttons get, so the row's lines don't change with the button's label.
fn words_width(sheet_w: f32) -> f32 {
    // A phone's buttons are on a line of their own, under the words.
    if theme::frame::phone() {
        return sheet_w - 2.0 - 24.0 - 24.0 - 28.0 - 12.0;
    }
    let button = |label: &str, style| rune::text::measure(label, &[], style, None).0 + 24.0;
    let first = button("Check for new mail", ty::UI).max(button("Checking…", ty::UI)).max(button("Sign in again", ty::UI_MEDIUM));
    sheet_w - 2.0 - 24.0 - 24.0 - 28.0 - 24.0 - first - 2.0 - button("Remove", ty::UI)
}

/// A client Google stopped accepting, and another to choose.
fn choose_client(a: &Account, accounts: &Accounts) -> bool {
    a.sync == SyncState::SignInNeeded && a.info.kind == "google" && accounts.clients.list.len() > 1
}

/// One account: mark, name and kind, address and state, then Sync now and Remove.
/// "under": its buttons are on a line of their own below.
fn account_row<S: Host>(k: &Kit, mail: &Mail, a: &Account, accounts: &Accounts, words_w: f32, under: bool) -> El {
    let i = theme::ink(k.dark);
    let id = a.info.id.clone();
    let confirming = accounts.confirm.as_deref() == Some(id.as_str());
    let busy = accounts.busy.contains(&id);
    let removing = accounts.removing.contains(&id);
    let read_only = Rights::of(a).read_only();
    // Change unticked on Google's page (ConnectedReadOnly): said once below, quietly, with the
    // way to allow it; not a badge as well.
    let unticked = Rights::of(a).upgrade;
    // A Microsoft account this app added says so (the engine calls it IMAP).
    let microsoft = accounts.ms_accounts.iter().any(|(x, _)| *x == a.info.id);
    let mut kind = if microsoft { "Microsoft".to_owned() } else { kind_name(&a.info.kind).to_owned() };
    // An IMAP or Microsoft account says it below, with the way to allow changes.
    if read_only && !unticked && (a.info.kind == "google" || a.info.kind == "synthetic") {
        kind.push_str("  ·  Read-only");
    }
    // Named by its address: the address isn't said twice.
    let address = a.info.address.clone().unwrap_or_else(|| a.info.owner.clone());
    let address = if address.eq_ignore_ascii_case(&a.info.name) { String::new() } else { address };
    let (state, problem) = state_words(mail, a, accounts);
    // Which client it signs in with, only when there's more than one to tell apart.
    // Its client, when there's more than one: "Google · via Beta", else "via Beta" alone, else
    // not at all; never cut to "via …" (it would say nothing).
    let mut via = false;
    if a.info.kind == "google"
        && accounts.clients.list.len() > 1
        && let Some(c) = accounts.clients.client_of(a)
    {
        // "Google" always, as every account says it (114); its client after it only when the
        // name fits whole.
        let room = words_w - 80.0;
        let full = crate::words::fill("{kind}  ·  via {name}", &[("kind", &kind), ("name", &c.name)]);
        if rune::text::measure(&full, &[], ty::META, None).0 <= room {
            kind = full;
            via = true;
        }
    }
    let name_font = weight(ty::CONTROL, 520.0);
    // Naming its client, the kind keeps its room and the name (an address) gives way: a client
    // cut to "via …" says nothing.
    let kind_w = rune::text::measure(&kind, &[], ty::META, None).0.ceil();
    let name_room = if via { (words_w - kind_w - 8.0).max(80.0) } else { words_w - 72.0 };
    let name_w = rune::text::measure(&a.info.name, &[], name_font, None).0;
    let state_text = |s: String| text(s).key("state").font(ty::META).color(if problem { k.c.danger.fg } else { i.muted });
    let mut third = None;
    let second = if confirming {
        // What goes and what stays, before it happens.
        text(if accounts.confirm_writing { concat!("Removes its mail, drafts, the message you're writing and sign-in from ", mac!(), ". Nothing changes on the server.") } else { concat!("Removes its mail, drafts and sign-in from ", mac!(), ". Nothing changes on the server.") }).font(ty::META).color(i.muted).wrap().max_lines(4).w(words_w)
    } else if address.is_empty() {
        state_text(state).wrap().w(words_w)
    } else {
        let lead = format!("{address}  ·  ");
        if rune::text::measure(&format!("{lead}{state}"), &[], ty::META, None).0 <= words_w {
            row().gap(0.0).center_y().child(text(lead).key("address").font(ty::META).color(i.muted)).child(state_text(state))
        } else {
            third = Some(state_text(state).wrap());
            text(address).key("address").font(ty::META).color(i.muted).truncate()
        }
    };
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                // The name gives way only after the kind has. Pressing it renames the account in
                // place: Enter keeps the new name, Escape the old one.
                .child(match &accounts.renaming {
                    Some((who, edit)) if *who == id => rune::text_input(edit, name_font)
                        .key("rename-field")
                        .single_line()
                        // 28 pt tall, like the name it replaces, so the field's bounds take a press.
                        .py(((28.0 - name_font.line_height) / 2.0).max(0.0).floor())
                        .w(name_w.max(160.0).min(words_w - 72.0))
                        .color(i.text)
                        .caret(i.text, k.selection())
                        .label(format!("Name for {}", a.info.name))
                        .on_edit(|s: &mut S| s.rename_edit())
                        .on_input_key(|s: &mut S, key: &rune::KeyEvent, tx: &mut Tx| match key.key {
                            rune::Key::Enter => {
                                s.account(Action::Rename, tx);
                                true
                            }
                            rune::Key::Escape => {
                                s.account(Action::CancelRename, tx);
                                true
                            }
                            _ => false,
                        }),
                    _ => {
                        let who = id.clone();
                        k.interactive(
                            row()
                                .key("account-name")
                                .role("button")
                                .label(format!("Rename {}", a.info.name))
                                .help("Rename".to_owned())
                                .radius(6.0)
                                .h(28.0)
                                .px(4.0)
                                .ml(-4.0)
                                .center_y()
                                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
                                // By keys too (4R2): Return or Space starts the rename.
                                .focusable(true)
                                .focus_ring(2.0, 1.0, i.accent)
                                .shrink()
                                .min_w(name_w.min(name_room).max(0.0))
                                .child(text(a.info.name.clone()).font(name_font).color(i.text).truncate().shrink().a11y_hidden())
                                // Return renames too, as Space does (4R2).
                                .on_key({
                                    let who = who.clone();
                                    move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
                                        let go = ev.key == rune::Key::Enter && !ev.mods.cmd && !tx.key_repeat();
                                        // Letters just typed on it: this Return ends the word; the next renames.
                                        if go && !burst::<S>(false)(s, ev, tx) {
                                            s.account(Action::StartRename(who.clone()), tx);
                                        }
                                        go
                                    }
                                })
                                .on_press_tx(move |s: &mut S, tx: &mut Tx| s.account(Action::StartRename(who.clone()), tx)),
                        )
                    }
                })
                .child(if via { text(kind).font(ty::META).color(i.faint).truncate().min_w(kind_w.min(words_w - 80.0)) } else { text(kind).font(ty::META).color(i.faint).truncate().shrink() }),
        )
        .child(second)
        .children(third)
        // An IMAP or Microsoft account Inbox can't change yet: said once, with Allow changes.
        .children((read_only && a.info.kind != "google" && a.info.kind != "synthetic" && !confirming).then(|| {
            row()
                .key("read-only-line")
                .w_full()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(text(crate::words::READ_ONLY).font(ty::META).color(i.muted).wrap().shrink())
                .child(button::<S>(k, "allow-changes", crate::words::ALLOW_CHANGES, false, false, !accounts.form.busy(), Action::AllowNow(id.clone())).ml(-12.0))
        }))
        .children((unticked && !confirming).then(|| {
            row()
                .key("read-only-line")
                .w_full()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(text(crate::words::READ_ONLY).font(ty::META).color(i.muted).wrap().shrink())
                // Its words in line with the sentence's (the button's own 12 pt inset taken back).
                .child(button::<S>(k, "allow-changes", crate::words::ALLOW_CHANGES, false, false, !accounts.form.busy(), Action::AllowNow(id.clone())).ml(-12.0))
        }))
        // Another Mac fetches it and this one has no sign-in: offered once, quietly.
        .children(accounts.sign_in_too.get(&id).filter(|_| !confirming).map(|mac| {
            let (a, b) = (id.clone(), id.clone());
            row()
                .key("sign-in-too")
                .w_full()
                .gap(2.0)
                .center_y()
                .flex_wrap()
                .child(text(crate::words::fill(crate::words::SIGN_IN_TOO, &[("mac", mac)])).font(ty::META).color(i.muted).wrap().w_full())
                .child(quiet::<S>(k, "sign-in-here", crate::words::SIGN_IN, move |s, tx| s.servers_act(crate::servers::Act::SignIn(a.clone()), tx)).ml(-12.0))
                .child(quiet::<S>(k, "sign-in-not-now", crate::words::NOT_NOW, move |s, tx| s.servers_act(crate::servers::Act::NotNow(b.clone()), tx)))
        }))
        // Its configuration-file client couldn't be taken over without macOS asking (the
        // engine's client_adoption, keychainWouldAsk): Try again lets it ask.
        .children(a.client_adoption.as_ref().filter(|c| !c.trying && c.reason.as_deref() == Some("keychainWouldAsk") && !confirming).map(|_| {
            let waiting = accounts.adopting.contains(&id);
            let words = if accounts.adopt_failed.as_deref() == Some(id.as_str()) { crate::words::ADOPT_STILL } else { crate::words::ADOPT_WOULD_ASK };
            row()
                .key("adopt-line")
                .w_full()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(text(words).font(ty::META).color(i.muted).wrap().shrink().role("status"))
                .child(button::<S>(k, "adopt-now", if waiting { "Trying…" } else { "Try again" }, false, false, !waiting, Action::AdoptNow(id.clone())).ml(-12.0))
        }))
        // Sending needs the same permission: no advice about a test message meanwhile.
        .children(if unticked || confirming { None } else { sending_line(k, mail, a) });
    let held = accounts.held_remove.as_ref().is_some_and(|(x, _)| *x == id);
    let actions = if held {
        row()
            .key("held-remove")
            .gap(8.0)
            .center_y()
            .child(text("Removing in a moment").font(ty::META).color(i.muted).role("status"))
            .child(button::<S>(k, "undo-remove", "Undo", true, false, true, Action::UndoRemove))
    } else if confirming {
        row()
            .key("confirm")
            .gap(6.0)
            .center_y()
            .motion(theme::motion::STANDARD)
            .child(button::<S>(k, "cancel-remove", "Cancel", false, false, true, Action::CancelRemove))
            .child(button::<S>(k, "confirm-remove", "Remove", false, true, true, Action::Remove(id.clone())).label(format!("Remove {}", a.info.name)))
    } else {
        // A Google account checks for new mail even while older mail downloads; others wait.
        let checking = busy;
        let syncing = busy || removing || (matches!(a.sync, SyncState::Syncing { .. }) && a.info.kind != "google");
        // An account whose sign-in lapsed signs in again where Sync now was.
        let first = if (a.sync == SyncState::SignInNeeded && a.info.kind == "google") || (sign_in_refused(a) && a.info.kind != "google" && a.info.kind != "synthetic" && !microsoft) {
            button::<S>(k, "sign-in-again", "Sign in again", true, false, !accounts.form.busy(), Action::SignInAgain(a.info.name.clone()))
        } else {
            button::<S>(k, "sync-now", if checking { "Checking…" } else { "Check for new mail" }, false, false, !syncing && a.info.kind != "synthetic", Action::Sync(id.clone()))
        };
        // A client Google stopped accepting: another one, where there is one to choose.
        let choose = choose_client(a, accounts).then(|| button::<S>(k, "choose-client", "Choose another client", false, false, !accounts.form.busy(), Action::ChooseClientFor(a.info.name.clone())));
        row().key("account-actions").gap(2.0).center_y().motion(theme::motion::STANDARD).child(first).children(choose).child(button::<S>(k, "remove", "Remove", false, false, !removing, Action::AskRemove(id.clone())).label(format!("Remove {}", a.info.name)))
    };
    let mut r = row()
        .key(format!("account-{id}"))
        .role("group")
        .label(format!("{}{}", a.info.name, if read_only { ", read-only" } else { "" }))
        .w_full()
        .min_h(60.0)
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        // The mark and the buttons by the name, however many lines follow it.
        .items_start()
        .radius(10.0)
        .motion(theme::motion::STANDARD)
        .child(account_mark(k, a, 28.0));
    r = if under || theme::frame::phone() { r.child(words.child(row().w_full().ml(-12.0).flex_wrap().child(actions))) } else { r.child(words).child(actions) };
    if confirming {
        // A destructive step tints the whole row a dim red; full red is the button's alone.
        r = r.fill(k.alpha(k.c.danger.icon, if k.dark { 0.14 } else { 0.08 }));
    }
    r
}

/// Settings' Accounts part.
pub fn section<S: Host>(k: &Kit, mail: &Mail, accounts: &Accounts, sheet_w: f32) -> El {
    let i = theme::ink(k.dark);
    let dir = mail.directory();
    let add = button::<S>(k, "add-account", "Add account", true, false, true, Action::Open);
    let mut body = col().key("accounts-section").w_full().on_key(burst::<S>(false));
    if dir.demo() {
        body = body.child(
            row()
                .key("demo-line")
                .w_full()
                .h(48.0)
                .px(24.0)
                .gap(16.0)
                .center_y()
                .justify_between()
                .child(text("The mail here is a demo.").font(ty::CONTROL).color(i.muted).truncate().shrink())
                .child(add),
        );
        return body;
    }
    // The disk is full: one quiet line over the accounts, nothing modal.
    if dir.disk_full {
        body = body.child(row().key("disk-full").w_full().px(24.0).pt(10.0).pb(4.0).child(text(crate::parts::sidebar::DISK_FULL).font(ty::UI).color(i.muted).wrap().w_full()).role("status"));
    }
    let mut list = col().key("account-list").w_full().px(12.0).gap(2.0);
    let words_w = words_width(sheet_w);
    for a in &dir.accounts {
        // Three buttons leave its words no room beside them: they go under, as on a phone.
        let under = choose_client(a, accounts) && accounts.confirm.as_deref() != Some(a.info.id.as_str());
        list = list.child(account_row::<S>(k, mail, a, accounts, if under { sheet_w - 2.0 - 24.0 - 24.0 - 28.0 - 12.0 } else { words_w }, under));
    }
    body = body.child(list);
    if let Some(block) = clients_block::<S>(k, mail, accounts, words_w) {
        body = body.child(block);
    }
    body.child(
        row()
            .key("accounts-foot")
            .w_full()
            .h(48.0)
            .px(24.0)
            .gap(8.0)
            .center_y()
            .justify_between()
            .child(el().grow(1.0))
            .child(button::<S>(k, "add-client", "Add Google client", false, false, true, Action::AddClient))
            .child(add),
    )
}

/// The Google clients, under the accounts: each by name, its ID's start and the accounts that
/// sign in with it; Rename, and Remove (refused while an account uses it, saying which).
fn clients_block<S: Host>(k: &Kit, mail: &Mail, accounts: &Accounts, words_w: f32) -> Option<El> {
    let i = theme::ink(k.dark);
    let c = &accounts.clients;
    // Microsoft accounts still here, by their registration (one row per registration).
    let mut ms: Vec<(String, Vec<String>)> = Vec::new();
    for (id, app) in &accounts.ms_accounts {
        let Some(a) = mail.directory().account(id) else { continue };
        let name = a.info.name.clone();
        match ms.iter_mut().find(|(x, _)| x == app) {
            Some((_, users)) => users.push(name),
            None => ms.push((app.clone(), vec![name])),
        }
    }
    // The client this build carries, only once an account signs in with it.
    let google: Vec<&crate::clients::GoogleClient> = c.list.iter().filter(|x| !x.built_in || !x.accounts.is_empty()).collect();
    if google.is_empty() && ms.is_empty() {
        return None;
    }
    // Accounts by name (as the engine lists them), shown by address.
    let label_of = |name: &str| mail.directory().accounts.iter().find(|a| a.info.name == name).and_then(|a| a.info.address.clone()).unwrap_or_else(|| name.to_owned());
    // One list of the ways the person's accounts sign in: Google clients and Microsoft app
    // registrations alike (round 17).
    let mut block = col().key("client-rows").w_full().px(12.0).pt(8.0).gap(2.0).child(row().key("clients-head").w_full().px(12.0).pb(2.0).child(text(match (google.is_empty(), ms.is_empty()) { (false, true) => "Google clients", (true, false) => "Microsoft app registrations", _ => "Google clients and Microsoft app registrations" }).font(weight(ty::META, 560.0)).color(i.muted).role("heading")));
    for (app, users) in &ms {
        let using: Vec<String> = users.iter().map(|a| label_of(a)).collect();
        let used = crate::words::fill("Used by {accounts}", &[("accounts", &using.join(", "))]);
        let short = format!("{}…", app.chars().take(8).collect::<String>());
        // Inbox's own registration (personal accounts) has no ID of the person's to show.
        let title = if app.is_empty() { "Crypt's Microsoft app registration".to_owned() } else { crate::words::fill("Microsoft app registration {id}", &[("id", &short)]) };
        let words = col().key("client-words").grow(1.0).min_w(0.0).gap(2.0).child(text(title).key("client-name").font(weight(ty::CONTROL, 520.0)).color(i.text).truncate()).child(text(used).key("client-facts").font(ty::META).color(i.muted).wrap().w_full());
        let copied = accounts.copied.as_deref() == Some(app.as_str());
        block = block.child(
            row()
                .key(format!("ms-client-{app}"))
                .w_full()
                .min_h(52.0)
                .px(12.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .child(words)
                .children((!app.is_empty()).then(|| button::<S>(k, &format!("copy-ms-{app}"), if copied { "Copied" } else { "Copy ID" }, false, false, true, Action::CopyLink(app.clone())))),
        );
    }
    for x in google {
        let using: Vec<String> = x.accounts.iter().map(|a| label_of(a)).collect();
        let used = if using.is_empty() { "Not used".to_owned() } else { crate::words::fill("Used by {accounts}", &[("accounts", &using.join(", "))]) };
        let name_font = weight(ty::CONTROL, 520.0);
        let name: El = match &accounts.client_renaming {
            Some((who, edit)) if *who == x.id => rune::text_input(edit, name_font)
                .key("client-rename-field")
                .single_line()
                .w(240.0f32.min(words_w))
                .color(i.text)
                .caret(i.text, k.selection())
                .label(crate::words::fill("Name for {name}", &[("name", &x.name)]))
                .on_edit(|s: &mut S| s.client_rename_edit())
                .on_input_key(|s: &mut S, key: &rune::KeyEvent, tx: &mut Tx| match key.key {
                    rune::Key::Enter => {
                        s.account(Action::ClientRename, tx);
                        true
                    }
                    rune::Key::Escape => {
                        s.account(Action::CancelClientRename, tx);
                        true
                    }
                    _ => false,
                }),
            _ => text(x.name.clone()).key("client-name").font(name_font).color(i.text).truncate(),
        };
        // Its name and who uses it, whole (114: not an ID fragment cut mid-word).
        let words = col().key("client-words").grow(1.0).min_w(0.0).gap(2.0).child(name).child(text(used).key("client-facts").font(ty::META).color(i.muted).wrap().w_full());
        let mut r = row().key(format!("client-{}", x.id)).w_full().min_h(52.0).px(12.0).py(6.0).gap(8.0).center_y().child(words);
        // Copy ID, Rename and Remove behind one More (six buttons in a block for two clients).
        let open = accounts.client_more.as_deref() == Some(x.id.as_str());
        if open {
            let mut acts = row().key("client-actions").gap(2.0).center_y();
            if c.whole_id(&x.id).is_some() {
                let copied = accounts.copied.as_deref() == Some(x.id.as_str());
                acts = acts.child(button::<S>(k, &format!("copy-client-{}", x.id), if copied { "Copied" } else { "Copy ID" }, false, false, true, Action::CopyClientId(x.id.clone())));
            }
            if !x.legacy && !x.built_in {
                acts = acts.child(button::<S>(k, &format!("rename-client-{}", x.id), "Rename", false, false, true, Action::StartClientRename(x.id.clone()))).child(button::<S>(k, &format!("remove-client-{}", x.id), "Remove", false, false, true, Action::RemoveClient(x.id.clone())));
            }
            r = r.child(acts);
        } else if c.whole_id(&x.id).is_some() || !(x.legacy || x.built_in) {
            r = r.child(button::<S>(k, &format!("more-client-{}", x.id), "More", false, false, true, Action::ClientMore(x.id.clone())).label(crate::words::fill("More for {name}", &[("name", &x.name)])));
        }
        block = block.child(r);
        if let Some((who, typed)) = &accounts.client_kept
            && *who == x.id
        {
            let words = crate::words::fill("This client was already here, so “{typed}” wasn't added.", &[("typed", typed)]);
            // On the row's own text edge (its 12 pt inset).
            block = block.child(row().key("client-kept").w_full().px(12.0).pb(6.0).child(text(words).font(ty::UI).color(i.muted).wrap().w_full().role("status")));
        }
        if let (Some((who, _)), Some(why)) = (&accounts.client_renaming, accounts.client_rename_problem)
            && *who == x.id
        {
            block = block.child(row().key("client-rename-problem").w_full().px(12.0).pb(6.0).child(text(why).font(ty::UI).color(k.c.danger.fg).wrap().w_full().role("status")));
        }
        if let Some((who, names)) = &accounts.client_refused
            && *who == x.id
        {
            let words = if names.len() == 1 {
                crate::words::fill("{account} signs in with “{name}”. Remove that account first.", &[("account", &names[0]), ("name", &x.name)])
            } else {
                crate::words::fill("{accounts} sign in with “{name}”. Remove those accounts first.", &[("accounts", &names.join(", ")), ("name", &x.name)])
            };
            block = block.child(row().key("client-refused").w_full().px(24.0).pb(6.0).child(text(words).font(ty::UI).color(k.c.danger.fg).wrap().w_full().role("status")));
        }
    }
    Some(block)
}

/// Whether this account sends: nothing while it does (sending switches on by itself, the send
/// check run by the engine), else one quiet line: why its check didn't pass, or what it lacks.
fn sending_line(k: &Kit, mail: &Mail, a: &Account) -> Option<El> {
    let i = theme::ink(k.dark);
    if a.info.kind == "synthetic" {
        return None;
    }
    let line = |words: String, ink: Color| text(words).key("sending").font(ty::META).color(ink).wrap().grow(1.0).shrink().min_w(0.0);
    if a.send_check_failed.is_some() {
        return Some(row().key("sending").w_full().pt(2.0).role("status").child(line(mail.cant_send(a), k.c.danger.fg)));
    }
    if crate::compose::can_account(a) == crate::compose::Can::Yes {
        return None;
    }
    Some(row().key("sending").w_full().pt(2.0).child(line(mail.cant_send(a), i.faint)))
}

fn label_row(k: &Kit, key: &str, label: &str, control: El) -> El {
    let i = theme::ink(k.dark);
    row()
        .key(key.to_owned())
        .w_full()
        .h(44.0)
        .px(24.0)
        .gap(16.0)
        .center_y()
        // The control carries the name (said once: "Email address, text field"; appearance 77).
        // One width for the labels, so the fields line up.
        .child(text(label.to_owned()).font(ty::CONTROL).color(i.text).w(LABEL_W).min_w(LABEL_W).a11y_hidden())
        .child(row().grow(1.0).min_w(0.0).child(control.grow(1.0)))
}

/// The field a form problem names, so it's the one marked.
fn names(status: Status) -> Option<Field> {
    match status {
        Status::Incomplete(field, _) => Some(field),
        Status::Failed(Fault::AuthRequired) => Some(Field::Password),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn field<S: Host>(k: &Kit, form: &Form, key: &str, label: &str, edit: &TextEdit, which: Field, placeholder: &str, secure: bool, submit: Action) -> El {
    let mut input = TextInput::new(edit)
        .placeholder(placeholder)
        .label(label)
        .width(None)
        .invalid(names(form.status) == Some(which))
        .disabled(form.busy())
        .on_edit(move |s: &mut S| s.form_edit(which))
        .on_change(move |s: &mut S, tx: &mut Tx| s.account(Action::Edited(which), tx))
        .on_submit(move |s: &mut S, tx: &mut Tx| s.account(submit.clone(), tx));
    if secure {
        input = input.secure();
    }
    // The field gives way on a narrow sheet rather than running past its edge.
    let row_ = label_row(k, key, label, input.build(k).key(format!("account-field-{key}")).shrink().min_w(140.0));
    // What's wrong with this field, said under it rather than at the form's foot.
    match form.status {
        Status::Incomplete(f, why) if f == which => {
            col().w_full().child(row_).child(row().key(format!("{key}-problem")).w_full().px(24.0).pb(6.0).child(text(why.to_owned()).font(ty::UI).color(k.c.danger.fg).pl(LABEL_W + 16.0).wrap().w_full().role("status")))
        }
        _ => row_,
    }
}

/// The server settings, as one quiet line: what the form will connect to, and a way to change
/// it. Filled in from the address, so most people never open it.
fn server_line<S: Host>(k: &Kit, f: &Form, open: bool) -> El {
    let i = theme::ink(k.dark);
    let server = f.server.text.trim();
    // What it will connect to, once there's a server; nothing (not the line's own name again)
    // before that.
    // With no server yet (not found, offline) the line names itself rather than being a lone
    // chevron.
    let summary = if server.is_empty() { "Server settings".to_owned() } else { format!("{server} · {} · {}", f.port.text.trim(), f.security.name()) };
    let b = row()
        .key("server-settings")
        .role("button")
        .label("Server settings")
        .expanded(open)
        .h(44.0)
        .w_full()
        .px(8.0)
        .radius(8.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .cursor(rune::Cursor::Pointer)
        // The server it will use, quietly, with a chevron: most people never open it.
        .child(row().gap(6.0).center_y().shrink().min_w(0.0).child(text(summary).font(ty::UI).color(i.muted).truncate().shrink().min_w(0.0)).child(rune::icon(if open { &crate::icons::CHEVRON_DOWN } else { &crate::icons::CHEVRON_RIGHT }, 12.0).color(i.muted).a11y_hidden()))
        .on_press_tx(|s: &mut S, tx: &mut Tx| s.account(Action::ToggleServer, tx));
    // Its ring sits inside the sheet's edges: the wrapper's 16 pt margin and the button's 8 pt
    // inset put the words 24 pt from the edge, where the fields' are.
    row().w_full().px(16.0).child(k.interactive(b))
}

/// What the form says about its test, add or sign-in, in one sentence.
fn status_words(form: &Form, google_ready: bool, late: bool) -> Option<(String, bool)> {
    Some(match form.status {
        Status::Editing if form.kind == Kind::Google && form.step == crate::accounts::Step::Google && !google_ready => (NO_GOOGLE.to_owned(), false),
        // Inbox closed while this address's sign-in waited on the browser (7N5).
        Status::Editing if form.step == crate::accounts::Step::Address && let Some(a) = form.interrupted.as_deref().filter(|a| a.eq_ignore_ascii_case(form.address.text.trim())) => (crate::words::fill("Crypt closed before signing in as {address} finished. Continue to sign in again.", &[("address", a)]), false),
        // What the engine's Discover had to say (couldn't find the server, offline, Bridge).
        Status::Editing => return form.discovery.as_ref().and_then(|d| d.note.clone()).filter(|_| form.step == crate::accounts::Step::Password).map(|n| (n, false)),
        Status::Looking => (format!("Looking up {}…", form.address.text.trim().rsplit('@').next().unwrap_or("the address")), false),
        Status::Testing if form.reauth.is_some() => ("Checking…".to_owned(), false),
        Status::Testing => (format!("Checking with {}…", form.host()), false),
        Status::Tested => ("Connected. The account is ready to add.".to_owned(), false),
        Status::Adding => ("Adding your mail…".to_owned(), false),
        Status::Opening => ("Opening your browser…".to_owned(), false),
        // Nothing back for a while: the page may be closed, or Google may have shown an error
        // (an organisation that blocks the app never sends the person back).
        // Thirty seconds and nothing back: the two likely causes, in one sentence beside Cancel and
        // Open again (a provider's own error page never sends the browser back).
        Status::Browser if late => (crate::words::fill("Not back yet? The page may have been closed, or {provider} showed an error on it. Open it again, or cancel.", &[("provider", if form.kind == Kind::Microsoft { "Microsoft" } else { "Google" })]), false),
        Status::Browser => ("Finish signing in in your browser.".to_owned(), false),
        Status::Paste => return None,
        Status::Finishing => ("Finishing sign-in…".to_owned(), false),
        // Said under the field it names.
        Status::Incomplete(..) => return None,
        // A client's problem is said in the step, above what it leads to.
        Status::Failed(Fault::Provider(p)) if crate::words::client_problem(p.reason).is_some() => return None,
        // Signing an account in again (or with another client) and Google answered for another
        // account, or not at all: the account it must be, by its address (7R5; the engine doesn't
        // say which account Google signed in as here).
        Status::Failed(Fault::AuthRequired) if form.kind == Kind::Google && form.reauth.is_some() && let Some(address) = form.reauth_address.as_deref() => {
            (crate::words::fill("The sign-in didn't go through. Sign in again as {address}, choosing it if Google's page asks which account.", &[("address", address)]), true)
        }
        Status::Failed(f) if form.kind == Kind::Google => (google_sentence(f, form.reauth.is_some()).to_owned(), true),
        // Microsoft's sign-in, said as Google's is (the same faults, the same words).
        // A Microsoft setup problem is said in the step with what it leads to (ms_fixes).
        Status::Failed(Fault::Provider(p)) if form.kind == Kind::Microsoft && crate::words::ms_problem(p.reason).is_some() => return None,
        Status::Failed(f) if form.kind == Kind::Microsoft => (google_sentence(f, false).replace("Google", "Microsoft"), true),
        Status::Failed(f) => (form_sentence(f, &form.host(), form.app_password().is_some()), true),
    })
}

/// A sign-in fault as the form says it.
fn google_sentence(f: Fault, again: bool) -> &'static str {
    match f {
        Fault::AuthRequired if again => "The sign-in didn't go through. Try again with the same Google account.",
        // Refused in the browser, or the wait ran out (the page closed, or Google stopped it).
        Fault::AuthRequired => "The sign-in didn't finish, so nothing was added. Sign in again; if Google said your organization blocks Crypt, ask whoever runs your account.",
        Fault::Offline => "Google can't be reached right now.",
        Fault::Full => "A sign-in is already waiting. Try again in a few minutes.",
        Fault::Invalid if again => "That Google account isn't this one.",
        // With the app's Google settings present (the form checks them first), the engine
        // refusing an add means Google signed in as an account that's already here (5W3).
        Fault::Invalid => "That Google account is already in Crypt. To add another, choose it in Google's page.",
        Fault::RateLimited(_) => "Google asked to wait a moment. Try again shortly.",
        // Refused in Google's page, or blocked by the person's organisation, as soon as the
        // engine reports it (5W2: it waited five minutes).
        // Nothing ticked in Google's page: nothing can be read (the engine's readDenied).
        Fault::Provider(p) if let Some((words, _)) = crate::words::client_problem(&p.reason) => words,
        Fault::Provider(p) if p.reason == "readDenied" => "Google's page was left with nothing allowed, so Crypt can't read this mail. Sign in again and allow it.",
        // An organisation's block (the engine's adminPolicy, round 7): theirs, not the
        // person's refusal (6R2).
        Fault::Provider(p) if p.reason == "adminPolicy" => "Your organization doesn't let Crypt use this Google account. Ask whoever runs your account.",
        Fault::Provider(p) if p.reason.contains("denied") || p.reason.contains("Denied") => "Crypt wasn't allowed on Google's page, so nothing was added. Sign in again to add it.",
        Fault::Provider(p) if p.reason.contains("policy") || p.reason.contains("Policy") || p.reason.contains("org") => "Your organization doesn't let Crypt use this Google account. Ask whoever runs your account.",
        other => sentence(other),
    }
}

/// A connection fault as the form says it, naming the server and the next step.
fn form_sentence(f: Fault, host: &str, app_password: bool) -> String {
    match f {
        Fault::Offline => format!("Couldn't reach {host}. Check the server, or try again."),
        Fault::AuthRequired if app_password => format!("{host} didn't accept that password. It needs an app password."),
        Fault::AuthRequired => format!("{host} didn't accept that password."),
        Fault::Certificate => format!("{host}'s certificate isn't trusted, so nothing was sent to it."),
        // The engine's noAnswer (round 4): it took the connection and then said nothing (2R3).
        Fault::Provider(p) if p.reason == "noAnswer" => format!("{host} took the connection but didn't answer. Try again, or check the server below."),
        Fault::ServerRefused => format!("{host} refused the connection. Check the server."),
        Fault::Invalid => "This account is already here, or a setting isn't valid.".to_owned(),
        other => sentence(other).to_owned(),
    }
}

/// The form's title: what it's adding, or which account it's signing in again.
pub fn form_title(accounts: &Accounts) -> String {
    if accounts.roles.is_some() {
        return "Which folder is which?".to_owned();
    }
    if matches!(accounts.granted, Some((_, Some(_)))) {
        return "Your mail is here".to_owned();
    }
    if accounts.first && accounts.form.reauth.is_none() && accounts.form.modify.is_none() {
        return "Add your mail".to_owned();
    }
    if accounts.form.modify.is_some() {
        return "Allow changes".to_owned();
    }
    match &accounts.form.reauth {
        Some(name) => format!("Sign in to {name} again"),
        None if Kind::ALL.len() > 1 => "Add an account".to_owned(),
        None => format!("Add an {} account", Kind::ALL[0].name()),
    }
}

/// The server turned the sign-in down, whether it's waiting for a new one or trying again.
pub fn sign_in_refused(a: &inbox_api::Account) -> bool {
    matches!(a.sync, SyncState::SignInNeeded | SyncState::Retry { cause: Fault::AuthRequired | Fault::Credentials, .. })
}

/// An account's trouble in one sentence, from the engine's Account.trouble: what's wrong, since
/// when, and when it tries again by itself (None: nothing wrong). The bool: only the person can
/// fix it (signing in again, a certificate).
pub fn trouble_words(mail: &Mail, a: &inbox_api::Account) -> Option<(String, bool)> {
    // Google stopped accepting the account's client (the engine names it): said, with what to do.
    if let Some(t) = &a.trouble
        && let Some(reason) = t.reason
        && let Some((words, _)) = crate::words::client_problem(reason).or_else(|| crate::words::ms_problem(reason).map(|(w, _)| (w, &[][..])))
    {
        return Some((words.to_owned(), true));
    }
    // Google ended the account's access (the engine's grantEnded): said, with Sign in again.
    if a.trouble.is_some_and(|t| t.reason == Some("grantEnded")) {
        return Some((crate::words::GRANT_ENDED.to_owned(), true));
    }
    // The words are the composing agent's one set (words::trouble), not a second wording.
    match a.trouble {
        Some(t) => Some((crate::words::fill("{trouble}.", &[("trouble", &crate::words::trouble(&t, mail.clock(), crate::words::server_of(a)))]), crate::words::trouble_acts(&t))),
        None if sign_in_refused(a) => Some(("Needs to be signed in again.".to_owned(), true)),
        None => None,
    }
}

/// After adding a Google account Google granted only reading: said once, with what won't work and
/// the one action that changes it. Nowhere else as a badge.
fn granted_step<S: Host>(k: &Kit, accounts: &Accounts, account: &str) -> El {
    let i = theme::ink(k.dark);
    if accounts.granted_imap {
        return writes_step::<S>(k, accounts, account);
    }
    let body = col()
        .key("granted-step")
        .w_full()
        .pt(10.0)
        .pb(14.0)
        .px(24.0)
        .gap(6.0)
        .child(text(crate::words::READ_ONLY).font(weight(ty::CONTROL, 560.0)).color(i.text).wrap().w_full())
        .child(
            text(if accounts.granted_imap {
                "Archiving, deleting and starring on this server stay with your other mail app for now. New mail keeps arriving here."
            } else {
                "Archiving, deleting, starring, labels and sending need Google's permission."
            })
            .font(ty::UI)
            .color(i.muted)
            .wrap()
            .w_full(),
        )
        .role("status");
    let buttons = if accounts.granted_imap {
        row().gap(6.0).center_y().child(button::<S>(k, "not-now", "Done", true, false, true, Action::NotNow))
    } else {
        row()
            .gap(6.0)
            .center_y()
            .child(button::<S>(k, "not-now", "Not now", false, false, true, Action::NotNow))
            .child(button::<S>(k, "allow-now", "Allow changes…", true, false, true, Action::AllowNow(account.to_owned())))
    };
    pinned(k, accounts, col().key("granted").w_full().child(body), buttons)
}

/// An IMAP or Microsoft account: letting Inbox change its mail on the server, in one step: what
/// will change, then Allow changes; where the server names no Archive or Trash folder, which of
/// its folders it is (the engine refuses rather than guess).
fn writes_step<S: Host>(k: &Kit, accounts: &Accounts, account: &str) -> El {
    let i = theme::ink(k.dark);
    let w = accounts.writes.as_ref().filter(|w| w.account == account);
    let busy = w.is_some_and(|w| w.request.is_some() || w.settling > 0);
    let need = w.and_then(|w| w.need);
    // Allowed: one line and Done.
    if w.is_some_and(|w| w.done) {
        let body = col().key("writes-step").w_full().pt(10.0).pb(14.0).px(24.0).gap(6.0).child(text(if w.is_some_and(|w| w.no_move) { crate::words::WRITES_NO_MOVE } else { crate::words::WRITES_ON }).font(weight(ty::CONTROL, 560.0)).color(i.text).wrap().w_full().role("status"));
        let buttons = row().gap(6.0).center_y().child(button::<S>(k, "writes-done", "Done", true, false, true, Action::NotNow));
        return pinned(k, accounts, col().key("granted").w_full().child(body), buttons);
    }
    let mut body = col()
        .key("writes-step")
        .w_full()
        .pt(10.0)
        .pb(14.0)
        .px(24.0)
        .gap(6.0)
        .child(text(crate::words::WRITES_ASK).font(weight(ty::CONTROL, 560.0)).color(i.text).wrap().w_full())
        .child(text(crate::words::WRITES_WHAT).font(ty::UI).color(i.muted).wrap().w_full());
    if let Some(need) = need {
        body = body.child(text(crate::words::writes_which(need)).key("writes-which").font(weight(ty::UI, 560.0)).color(i.text).wrap().w_full().pt(6.0).role("status"));
        let mut list = col().key("writes-folders").w_full().gap(2.0).ml(-12.0).items_start();
        for (owner, id, name) in &accounts.folders_of {
            if owner != account {
                continue;
            }
            list = list.child(button::<S>(k, &format!("writes-folder-{id}"), name, false, false, !busy, Action::WritesFolder(need, id.clone())));
        }
        if accounts.folders_of.iter().any(|(o, _, _)| o == account) {
            body = body.child(list);
        } else {
            body = body.child(text(crate::words::NO_FOLDER_TO_CHOOSE).font(ty::UI).color(i.muted).wrap().w_full());
        }
    }
    if let Some(why) = w.and_then(|w| w.failed.as_deref()) {
        body = body.child(text(why.to_owned()).font(ty::UI).color(k.c.danger.fg).wrap().w_full().role("status"));
    }
    let buttons = row()
        .gap(6.0)
        .center_y()
        .child(button::<S>(k, "not-now", "Not now", false, false, true, Action::NotNow))
        .children(need.is_none().then(|| button::<S>(k, "allow-writes", if busy { "Allowing…" } else { "Allow changes" }, true, false, !busy, Action::AllowWrites(account.to_owned()))));
    pinned(k, accounts, col().key("granted").w_full().child(body), buttons)
}

/// Google signed in as another account than the address typed (6W5): which, and what now.
fn other_step<S: Host>(k: &Kit, accounts: &Accounts, signed: &str, typed: &str) -> El {
    let i = theme::ink(k.dark);
    let body = col()
        .key("other-account")
        .w_full()
        .pt(4.0)
        .pb(14.0)
        .px(24.0)
        .gap(6.0)
        .child(text(crate::words::fill("You signed in as {signed}, not {typed}.", &[("signed", signed), ("typed", typed)])).font(weight(ty::CONTROL, 560.0)).color(i.text).wrap().w_full())
        .child(text(if accounts.other_reauth {
            crate::words::fill("Sign in again as {typed}, choosing it if Google's page asks which account.", &[("typed", typed)])
        } else if accounts.other_here {
            // Already here: nothing to keep (7R4).
            crate::words::fill("{signed} is already in Crypt. Sign in again as {typed}, choosing it on Google's page.", &[("signed", signed), ("typed", typed)])
        } else {
            crate::words::fill("Nothing is added yet. Keep {signed} instead, or sign in again as {typed}.", &[("signed", signed), ("typed", typed)])
        }).font(ty::UI).color(i.muted).wrap().w_full())
        .role("status");
    let mut buttons = row().gap(6.0).center_y();
    if !accounts.other_here && !accounts.other_reauth {
        buttons = buttons.child(button::<S>(k, "keep-other", "Keep", false, false, true, Action::KeepOther));
    }
    let buttons = buttons.child(button::<S>(k, "sign-in-again", "Sign in again", true, false, true, Action::SignInAgainForTyped));
    pinned(k, accounts, body, buttons)
}

/// A role's name in the step and in Settings.
fn role_label(role: &str) -> &'static str {
    match role {
        "sent" => "Sent",
        "drafts" => "Drafts",
        "archive" => "Archive",
        "trash" => "Trash",
        _ => "Spam",
    }
}

/// What doesn't work while a role has no folder, as a phrase.
fn without(role: &str) -> &'static str {
    match role {
        "sent" => "sent mail isn't filed in a Sent folder",
        "drafts" => "drafts aren't kept on the server",
        "archive" => "Archive isn't offered",
        "trash" => "Delete isn't offered",
        _ => "spam isn't set apart",
    }
}

/// One role's row: its name, then the folder as a menu of the account's folders and "None".
/// `pick` makes the action for a choice.
fn role_row<S: Host>(k: &Kit, key: String, role: &'static str, folders: &[(String, String)], current: Option<&str>, pick: impl Fn(Option<String>) -> Action + 'static) -> El {
    let i = theme::ink(k.dark);
    let shown = current.and_then(|c| folders.iter().find(|(id, _)| id == c)).map_or("None", |(_, n)| n.as_str()).to_owned();
    let items: Vec<(String, String)> = folders.to_vec();
    let anchor = key.clone();
    let pick = std::rc::Rc::new(pick);
    let b = row()
        .key(key.clone())
        .role("button")
        .label(format!("{}: {shown}", role_label(role)))
        .w_full()
        .min_w(120.0)
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .justify_between()
        .radius(8.0)
        .border(1.0, i.rule)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(text(shown).font(ty::CONTROL).color(if current.is_some() { i.text } else { i.muted }).truncate().shrink().min_w(0.0).a11y_hidden())
        .child(rune::icon(&crate::icons::CHEVRON_DOWN, 12.0).color(i.muted).a11y_hidden())
        .on_press_tx(move |_s: &mut S, tx: &mut Tx| {
            use rune::{PopupItem, PopupMenu};
            let mut menu = PopupMenu::new();
            for (id, name) in &items {
                menu = menu.item(PopupItem::new(id.as_str(), name.as_str()));
            }
            menu = menu.separator().item(PopupItem::new("-", "None"));
            let pick = pick.clone();
            tx.popup_menu(menu, anchor.as_str(), move |s: &mut S, picked, tx| {
                if let Some(p) = picked {
                    let mailbox = (p != "-").then(|| p.to_string());
                    s.account((pick)(mailbox), tx);
                }
            });
        });
    label_row(k, &format!("role-{role}"), role_label(role), k.interactive(b))
}

/// After adding an IMAP account whose server doesn't name its Sent, Drafts, Archive, Trash or
/// Junk folder: which is which, pre-filled from the engine's suggestions. Skipping is fine; the
/// line under the rows says what won't work while a role has no folder.
fn roles_step<S: Host>(k: &Kit, accounts: &Accounts, step: &crate::accounts::RolesStep) -> El {
    let i = theme::ink(k.dark);
    let mut body = col().key("roles-step").w_full().pt(4.0).pb(8.0);
    if step.account.is_none() {
        body = body.child(row().key("roles-wait").w_full().h(48.0).px(24.0).center_y().child(text("Looking at the account's folders…").font(ty::CONTROL).color(i.muted)).role("status"));
        let buttons = row().gap(6.0).center_y().child(button::<S>(k, "roles-skip", "Skip", false, false, true, Action::RolesSkip));
        return pinned(k, accounts, body, buttons);
    }
    body = body.child(row().key("roles-why").w_full().px(24.0).pt(6.0).pb(10.0).child(text(if step.picks.iter().any(|p| p.2) { "This server doesn't name all of these folders. Choose the rest here, or later in Settings." } else { "This server doesn't say which folders hold sent mail, drafts and the rest. Choose them here, or later in Settings." }).font(ty::UI).color(i.muted).wrap().w_full()));
    for (role, current, _) in &step.picks {
        let role: &'static str = role;
        body = body.child(role_row::<S>(k, format!("role-pick-{role}"), role, &step.folders, current.as_deref(), move |m| Action::PickRole(role, m)));
    }
    let missing: Vec<String> = step.picks.iter().filter(|p| p.1.is_none()).map(|p| format!("without {} {} folder, {}", if role_label(p.0).starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" }, role_label(p.0), without(p.0))).collect();
    if !missing.is_empty() {
        let mut words = format!("{}.", missing.join("; "));
        if let Some(c) = words.get_mut(0..1) {
            c.make_ascii_uppercase();
        }
        body = body.child(row().key("roles-without").w_full().px(24.0).pt(8.0).child(text(words).font(ty::UI).color(i.muted).wrap().w_full()).role("status"));
    }
    let buttons = row()
        .gap(6.0)
        .center_y()
        .child(button::<S>(k, "roles-skip", "Skip", false, false, true, Action::RolesSkip))
        .child(button::<S>(k, "roles-done", "Done", true, false, true, Action::RolesDone));
    pinned(k, accounts, body, buttons)
}

/// Settings › Accounts, for the composing agent to place under an IMAP account: which of its
/// folders is Sent, Drafts, Archive, Trash and Junk, each a menu that names it at once
/// (SetMailboxRole). None for an account that isn't IMAP or has no folders yet.
pub fn folder_rows<S: Host>(k: &Kit, mail: &Mail, account: &str) -> Option<El> {
    use crate::mail::dir::{Role, role_name};
    let dir = mail.directory();
    let a = dir.account(account).filter(|a| a.info.kind != "google" && a.info.kind != "synthetic")?;
    let boxes: Vec<&inbox_api::BoxInfo> = dir.boxes.iter().filter(|b| b.account == a.info.id && Role::of(&b.role) != Role::Inbox).collect();
    if boxes.is_empty() {
        return None;
    }
    let folders: Vec<(String, String)> = boxes.iter().map(|b| (b.id.clone(), b.name.clone())).collect();
    let mut rows = col().key(format!("folders-{account}")).w_full();
    for role in crate::accounts::ROLES {
        let named = boxes.iter().find(|b| role_name(Role::of(&b.role)) == Some(role));
        let current = named.map(|b| b.id.as_str());
        let id = account.to_owned();
        rows = rows.child(role_row::<S>(k, format!("folder-{account}-{role}"), role, &folders, current, move |m| Action::SetRole { account: id.clone(), role, mailbox: m }));
    }
    Some(rows)
}

thread_local! {
    /// The room the first run's page gives the form (None: it's in a sheet).
    static PAGE_ROOM: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// The form on the first run's page, in `room` points of height (its foot included).
pub fn form_on_page<S: Host>(k: &Kit, accounts: &Accounts, room: f32) -> El {
    PAGE_ROOM.set(Some(room));
    let e = form::<S>(k, accounts);
    PAGE_ROOM.set(None);
    e
}

/// The foot: what the form has to say on the left, its buttons on the right.
/// A step's content over its buttons: the content scrolls in the room the window leaves (a
/// sheet at 640x440: the folder step's Done sat under the sheet's edge), the rule and the
/// buttons stay at its foot, in sight.
fn pinned(k: &Kit, accounts: &Accounts, content: El, buttons: El) -> El {
    let i = theme::ink(k.dark);
    let window = rune::memo::layout_size("window").map_or(900.0, |[_, h]| h);
    // The sheet's top gap, its own foot gap, its title and this foot (shell's sheet()); on the
    // first run's page, what the page gives less this foot and its rule.
    let top = if window < 760.0 { 24.0 } else { 64.0 };
    let room = match PAGE_ROOM.get() {
        Some(page) => (page - 67.0).max(120.0),
        None => (window - top - 24.0 - 57.0 - 66.0).max(120.0),
    };
    col()
        .key("form-pinned")
        .w_full()
        // Named for the step it holds, not a bare "scroll area" (68, 101).
        .child(col().key("form-scroll").label(form_title(accounts)).w_full().max_h(room).scroll(rune::ScrollSpec { stick_bottom: false }).scroll_edge_fade(16.0).child(content))
        .child(el().h(1.0).w_full().fill(i.rule).a11y_hidden())
        .child(foot(k, accounts, buttons))
}

fn foot(k: &Kit, accounts: &Accounts, buttons: El) -> El {
    let i = theme::ink(k.dark);
    let form = &accounts.form;
    let (words, problem) = status_words(form, accounts.google_ready, accounts.browser_late).unwrap_or_default();
    let status = text(words).key("form-status").font(ty::UI).color(if problem { k.c.danger.fg } else { i.muted }).wrap().grow(1.0).shrink().min_w(0.0).role("status");
    row().key("form-foot").w_full().px(24.0).pt(10.0).pb(16.0).gap(16.0).items_start().child(row().grow(1.0).min_w(0.0).min_h(30.0).center_y().child(status)).child(buttons)
}

/// Typing on one of this surface's controls, not a field (the composer's rule): a letter goes to
/// the form's first field (`form`) or nowhere, and a Space or Return while those letters are on
/// their way (`Accounts::typing`, a state, no clock) is part of the typing, never a press of the
/// focused button. Any other key ends it.
fn burst<S: Host>(form: bool) -> impl Fn(&mut S, &rune::KeyEvent, &mut Tx) -> bool + 'static {
    move |s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
        if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || tx.focused().is_some_and(|f| f.contains("account-field") || f == "rename-field") {
            return false;
        }
        let space = matches!(&ev.key, rune::Key::Text(t) if t == " ");
        let recent = match &s.accounts().typing {
            Some(crate::accounts::Typing::Field(..)) => true,
            Some(crate::accounts::Typing::On(k)) => tx.focused() == Some(k.as_str()),
            None => false,
        };
        if (space || ev.key == rune::Key::Enter) && recent {
            let text = space.then(|| " ".to_owned());
            s.account(Action::Typed { text, form }, tx);
            return true;
        }
        match &ev.key {
            rune::Key::Text(t) if !t.is_empty() && !space => {
                s.account(Action::Typed { text: Some(t.clone()), form }, tx);
                true
            }
            _ => {
                if s.accounts().typing.is_some() {
                    s.account(Action::TypingEnd, tx);
                }
                false
            }
        }
    }
}

/// The add account form's body: the kind, its fields, then what happened and the buttons.
pub fn form<S: Host>(k: &Kit, accounts: &Accounts) -> El {
    if let Some((_, signed, typed)) = &accounts.other {
        return other_step::<S>(k, accounts, signed, typed);
    }
    if let Some((_, Some(account))) = &accounts.granted {
        return granted_step::<S>(k, accounts, account);
    }
    if let Some(step) = &accounts.roles {
        return roles_step::<S>(k, accounts, step).on_key(burst::<S>(false));
    }
    let f = &accounts.form;
    let body = col().key("account-form").w_full().pt(4.0).pb(8.0);
    // Round the whole step, its buttons too (they sit in the pinned foot, outside the fields'
    // column): letters typed on Continue go to the field, not into nothing.
    let step = if f.reauth.is_some() && f.kind == Kind::Imap {
        password_form::<S>(k, accounts, body)
    } else if f.reauth.is_some() || f.modify.is_some() {
        google_form::<S>(k, accounts, body)
    } else {
        match f.step {
            crate::accounts::Step::Address => address_step::<S>(k, accounts, body),
            crate::accounts::Step::Client => client_step::<S>(k, accounts, body),
            crate::accounts::Step::Google => google_form::<S>(k, accounts, body),
            crate::accounts::Step::Password => imap_form::<S>(k, accounts, body),
        }
    };
    step.on_key(burst::<S>(true))
}

/// The first step: the address alone, and Continue. What it is decides the rest.
fn address_step<S: Host>(k: &Kit, accounts: &Accounts, body: El) -> El {
    let f = &accounts.form;
    let body = body.child(el().h(8.0).a11y_hidden()).child(field::<S>(k, f, "address", "Email address", &f.address, Field::Address, "you@example.com", false, Action::Continue)).child(el().h(8.0).a11y_hidden());
    let buttons = row().gap(6.0).center_y().child(button::<S>(k, "continue", "Continue", true, false, !f.busy(), Action::Continue));
    pinned(k, accounts, body, buttons)
}

/// Google sign-in needs a client of the person's own and none fits: its ID and secret, pasted
/// (the download Google offers fills both), checked as typed, and Google's page for making one.
/// No more than that: the rest is Google's page.
fn client_step<S: Host>(k: &Kit, accounts: &Accounts, body: El) -> El {
    let i = theme::ink(k.dark);
    let f = &accounts.form;
    let mut body = if f.client_only { body.child(el().h(4.0).a11y_hidden()) } else { body.child(address_line::<S>(k, f)) };
    // A Microsoft address: the same step, its app registration's ID alone (no secret).
    if f.kind == Kind::Microsoft {
        let id = crate::microsoft::check_app_id(&f.client_id.text);
        body = body
            .child(row().key("client-line").w_full().px(24.0).pb(10.0).child(text(crate::words::MS_APP_NEEDED).font(ty::UI).color(i.muted).wrap().w_full()))
            .child(stacked::<S>(k, f, "client-id", "Application (client) ID", &f.client_id, Field::ClientId, "1a2b3c4d-…", false, id.as_ref().err().copied()))
            .child(el().h(4.0).a11y_hidden());
        let ready = id.is_ok() && !f.busy();
        let buttons = row()
            .gap(6.0)
            .center_y()
            .child(link::<S>(k, "open-console", "Open Microsoft Entra", Action::OpenConsole(crate::microsoft::PORTAL.to_owned())))
            .child(button::<S>(k, "save-client", "Continue", true, false, ready, Action::SaveClient));
        return pinned(k, accounts, body, buttons);
    }
    body = body
        // From Settings the sheet's title says what this is; adding an account, the one sentence.
        .children((!f.client_only).then(|| row().key("client-line").w_full().px(24.0).pb(10.0).child(text(crate::words::CLIENT_NEEDED).font(ty::UI).color(i.muted).wrap().w_full())));
    if f.client_only {
        body = body.child(stacked::<S>(k, f, "client-name", "Name", &f.client_name, Field::ClientName, "Personal", false, None));
    }
    let id = crate::clients::check_id(&f.client_id.text);
    let secret = crate::clients::check_secret(&f.client_secret.text);
    body = body
        .child(stacked::<S>(k, f, "client-id", "Client ID", &f.client_id, Field::ClientId, "…apps.googleusercontent.com", false, id.as_ref().err().copied()))
        .child(stacked::<S>(k, f, "client-secret", "Client secret", &f.client_secret, Field::ClientSecret, "GOCSPX-…", true, secret.as_ref().err().copied()))
        .child(el().h(4.0).a11y_hidden());
    let ready = id.is_ok() && secret.is_ok() && !f.busy();
    // The file Google offers to download, chosen (dropping it on the window does the same).
    body = body.child(row().key("client-file").w_full().px(12.0).pb(4.0).child(button::<S>(k, "choose-client-file", crate::words::CLIENT_FILE, false, false, !f.busy(), Action::ChooseClientFile)));
    // Google's page beside Continue, in the foot: the fields keep the step's room (every state
    // of it fits a 640x440 window, both fields whole).
    let buttons = row()
        .gap(6.0)
        .center_y()
        .child(link::<S>(k, "open-console", "Open Google Cloud", Action::OpenConsole(crate::clients::CONSOLE.to_owned())))
        .child(button::<S>(k, "save-client", if f.client_only { "Add client" } else { "Continue" }, true, false, ready, Action::SaveClient));
    pinned(k, accounts, body, buttons)
}

/// A field with its label above it, the sheet's whole width (a pasted ID is long), and what's
/// wrong with it under it: as typed once there's something in it, or the form's own word.
#[allow(clippy::too_many_arguments)]
fn stacked<S: Host>(k: &Kit, f: &Form, key: &str, label: &str, edit: &TextEdit, which: Field, placeholder: &str, secure: bool, typed: Option<&'static str>) -> El {
    let i = theme::ink(k.dark);
    let mut input = TextInput::new(edit)
        .placeholder(placeholder)
        .label(label)
        .width(None)
        .invalid(names(f.status) == Some(which))
        .disabled(f.busy())
        .on_edit(move |s: &mut S| s.form_edit(which))
        .on_change(move |s: &mut S, tx: &mut Tx| s.account(Action::Edited(which), tx))
        .on_submit(move |s: &mut S, tx: &mut Tx| s.account(Action::SaveClient, tx));
    if secure {
        input = input.secure();
    }
    let problem = match f.status {
        Status::Incomplete(x, why) if x == which => Some(why),
        _ => typed.filter(|_| !edit.text.trim().is_empty()),
    };
    let mut c = col().key(format!("{key}-stack")).w_full().px(24.0).pb(8.0).gap(5.0).child(text(label.to_owned()).font(weight(ty::UI, 520.0)).color(i.text).a11y_hidden()).child(input.build(k).key(format!("account-field-{key}")).w_full());
    if let Some(why) = problem {
        c = c.child(text(why.to_owned()).key(format!("{key}-problem")).font(ty::UI).color(k.c.danger.fg).wrap().w_full().role("status"));
    }
    c
}

/// A client's ID, its start shown and the whole of it copied: an administrator trusts a client
/// by its ID in the organisation's Google Admin.
fn copy_id<S: Host>(k: &Kit, accounts: &Accounts, id: &str) -> El {
    let done = accounts.copied.as_deref() == Some(id);
    let words = if done { "Copied".to_owned() } else { "Copy client ID".to_owned() };
    button::<S>(k, "copy-client-id", &words, false, false, true, Action::CopyClientId(id.to_owned()))
}

/// A link to a page in the browser: a quiet button in the accent's colour.
fn link<S: Host>(k: &Kit, key: &str, label: &str, action: Action) -> El {
    let i = theme::ink(k.dark);
    k.interactive(
        row()
            .key(key.to_owned())
            .role("link")
            .label(label.to_owned())
            .h(30.0)
            .px(12.0)
            .center()
            .radius(8.0)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .child(text(label.to_owned()).font(ty::UI_MEDIUM).color(i.accent).a11y_hidden()),
    )
    .on_press_tx(move |s: &mut S, tx: &mut Tx| s.account(action.clone(), tx))
}

/// Which client a sign-in uses, named when there's more than one, with a quiet Change that lists
/// the others (and a new one).
fn client_choice<S: Host>(k: &Kit, accounts: &Accounts) -> Option<El> {
    let i = theme::ink(k.dark);
    let f = &accounts.form;
    let c = &accounts.clients;
    let chosen = f.client.as_deref()?;
    let x = c.by_id(chosen);
    // The client a person already has, named by what they know: the account that signs in with
    // it (a second address offered the first one's client, the configuration file's included).
    let used_by = x.and_then(|x| x.accounts.first()).cloned();
    // The client this build carries is named with its Change even alone: the person's own client
    // is under it.
    let built_in = x.is_some_and(|x| x.built_in);
    if used_by.is_none() && c.list.len() < 2 && !f.picking_client && !built_in {
        return None;
    }
    let words = match (x, &used_by) {
        (Some(_), _) if built_in => "With Crypt's Google client".to_owned(),
        // Signing an account in again: its own client.
        (Some(x), _) if f.reauth.is_some() && x.legacy => "With its configuration file's client".to_owned(),
        (Some(x), _) if f.reauth.is_some() => crate::words::fill("With its client “{name}”", &[("name", &x.name)]),
        (Some(x), Some(account)) if x.legacy => crate::words::fill("With the client {account} uses", &[("account", account)]),
        (Some(x), Some(account)) => crate::words::fill("With “{name}”, the client {account} uses", &[("name", &x.name), ("account", account)]),
        (Some(x), None) => crate::words::fill("With your client “{name}”", &[("name", &x.name)]),
        (None, _) => "With your client".to_owned(),
    };
    let mut block = col().key("client-choice").w_full().px(24.0).pb(6.0).gap(4.0).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(text(words).key("client-named").font(ty::UI).color(i.muted).wrap().grow(1.0).shrink().min_w(0.0))
            .child(row().ml(-6.0).child(button::<S>(k, "change-client", if f.picking_client { "Done" } else { "Change" }, false, false, !f.busy(), Action::ToggleClients))),
    );
    if f.picking_client {
        let mut list = col().key("client-list").w_full().gap(2.0).ml(-12.0).items_start();
        for x in c.list.iter().filter(|x| x.id != chosen) {
            list = list.child(button::<S>(k, &format!("use-client-{}", x.id), &crate::words::fill("Use “{name}”", &[("name", &x.name)]), false, false, !f.busy(), Action::PickClient(x.id.clone())));
        }
        list = list.child(button::<S>(k, "new-client", "Add a client…", false, false, !f.busy(), Action::NewClient));
        block = block.child(list);
    }
    Some(block)
}

/// A setup problem's next actions, under the sign-in.
fn client_fixes<S: Host>(k: &Kit, accounts: &Accounts) -> Option<El> {
    let Status::Failed(Fault::Provider(p)) = &accounts.form.status else { return None };
    let (words, next) = crate::words::client_problem(&p.reason)?;
    let chosen = accounts.form.client.as_deref();
    let project = chosen.and_then(|c| accounts.clients.by_id(c)).map(|c| c.project.clone()).filter(|p| !p.is_empty());
    let mut r = row().key("client-fixes").w_full().px(12.0).pb(8.0).gap(4.0).flex_wrap();
    for n in next {
        let b = match n {
            crate::words::ClientNext::Google(url) => Some(link::<S>(k, "fix-google", "Open Google Cloud", Action::OpenConsole((*url).to_owned()))),
            crate::words::ClientNext::Api => {
                let url = match &project { Some(p) => format!("https://console.cloud.google.com/apis/library/gmail.googleapis.com?project={p}"), None => "https://console.cloud.google.com/apis/library/gmail.googleapis.com".to_owned() };
                Some(link::<S>(k, "fix-google", "Open Google Cloud", Action::OpenConsole(url)))
            }
            crate::words::ClientNext::Choose if accounts.clients.list.len() > 1 => Some(button::<S>(k, "fix-choose", "Choose another client", false, false, true, Action::ToggleClients)),
            crate::words::ClientNext::New => Some(button::<S>(k, "fix-new", "Add a client…", false, false, true, Action::NewClient)),
            crate::words::ClientNext::CopyId => chosen.filter(|c| accounts.clients.whole_id(c).is_some()).map(|id| copy_id::<S>(k, accounts, id)),
            crate::words::ClientNext::Choose | crate::words::ClientNext::SignInAgain => None,
        };
        if let Some(b) = b {
            r = r.child(b);
        }
    }
    // The sentence in the body, above what it leads to (read in that order; the foot stays one
    // line).
    Some(col().key("client-problem").w_full().gap(4.0).child(row().w_full().px(24.0).pt(4.0).child(text(words.to_owned()).key("client-problem-words").font(ty::UI).color(k.c.danger.fg).wrap().w_full().role("status"))).child(r))
}

/// A Microsoft setup problem: its sentence, then its actions (the registration's page in
/// Microsoft Entra, the administrator's consent link to copy, another registration).
fn ms_fixes<S: Host>(k: &Kit, accounts: &Accounts) -> Option<El> {
    let Status::Failed(Fault::Provider(p)) = &accounts.form.status else { return None };
    if accounts.form.kind != Kind::Microsoft {
        return None;
    }
    let (words, next) = crate::words::ms_problem(p.reason)?;
    let app = accounts.ms_app.as_ref().map(|a| a.client_id.clone()).unwrap_or_default();
    let mut r = row().key("client-fixes").w_full().px(12.0).pb(8.0).gap(4.0).flex_wrap();
    for n in next {
        r = r.child(match n {
            crate::words::MsNext::Entra => link::<S>(k, "fix-entra", "Open Microsoft Entra", Action::OpenConsole(crate::microsoft::authentication_page(&app))),
            crate::words::MsNext::CopyConsent => {
                let url = crate::microsoft::admin_consent(&app);
                let done = accounts.copied.as_deref() == Some(url.as_str());
                button::<S>(k, "fix-consent", if done { "Copied" } else { "Copy consent link" }, false, false, true, Action::CopyLink(url))
            }
            crate::words::MsNext::New => button::<S>(k, "fix-new", "Use another registration…", false, false, true, Action::NewClient),
        });
    }
    Some(col().key("client-problem").w_full().gap(4.0).child(row().w_full().px(24.0).pt(4.0).child(text(words.to_owned()).key("client-problem-words").font(ty::UI).color(k.c.danger.fg).wrap().w_full().role("status"))).child(r))
}

/// The address being added, quietly, with Change (back to the address).
fn address_line<S: Host>(k: &Kit, f: &Form) -> El {
    let i = theme::ink(k.dark);
    row()
        .key("address-line")
        .w_full()
        .h(44.0)
        .px(24.0)
        .gap(12.0)
        .center_y()
        .justify_between()
        .child(text(f.address.text.trim().to_owned()).key("adding-address").font(weight(ty::CONTROL, 560.0)).color(i.text).truncate().shrink().min_w(0.0))
        .child(row().ml(-10.0).child(button::<S>(k, "change-address", "Change", false, false, !f.busy(), Action::Back)))
}

/// An IMAP account's server turned its password down: the new one, and nothing else.
fn password_form<S: Host>(k: &Kit, accounts: &Accounts, body: El) -> El {
    let i = theme::ink(k.dark);
    let f = &accounts.form;
    let mut body = body;
    if let Some(address) = f.reauth_address.as_ref().filter(|a| f.reauth.as_ref() != Some(*a)) {
        body = body.child(row().key("password-address").w_full().px(24.0).pt(8.0).pb(4.0).child(text(address.clone()).font(ty::CONTROL).color(i.muted).truncate()));
    }
    let body = body.child(field::<S>(k, f, "password", "Password", &f.password, Field::Password, "", true, Action::SetPassword));
    pinned(k, accounts, body, row().child(button::<S>(k, "set-password", "Sign in", true, false, !f.busy(), Action::SetPassword)))
}

fn imap_form<S: Host>(k: &Kit, accounts: &Accounts, body: El) -> El {
    let i = theme::ink(k.dark);
    let f = &accounts.form;
    let security = {
        let labels: Vec<&str> = Security::ALL.iter().map(|s| s.name()).collect();
        let selected = Security::ALL.iter().position(|s| *s == f.security);
        crate::theme::Segmented::new(&labels, selected)
            .label("Security")
            .width(None)
            .on_pick(|s: &mut S, n: usize, tx: &mut Tx| {
                if let Some(sec) = Security::ALL.get(n) {
                    s.account(Action::SetSecurity(*sec), tx);
                }
            })
            .build(k)
    };
    // Only what it must ask: the address and password. The server settings follow from the
    // address and open when asked, or when a problem names one of them.
    let server_problem = matches!(f.status, Status::Incomplete(Field::Server | Field::Port | Field::Username | Field::Name, _) | Status::Failed(Fault::Offline | Fault::ServerRefused | Fault::Certificate));
    let silent = matches!(f.status, Status::Failed(Fault::Provider(ref p)) if p.reason == "noAnswer");
    let open = f.show_server || server_problem || silent;
    // The address (with Change), the password, and the server it will use as one quiet line;
    // the settings open when asked, or when a problem names one of them. "IMAP" only in there.
    let mut body = body.child(address_line::<S>(k, f)).child(field::<S>(k, f, "password", "Password", &f.password, Field::Password, "", true, Action::Add));
    // A provider that takes an app-specific password says so here, with where to make one.
    if let Some(p) = f.app_password() {
        body = body.child(
            col()
                .key("app-password")
                .w_full()
                .px(24.0)
                .pb(8.0)
                .gap(2.0)
                .child(text(p.words).font(ty::UI).color(i.muted).wrap().w_full())
                // The button's words on the sentence's edge (its own 12 pt inset taken back, 118).
                .child(row().ml(-12.0).child(button::<S>(k, "app-password-page", &p.button, false, false, true, Action::AppPasswordPage))),
        );
    }
    body = body.child(server_line::<S>(k, f, open));
    if open {
        body = body
            .child(field::<S>(k, f, "server", "IMAP server", &f.server, Field::Server, "imap.example.com", false, Action::Add))
            .child(label_row(k, "security", "Security", security))
            .child(field::<S>(k, f, "port", "Port", &f.port, Field::Port, "993", false, Action::Add))
            .child(field::<S>(k, f, "username", "Username", &f.username, Field::Username, "you@example.com", false, Action::Add));
    }
    let busy = f.busy();
    // Adding tests it: while it checks with the server, Cancel stands beside it (2R3); one
    // element either way, so the keys stay on it (3N1).
    let buttons = row()
        .gap(6.0)
        .center_y()
        .children((f.status == Status::Testing).then(|| button::<S>(k, "cancel-check-connection", "Cancel", false, false, true, Action::CancelTest)))
        .child(button::<S>(k, "add", "Add account", true, false, !busy, Action::Add));
    pinned(k, accounts, body, buttons)
}

/// Google: a name for the account, then one button. Once the browser has the sign-in, the
/// form waits quietly with Cancel; where the browser can't hand the sign-in back, a field
/// takes the address it ended up on.
fn google_form<S: Host>(k: &Kit, accounts: &Accounts, body: El) -> El {
    let i = theme::ink(k.dark);
    let f = &accounts.form;
    let client_problem = matches!(&f.status, Status::Failed(Fault::Provider(p)) if crate::words::client_problem(p.reason).is_some() || (f.kind == Kind::Microsoft && crate::words::ms_problem(p.reason).is_some()));
    let microsoft = f.kind == Kind::Microsoft;
    let ready = accounts.google_ready || microsoft;
    let provider = if microsoft { "Microsoft" } else { "Google" };
    let mut body = if f.modify.is_some() {
        body.child(
            row().key("modify-line").w_full().px(24.0).pt(10.0).pb(10.0).child(
                text("Google asks you to allow Crypt to change your mail: archive, delete, star, label, mark it read and send.").font(ty::UI).color(i.muted).wrap().w_full(),
            ),
        )
    } else if f.reauth.is_none() && client_problem {
        // After a client's problem the step says that instead of what Google will ask.
        body.child(address_line::<S>(k, f))
    } else if f.reauth.is_none() {
        // Adding: the address (with Change) and what will happen, in a sentence.
        let address = f.address.text.trim().to_owned();
        body.child(address_line::<S>(k, f)).child(
            row().key("google-line").w_full().px(24.0).pb(6.0).child(
                text(format!("{provider} will ask you to sign in as {address} and to let Crypt read and organize your mail. Then you'll come back here.")).font(ty::UI).color(i.muted).wrap().w_full(),
            ),
        )
    } else {
        body
    };
    if microsoft {
        // Its app registration, with Change (back to its ID), as a Google client is named.
        if accounts.ms_app.is_some() {
            body = body.child(
                row()
                    .key("client-choice")
                    .w_full()
                    .px(24.0)
                    .pb(6.0)
                    .gap(8.0)
                    .center_y()
                    .child(text("With your app registration").key("client-named").font(ty::UI).color(i.muted).wrap().grow(1.0).shrink().min_w(0.0))
                    .child(row().ml(-6.0).child(button::<S>(k, "change-client", "Change", false, false, !f.busy(), Action::NewClient))),
            );
        }
    } else if f.modify.is_none()
        && (f.reauth.is_none() || f.picking_client || f.client.is_some())
        && let Some(choice) = client_choice::<S>(k, accounts)
    {
        body = body.child(choice);
    }
    // The sign-in itself, with the presence of the one thing to do: a full-width button in the
    // form, not tucked into its foot.
    let idle = !matches!(f.status, Status::Opening | Status::Browser | Status::Paste | Status::Finishing);
    if idle {
        let words = if f.modify.is_some() { "Continue with Google" } else if f.reauth.is_some() { "Sign in again with Google" } else { "Continue in browser" };
        let b = row()
            .key("sign-in")
            .role("button")
            .label(words)
            .h(44.0)
            .w_full()
            .center()
            .gap(10.0)
            .radius(10.0)
            .fill(if ready { i.text } else { i.chip })
            .focusable(ready)
            .focus_ring(2.0, 2.0, i.accent)
            .cursor(if ready { rune::Cursor::Pointer } else { rune::Cursor::Default })
            .child(text(words).font(weight(ty::CONTROL, 600.0)).color(if ready { i.page } else { i.faint }).a11y_hidden());
        // The step's one thing to do has the keys when it appears, and Return presses it as
        // Space does: the address, Return, Return is the way through (6R1).
        let b = if ready {
            k.interactive(
                b.autofocus()
                    .on_key(|s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
                        let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift);
                        if plain && ev.key == rune::Key::Enter {
                            // Letters just typed on it: this Return ends the word; the next signs in.
                            if burst::<S>(false)(s, ev, tx) {
                                return true;
                            }
                            s.account(Action::SignIn, tx);
                            return true;
                        }
                        false
                    })
                    .on_press_tx(|s: &mut S, tx: &mut Tx| s.account(Action::SignIn, tx)),
            )
        } else {
            b
        };
        body = body.child(row().key("sign-in-row").w_full().px(24.0).pt(8.0).pb(14.0).child(b));
    }
    if let Some(fixes) = client_fixes::<S>(k, accounts).or_else(|| ms_fixes::<S>(k, accounts)) {
        body = body.child(fixes);
    }
    // The browser can be on another computer, or come back to nothing: always a way on.
    if matches!(f.status, Status::Opening | Status::Browser) && f.request.is_some() {
        body = body.child(row().key("paste-instead-row").w_full().px(12.0).pb(8.0).child(button::<S>(k, "paste-instead", crate::words::PASTE_INSTEAD, false, false, f.status == Status::Browser, Action::PasteInstead)));
    }
    if f.status == Status::Paste {
        let input = TextInput::new(&f.redirect)
            .placeholder("http://localhost…")
            .label("Address from your browser")
            .width(None)
            .on_edit(|s: &mut S| s.form_edit(Field::Redirect))
            .on_change(|s: &mut S, tx: &mut Tx| s.account(Action::Edited(Field::Redirect), tx))
            .on_submit(|s: &mut S, tx: &mut Tx| s.account(Action::SubmitRedirect, tx))
            .build(k)
            .key("account-field-redirect");
        body = body.child(
            col()
                .key("paste")
                .w_full()
                .px(24.0)
                .pt(6.0)
                .pb(10.0)
                .gap(10.0)
                .child(text(crate::words::PASTE_LINE).font(ty::UI).color(i.muted).wrap().w_full())
                .child(input),
        );
    }
    let buttons = match f.status {
        Status::Browser if accounts.browser_late => row()
            .gap(6.0)
            .center_y()
            .child(button::<S>(k, "cancel-sign-in", "Cancel", false, false, true, Action::CancelSignIn))
            .child(button::<S>(k, "open-again", "Open again", true, false, true, Action::OpenAgain)),
        // Cancel while finishing too: the engine's CancelGoogle stops the exchange at once.
        Status::Opening | Status::Browser | Status::Finishing => row().gap(6.0).center_y().child(button::<S>(k, "cancel-sign-in", "Cancel", false, false, true, Action::CancelSignIn)),
        Status::Paste => row()
            .gap(6.0)
            .center_y()
            .child(button::<S>(k, "cancel-sign-in", "Cancel", false, false, true, Action::CancelSignIn))
            .child(button::<S>(k, "continue", "Continue", true, false, !f.redirect.text.trim().is_empty(), Action::SubmitRedirect)),
        _ => row(),
    };
    // Nothing to say and nothing more to press: the button ends the sheet (no empty foot). A
    // client's problem is said in the step, with its actions: no foot either.
    if (f.status == Status::Editing && ready) || client_problem {
        return body.child(el().h(6.0).a11y_hidden());
    }
    pinned(k, accounts, body, buttons)
}

fn now_ms() -> i64 {
    inbox_core::time::since_epoch().as_millis() as i64
}
