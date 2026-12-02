//! The side pane: in the list view what the person chose in Settings › Appearance › Side pane
//! (what needs them, their connections, or the person the cursor's conversation is with; or no
//! pane at all); in a conversation the person it's with; Settings' list, search's tips and the
//! keys for picked rows while those apply. At its foot the accounts and Settings. Quiet and flat:
//! words only, on its own quieter ground, the window's height.

use rune::{Color, El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Kit, ScrollBar, ScrollBarStyle};

use super::{Chrome, zen};
use crate::app::App;
use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::theme::{self, frame as f, ty, weight};

/// What rows' fills reach past the column's text.
const REACH: f32 = 10.0;
/// The person's heading: 32 over its 16/24 line, 24 under what's under it (spec §1.4).
const HEAD_TOP: f32 = 32.0;
const HEAD_BOTTOM: f32 = 24.0;
/// A group's label, and the 12 under it; the conversations under it two 16 pt lines on a 44 pt
/// pitch (spec §1.4).
const LABEL_GAP: f32 = 12.0;
const ITEM: f32 = 32.0;
const ITEM_GAP: f32 = 12.0;
/// Between one group and the next (the heading's 24 under it).
const GROUP_GAP: f32 = 24.0;
/// A conversation's first line: Superhuman's 75%, the strong tone (its 85) scaled down.
const ITEM_FIRST: f32 = 0.75 / 0.85;
/// The foot's bar: 22 over it, 12 under (spec-gaps §6); an account's line in it.
const FOOT_TOP: f32 = 22.0;
const FOOT_BOTTOM: f32 = 12.0;
const ACCOUNT: f32 = 24.0;
/// The keys for picked rows (spec-gaps §7): 24 under the heading, groups 28 apart (8 over the
/// first), rows 12/20 on a 24 pt pitch.
const KEYS_GROUP_TOP: f32 = 28.0;
const KEYS_FIRST_TOP: f32 = 8.0;
const KEYS_ROW: f32 = 24.0;
/// The pane's scroll bar (spec §1.6): a 7 pt thumb, fully round, black at 50%.
const THUMB: f32 = 7.0;
const THUMB_FILL: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.5 };

pub fn column(s: &App, k: &Kit, chrome: Chrome) -> El {
    let i = theme::ink(k.dark);
    // The lights' strip over it (Windows' caption buttons in it): it drags the window.
    let band = row().key("aside-band").w_full().h(f::strip()).pr(chrome.trailing).window_drag().a11y_hidden();
    let style = ScrollBarStyle::scroll_view(k).thumb(THUMB_FILL).thumb_hover(THUMB_FILL).width(THUMB).hover_width(THUMB);
    let viewport = col().key("aside-body").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false }).child(body(s, k)).scroll_bar_styled(style);
    col()
        .key("aside")
        .role("complementary")
        .label("Conversation details")
        // It comes and goes whole in one frame (Inbox zero, hiding it), what's in it too: its
        // Settings and the band's change places in one cut, never both on screen.
        .transition(rune::Transition::none())
        .instant_changes()
        .w(zen::arrange(s, chrome.width).side)
        .h_full()
        .min_h(0.0)
        .fill(i.sidebar)
        .child(band)
        .child(viewport)
        .child(foot(s, k))
}

/// What the pane holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// Settings' list while it's open on the pane.
    Settings,
    /// Search's tips while the field has the keys.
    Tips,
    /// The keys for picked rows.
    Picked,
    /// The person the conversation is with.
    Person,
    /// What's waiting on the person (the list view's default).
    Needs,
    /// The accounts, agents and Macs.
    Connections,
}

/// What the pane holds this frame, chosen here alone: Settings' list, search's tips and the keys
/// for picked rows while they apply; in a conversation the person; in the list view the person's
/// choice (Off has no pane there: `needed`).
pub fn body_of(mail: &Mail) -> Body {
    use inbox_core::settings::SidePane;
    if *mail.overlay() == crate::mail::Overlay::Settings && !(mail.settings_direct() && mail.settings_at().is_some()) {
        return Body::Settings;
    }
    if mail.finder().is_some_and(|f| f.in_field && f.split.is_none()) {
        return Body::Tips;
    }
    if mail.picking() && !f::finger() {
        return Body::Picked;
    }
    if mail.open_key().is_some() || mail.composing_new() || mail.sched_open() {
        return Body::Person;
    }
    match mail.settings().side_pane {
        SidePane::Needs => Body::Needs,
        SidePane::Connections => Body::Connections,
        SidePane::Person | SidePane::Off => Body::Person,
    }
}

/// Whether the window wants the pane at all: always but in the list view with Off, where only
/// Settings' list, search's tips and picked rows' keys bring it.
pub fn needed(mail: &Mail) -> bool {
    mail.settings().side_pane != inbox_core::settings::SidePane::Off || mail.open_key().is_some() || mail.composing_new() || mail.sched_open() || !matches!(body_of(mail), Body::Person)
}

/// The pane is on screen listing the fresh sign-ins (Needs you), so the strip over the list
/// would say the same thing twice (parts/signin.rs leaves it out).
pub fn lists_signins(s: &App) -> bool {
    body_of(&s.mail) == Body::Needs && !s.mail.signins().is_empty() && zen::arrange(s, f::window()).side > 0.0
}

/// The pane's body. A fourth kind is a variant of `Body` and an arm here.
fn body(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    match body_of(mail) {
        Body::Settings => crate::parts::settings::list::<App>(k, mail, &s.accounts, &crate::host::Host::mac(s), &s.remote, &s.agents, true),
        Body::Tips => crate::parts::tips::search(k, mail).unwrap_or_else(|| person(k, mail)),
        Body::Picked => picked_keys(k, mail).unwrap_or_else(|| person(k, mail)),
        Body::Person => person(k, mail),
        Body::Needs => needs(s, k),
        Body::Connections => connections(s, k),
    }
}

/// The pane's heading: 16/24 in the strong tone, 32 over it, 24 under (spec §1.4).
fn heading(k: &Kit, key: &str, words: &str) -> El {
    let i = theme::ink(k.dark);
    text(words.to_owned()).key(key.to_owned()).font(ty::PANE).color(i.strong).px(f::side_pad()).pt(HEAD_TOP).pb(HEAD_BOTTOM).role("heading").level(2).label(words.to_owned())
}

/// A group of items under its label (12/16 at 600 at the quiet floor, 12 under it), 24 after the
/// group before it.
fn group(k: &Kit, key: &str, name: &str, first: bool, items: Vec<El>) -> El {
    let i = theme::ink(k.dark);
    col()
        .key(key.to_owned())
        .role("list")
        .label(name.to_owned())
        .w_full()
        .px(f::side_pad())
        .pt(if first { 0.0 } else { GROUP_GAP })
        .child(text(name.to_owned()).font(ty::HEADING).color(i.faint).mb(LABEL_GAP).role("heading").level(3).label(name.to_owned()))
        .children(items)
}

/// One of a group's items (spec §1.4): two 16 pt lines on a 44 pt pitch, the first 12/16 at 600
/// a step under the strong tone with `after` beside it at the quiet floor, the second 12/16 a
/// tone back (`danger` where it says a problem); both brighter under the pointer. A button
/// named for what it opens.
#[allow(clippy::too_many_arguments)]
fn item(k: &Kit, key: String, label: String, first: String, after: Option<String>, second: String, problem: bool, top: bool, act: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    let i = theme::ink(k.dark);
    let lead = i.strong.alpha(i.strong.a * ITEM_FIRST);
    let (low, low_over) = if problem { (i.danger, i.danger) } else { (i.muted, i.strong) };
    col()
        .key(key)
        .role("button")
        .label(label)
        .w_full()
        .h(ITEM)
        .mt(if top { 0.0 } else { ITEM_GAP })
        .radius(theme::radius::CARD)
        .focusable(true)
        .focus_ring(2.0, 2.0, i.accent)
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(
            row()
                .w_full()
                .h(ITEM / 2.0)
                .gap(8.0)
                .center_y()
                .child(text(first).font(ty::UI_MEDIUM).color(lead).group_color(i.strong).truncate().shrink().min_w(0.0).a11y_hidden())
                .children(after.map(|w| text(w).font(ty::META).color(i.faint).a11y_hidden())),
        )
        .child(text(second).font(ty::UI).color(low).group_color(low_over).truncate().w_full().h(ITEM / 2.0).a11y_hidden())
        .on_press_tx(act)
}

/// Needs you: what's waiting on the person, each group only when it has something. Sign-ins (the
/// strip's, which then isn't drawn), conversations waiting on their reply and reminders back
/// today (the morning brief's reading, `Mail::needs_reading`), and messages being sent.
fn needs(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let clock = mail.clock();
    let mut body = col().key("needs").w_full().pb(24.0).transition(rune::Transition::none()).instant_changes().child(heading(k, "needs-heading", "Needs you"));
    let mut groups: Vec<(&str, &str, Vec<El>)> = Vec::new();
    let signins: Vec<El> = mail
        .signins()
        .iter()
        .enumerate()
        .map(|(n, f)| {
            let (first, second, label, event) = crate::parts::signin::pane_item(mail, f);
            item(k, format!("needs-signin-{n}"), label, first, None, second, false, n == 0, move |s: &mut App, tx: &mut Tx| s.send(event.clone(), tx))
        })
        .collect();
    groups.push(("needs-signins", "Sign-ins", signins));
    let (waiting, back) = mail.needs_reading();
    let waiting: Vec<El> = waiting
        .into_iter()
        .enumerate()
        .map(|(n, w)| {
            let subject = crate::words::subject(&w.subject);
            let key = w.key.clone();
            item(k, format!("needs-waiting-{}", crate::mail::key_str(&w.key)), format!("{}, {subject}", w.who), w.who.clone(), None, subject, false, n == 0, move |s: &mut App, tx: &mut Tx| s.send(Event::ActivateBeside(key.clone()), tx))
        })
        .collect();
    groups.push(("needs-waiting", "Waiting on your reply", waiting));
    let back: Vec<El> = back
        .into_iter()
        .enumerate()
        .map(|(n, b)| {
            let subject = crate::words::subject(&b.subject);
            let when = clock.time(b.at_ms);
            let key = b.key.clone();
            item(k, format!("needs-back-{}", crate::mail::key_str(&b.key)), format!("{subject}, {}", crate::words::comes_back(&when)), subject, Some(when), b.who.clone(), false, n == 0, move |s: &mut App, tx: &mut Tx| s.send(Event::ActivateBeside(key.clone()), tx))
        })
        .collect();
    groups.push(("needs-back", "Back today", back));
    let sent = mail.switcher_entries().into_iter().find(|e| e.role == Some(crate::mail::dir::Role::Sent)).map(|e| e.scope);
    let sending: Vec<El> = mail
        .sending()
        .iter()
        .filter(|o| matches!(o.state, crate::mail::SendingState::Holding | crate::mail::SendingState::Waiting))
        .enumerate()
        .map(|(n, o)| {
            let to = if o.to.trim().is_empty() { "No recipient yet".to_owned() } else { format!("To {}", o.to) };
            let state = match o.state {
                crate::mail::SendingState::Holding => o.waiting.clone().unwrap_or_else(|| "Sending…".to_owned()),
                _ => o.waiting.clone().unwrap_or_else(|| "Waiting to send".to_owned()),
            };
            let subject = crate::words::subject(&o.subject);
            // Its conversation where it has one; a new message's place is Sent.
            let event = o.thread.clone().map(Event::ActivateBeside).or_else(|| sent.clone().map(Event::SetScope));
            let act = move |s: &mut App, tx: &mut Tx| {
                if let Some(e) = &event {
                    s.send(e.clone(), tx);
                }
            };
            item(k, format!("needs-sending-{}", o.id), format!("{to}, {subject}, {state}"), to, None, state, false, n == 0, act)
        })
        .collect();
    groups.push(("needs-sending", "Sending", sending));
    let mut first = true;
    for (key, name, items) in groups {
        if items.is_empty() {
            continue;
        }
        body = body.child(group(k, key, name, first, items));
        first = false;
    }
    if first {
        let words = "Nothing needs you right now.";
        body = body.child(text(words).key("needs-none").font(ty::UI).color(i.faint).px(f::side_pad()).role("status").label(words));
    }
    body
}

/// Connections: each account and where its mail stands (a problem in `danger`, with its one
/// action as a word), the agents that have connected and when each was last used, how the hooks'
/// last runs went, and the Macs where there's more than this one.
fn connections(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let clock = mail.clock();
    let mut body = col().key("connections").w_full().pb(24.0).transition(rune::Transition::none()).instant_changes().child(heading(k, "connections-heading", "Connections"));
    let troubles = super::places::troubles(mail);
    let accounts: Vec<El> = mail
        .directory()
        .accounts
        .iter()
        .filter(|a| a.sync != inbox_api::SyncState::Removed)
        .enumerate()
        .map(|(n, a)| {
            let (state, problem) = crate::parts::accounts::state_words(mail, a, &s.accounts);
            let name = a.info.name.clone();
            let open = item(k, format!("connection-account-{}", a.info.id), format!("{name}, {state}"), name.clone(), None, state, problem, true, |s: &mut App, tx: &mut Tx| s.send(Event::OpenSettingsAt("accounts-heading"), tx)).grow(1.0).min_w(0.0);
            let act = troubles.iter().find(|t| t.account.as_deref() == Some(a.info.id.as_str())).map(|t| account_action(k, a, t));
            row().key(format!("connection-line-{}", a.info.id)).w_full().mt(if n == 0 { 0.0 } else { ITEM_GAP }).gap(8.0).items_start().child(open).children(act)
        })
        .collect();
    let agents: Vec<El> = s
        .agents
        .clients
        .iter()
        .flatten()
        .enumerate()
        .map(|(n, c)| {
            let used = c.seen_ms.map_or_else(|| "Not used yet".to_owned(), |ms| crate::words::last_used(&if clock.start_of_day(ms) == clock.start_of_day(clock.now_ms) { clock.time(ms) } else { clock.list_date(ms) }));
            item(k, format!("connection-agent-{}", c.id), format!("{}, {used}", c.name), c.name.clone(), None, used, false, n == 0, |s: &mut App, tx: &mut Tx| s.send(Event::OpenSettingsAt("agents-heading"), tx))
        })
        .collect();
    // What the hooks did with new mail: each one's last run (the app keeps no record past that).
    let mut ran: Vec<&crate::agents::Hook> = s.agents.hooks.iter().filter(|h| !h.off && h.last.is_some()).collect();
    ran.sort_by_key(|h| std::cmp::Reverse(h.last.as_ref().and_then(crate::agents::Run::at_ms)));
    let recently: Vec<El> = ran
        .into_iter()
        .take(5)
        .enumerate()
        .map(|(n, h)| {
            let (line, problem) = crate::parts::agents::last_run(mail, h);
            item(k, format!("connection-hook-{n}"), format!("{}, {line}", h.name), h.name.clone(), None, line, problem, n == 0, |s: &mut App, tx: &mut Tx| s.send(Event::OpenSettingsAt("agents-heading"), tx))
        })
        .collect();
    let name = |id: &str| mail.directory().account(id).map_or_else(|| id.to_owned(), |a| a.info.name.clone());
    let servers: Vec<El> = s
        .servers
        .rows(&name, clock)
        .into_iter()
        .enumerate()
        .map(|(n, r)| {
            let (line, problem) = r.lines.first().cloned().unwrap_or_default();
            item(k, format!("connection-mac-{}", r.id), format!("{}, {line}", r.name), r.name.clone(), None, line, problem, n == 0, |s: &mut App, tx: &mut Tx| s.send(Event::OpenSettingsAt("advanced"), tx))
        })
        .collect();
    let mut first = true;
    for (key, label, items) in [("connections-accounts", "Accounts", accounts), ("connections-agents", "Agents", agents), ("connections-recently", "Recently", recently), ("connections-macs", "Servers", servers)] {
        if items.is_empty() {
            continue;
        }
        body = body.child(group(k, key, label, first, items));
        first = false;
    }
    body
}

/// An account's problem's one action, as a word: Sign in again, or Try again (its notice's).
fn account_action(k: &Kit, a: &inbox_api::Account, t: &super::places::Trouble) -> El {
    let i = theme::ink(k.dark);
    let id = a.info.id.clone();
    let name = a.info.name.clone();
    let sign_in = matches!(t.action, crate::mail::UndoRef::SignIn(_));
    let (words, label) = if sign_in { ("Sign in again", format!("Sign in to {name} again")) } else { ("Try again", format!("Try {name} again")) };
    row()
        .key(format!("connection-act-{}", a.info.id))
        .role("button")
        .label(label)
        .h(ITEM / 2.0)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_group()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .child(text(words).font(ty::UI_MEDIUM).color(i.text).group_color(i.strong).a11y_hidden())
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.account(if sign_in { crate::accounts::Action::SignInAgain(id.clone()) } else { crate::accounts::Action::Sync(id.clone()) }, tx))
}

fn person(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let pad = f::side_pad();
    let mut body = col().key("person").w_full().pb(24.0).transition(rune::Transition::none()).instant_changes();
    let Some((name, address)) = mail.person() else { return body };
    let same = address.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&name));
    // Their name as the pane's heading (16/24 in the strong tone), the lines under it 12/16.
    let mut who = col().key("who").w_full().px(pad).pt(HEAD_TOP).pb(HEAD_BOTTOM).items_start().child(text(name.clone()).key("person-name").font(ty::PANE).color(i.strong).wrap().max_lines(2).selectable(true).role("heading").level(2).label(name));
    if let Some(a) = address.filter(|_| !same) {
        who = who.child(text(a).key("person-address").font(ty::UI).color(i.muted).truncate().w_full().selectable(true));
    }
    body = body.child(who);
    // Their files, in the attachment browser (parts/browse.rs), and their conversations, once both
    // are known: one landing after the other would move it.
    let Some(recent) = mail.person_recent().filter(|_| mail.browse_count().is_some()) else { return body };
    // The Files line keeps its own padding (`f::SIDE_PAD`): moved to the pane's 2rem.
    let files = crate::parts::browse::aside_line(k, mail).map(|line| col().w_full().px(pad - f::SIDE_PAD).pb(8.0).child(line));
    body = body.children(files);
    if recent.is_empty() {
        // Nothing else with them (a newsletter's first issue, someone new): said, so the column
        // reads as whole rather than still coming.
        let none = mail.browse_count().is_some_and(|(n, _)| n == 0);
        return body.children(none.then(|| text(crate::words::ONLY_CONVERSATION).key("person-only").font(ty::UI).color(i.faint).px(pad)));
    }
    let first = i.strong.alpha(i.strong.a * ITEM_FIRST);
    let label = "Recent conversations";
    let mut list = col().key("recent").role("list").label(label).w_full().px(pad).child(text(label).key("recent-label").font(ty::HEADING).color(i.faint).mb(LABEL_GAP).role("heading").level(3).label(label));
    for (n, s) in recent.iter().enumerate() {
        let subject = crate::words::subject(&s.facts.subject);
        let when = mail.clock().list_date(s.facts.date);
        let start = crate::parts::rows::snippet(s).to_owned();
        let key = s.key.clone();
        // Two lines, the subject and its date then the message's start, both a step brighter
        // under the pointer (Superhuman's 75% and 65% to 85%).
        list = list.child(
            col()
                .key(format!("recent-{}", crate::mail::key_str(&s.key)))
                .role("button")
                .label(format!("{subject}, {when}"))
                .w_full()
                .h(ITEM)
                .mt(if n == 0 { 0.0 } else { ITEM_GAP })
                .radius(theme::radius::CARD)
                .focusable(true)
                .focus_ring(2.0, 2.0, i.accent)
                .hover_group()
                .hover_motion(theme::motion::FADE, theme::motion::FADE)
                .cursor(rune::Cursor::Pointer)
                .child(
                    row()
                        .w_full()
                        .h(ITEM / 2.0)
                        .gap(8.0)
                        .center_y()
                        .child(text(subject).font(ty::UI_MEDIUM).color(first).group_color(i.strong).truncate().shrink().min_w(0.0).a11y_hidden())
                        .child(text(when).font(ty::META).color(i.faint).a11y_hidden()),
                )
                .child(text(start).font(ty::UI).color(i.muted).group_color(i.strong).truncate().w_full().h(ITEM / 2.0).a11y_hidden())
                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::ActivateBeside(key.clone()), tx)),
        );
    }
    body.child(list)
}

/// While rows are picked, the keys that act on them (Superhuman's pane for a selection), read from
/// the shortcuts' own table so what it says is what works: what a conversation's keys do, its
/// labels', and picking's own.
fn picked_keys(k: &Kit, mail: &Mail) -> Option<El> {
    if !mail.picking() || theme::frame::finger() {
        return None;
    }
    let i = theme::ink(k.dark);
    let pad = f::side_pad();
    let sheet = crate::mail::commands::sheet(mail);
    let picking = |words: &str| words.starts_with("Select") || words.starts_with("Clear selection");
    let groups: Vec<(&str, Vec<(String, String)>)> = ["Conversations", "Labels", "Actions"]
        .iter()
        .filter_map(|want| sheet.iter().find(|(name, _)| name == want))
        .map(|(name, lines)| (*name, lines.iter().filter(|(words, keys)| !keys.is_empty() && (*name != "Actions" || picking(words))).cloned().collect::<Vec<_>>()))
        .filter(|(_, lines)| !lines.is_empty())
        .collect();
    if groups.is_empty() {
        return None;
    }
    let title = format!("{} selected", crate::mail::dir::grouped(mail.picked_count()));
    let mut body = col().key("picked-keys").w_full().px(pad).pt(HEAD_TOP).pb(24.0).transition(rune::Transition::none()).instant_changes().child(text(title.clone()).key("picked-title").font(ty::PANE).color(i.strong).pb(HEAD_BOTTOM - KEYS_FIRST_TOP).role("heading").level(2).label(title));
    for (n, (name, lines)) in groups.into_iter().enumerate() {
        let mut group = col().key(format!("picked-keys-{n}")).role("list").label(name).w_full().pt(if n == 0 { KEYS_FIRST_TOP } else { KEYS_GROUP_TOP }).child(text(name).font(ty::HEADING).color(i.faint).a11y_hidden());
        for (words, keys) in lines {
            group = group.child(
                row()
                    .role("listitem")
                    .label(format!("{words}, {keys}"))
                    .w_full()
                    .h(KEYS_ROW)
                    .gap(12.0)
                    .center_y()
                    .child(text(words).font(ty::DIALOG_ROW).color(i.muted).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden())
                    .child(crate::parts::shortcuts::caps(k, &keys)),
            );
        }
        body = body.child(group);
    }
    Some(body)
}

/// An account's problem's action beside its name: Try again, or Sign in again (its notice's).
fn mark_action(k: &Kit, a: &inbox_api::Account, t: &super::places::Trouble) -> El {
    let i = theme::ink(k.dark);
    let id = a.info.id.clone();
    let name = a.info.name.clone();
    let b = row().role("button").focusable(true).focus_ring(2.0, 0.0, i.accent).h(26.0).center().radius(theme::radius::CARD).hover(i.hover).press(i.pressed).hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer);
    let b = match &t.action {
        crate::mail::UndoRef::SignIn(_) => b
            .key("account-sign-in")
            .label(format!("Sign in to {name} again"))
            .px(8.0)
            .child(text("Sign in again").font(weight(ty::META, 560.0)).color(i.text).a11y_hidden())
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.account(crate::accounts::Action::SignInAgain(id.clone()), tx)),
        _ => b
            .key("account-retry")
            .label(format!("Try {name} again"))
            .help("Try again")
            .w(26.0)
            .child(rune::icon(&crate::icons::RETRY, 14.0).color(i.muted).a11y_hidden())
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.account(crate::accounts::Action::Sync(id.clone()), tx)),
    };
    k.interactive(b)
}

/// An account just added: its logo, flown here from the add sheet, after its name for a moment
/// (nothing moves for it: it comes after the name, and leaves fading).
fn arrived(s: &App, k: &Kit, account: &str) -> Option<El> {
    let a = s.accounts.arrived.as_ref().filter(|a| a.account == account)?;
    let look = a.look.as_ref();
    Some(
        crate::parts::mark::look_mark(k, look, 18.0)
            .key("arrived")
            .ml(8.0)
            .matched(crate::parts::mark::look_flight(look))
            .motion(crate::parts::reveal::FLIGHT)
            .transition(rune::Transition::opacity().springs(rune::SpringPair::new(crate::parts::reveal::REVEAL, rune::Spring::new(0.4, 0.0))))
            .animated_changes()
            .a11y_hidden(),
    )
}

/// The foot's bar: the accounts by name (the one in view in the strong tone), and Settings as a
/// 14 pt glyph (Superhuman's action bar: 22 over it, 2rem at its sides, 12 under).
fn foot(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let pad = f::side_pad();
    let dir = mail.directory();
    let mut names = col().key("accounts").grow(1.0).min_w(0.0);
    let troubles = super::places::troubles(mail);
    if !dir.demo() {
        for a in &dir.accounts {
            let Some(b) = dir.inbox_of(&a.info.id) else { continue };
            let scope = inbox_core::MailScope::Mailbox(inbox_core::model::MailboxId::new(b.id.clone()));
            let on = mail.route().scope == scope;
            let name = a.info.name.clone();
            // An account's problem that lasts: a quiet dot after its name, the words in its
            // tooltip, and its action beside it (the notice said it once).
            let trouble = troubles.iter().find(|t| t.account.as_deref() == Some(a.info.id.as_str()));
            let mark = trouble.map(|t| {
                let tone = if t.needs { k.c.danger.icon } else { k.c.warning.icon };
                el().key("account-mark").size(6.0, 6.0).radius(3.0).fill(tone).ml(7.0).help(t.words.clone()).a11y_hidden()
            });
            let act = trouble.map(|t| mark_action(k, a, t));
            let label = match trouble {
                Some(t) => format!("{name} inbox. {}", t.words),
                None => format!("{name} inbox"),
            };
            let line = row()
                    .key(format!("account-{}", a.info.id))
                    .role("button")
                    .label(label)
                    .h(ACCOUNT)
                    .center_y()
                    .min_w(0.0)
                    .focusable(true)
                    .focus_ring(2.0, 2.0, i.accent)
                    .radius(theme::radius::CARD)
                    .hover_group()
                    .hover_motion(theme::motion::FADE, theme::motion::FADE)
                    .cursor(rune::Cursor::Pointer)
                    .child(text(name).font(ty::UI_MEDIUM).color(if on { i.strong } else { i.faint }).group_color(i.strong).truncate().shrink().a11y_hidden())
                    .children(mark)
                    .children(arrived(s, k, &a.info.id))
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::SetScope(scope.clone()), tx));
            names = names.child(row().key(format!("account-line-{}", a.info.id)).w_full().min_w(0.0).gap(2.0).center_y().child(line.shrink()).children(act));
        }
    } else if let Some(add) = crate::parts::bar::add_account::<App>(k, mail, ty::UI_MEDIUM) {
        names = names.child(row().ml(-REACH).child(add));
    }
    let update = crate::native::update_state(s) == crate::native::Update::Ready;
    let foot = row().key("aside-foot").w_full().pl(pad).pr(pad).pt(FOOT_TOP).pb(FOOT_BOTTOM).items_end().child(names).child(el().w(8.0)).child(zen::settings_glyph(k, mail, false, zen::FOOT_TARGET));
    if !update {
        return foot;
    }
    // A new version ready: its line over the accounts, beside Settings.
    col().key("aside-foot-update").w_full().child(row().w_full().pl(pad - REACH).child(crate::parts::bar::update_line::<App>(k, "update-restart", REACH, 8.0).animated_changes())).child(foot)
}
