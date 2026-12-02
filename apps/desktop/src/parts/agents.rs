//! Settings › Agents: the apps on this Mac that read and act on the person's mail through MCP or
//! the command line (`inboxctl`). Its own section, said plainly, not under Advanced (Ryan: "this
//! should be clearer that this is setups for agents"). The setups Crypt has (OpenCode, Claude
//! Code) are copied from one row, with what that copies; each agent that has connected is one row,
//! when it was last used and what it may do: reading and organizing (always, the service's rule),
//! sending and changing the setup (the person's to allow). `crate::agents` makes the calls.

use rune::{Color, El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::settings::{checkbox, heading, note, setting};
use crate::agents::{Act, Agents, CLAUDE_CODE_ID, Client, Hook, May, OPENCODE_ID, RunState, Tool};
use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::parts::rows::RowState;
use crate::theme::{self, ty, weight};
use crate::words as w;

/// A dialog's word button, as `settings::dialog_button`'s that isn't primary: 28 tall, padding
/// 6 / 12, radius 4, its words 12/16 at 600 as written in the text's tone; the kit's hover under
/// the pointer, the accent's ring under the keys (and the `primary` fill in dark).
/// `lead`: the agent's logo, before its words.
fn button<S: Host>(k: &Kit, key: &str, label: &str, lead: Option<El>, act: Act) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(28.0)
        .py(6.0)
        .px(12.0)
        .center()
        .radius(theme::radius::CARD)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.bar)
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .cursor(rune::Cursor::Pointer)
        .gap(8.0)
        .children(lead)
        .child(text(label.to_owned()).key("label").font(ty::BUTTON).color(i.text).a11y_hidden())
        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.agents_act(act.clone(), tx));
    let b = if k.dark { b.focus_fill(i.button) } else { b };
    k.interactive(b)
}

/// One agent that has connected: its logo, name and when it was last used, then what it may do,
/// one box each: Read and Organize ticked and fixed (every agent may; the service allows them to
/// all), Send mail and Change setup the person's to tick.
fn agent<S: Host>(k: &Kit, mail: &Mail, agents: &Agents, client: &Client) -> El {
    let i = theme::ink(k.dark);
    let key = format!("agent-{}", client.id);
    let name = client.name.clone();
    let used = client.seen_ms.map(|ms| w::last_used(&mail.clock().list_date(ms)));
    // Its name 12/20 at 600, when it was last used 12/20 a tone back.
    let words = col().grow(1.0).min_w(0.0).child(text(name.clone()).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).truncate()).children(used.map(|u| text(u).font(ty::DIALOG_ROW).color(i.muted).truncate()));
    // Its 24 pt logo, centred on its two lines, 10 before them (an account's avatar in
    // Superhuman's Accounts dialog).
    let mark = super::mark::agent_mark(k, &client.id, &name, 24.0).a11y_hidden();
    let who = row().w_full().min_h(40.0).gap(10.0).center_y().child(mark).child(words);
    // Settings' checkbox (Superhuman's `.SolidCheckbox`), its words the permission; said with the
    // agent's name.
    let box_of = |part: &str, label: &str, on: bool, fixed: bool, flip: Option<Act>| {
        checkbox::<S>(k, &format!("{key}-{part}"), label, on, fixed, move |s: &mut S, tx: &mut Tx| {
            if let Some(act) = &flip {
                s.agents_act(act.clone(), tx);
            }
        })
        .label(format!("{label}, {name}"))
    };
    // Under the name: 34 in, where the words start.
    let mut may = row()
        .key(format!("{key}-may"))
        .w_full()
        .pl(34.0)
        .gap(20.0)
        .center_y()
        .flex_wrap()
        .child(box_of("read", w::CAN_READ, true, true, None).help(w::ALWAYS_ALLOWED.to_owned()))
        .child(box_of("organize", w::CAN_ORGANIZE, true, true, None).help(w::ALWAYS_ALLOWED.to_owned()));
    for (allow, label, part) in [(May::Send, w::CAN_SEND, "send"), (May::Manage, w::CAN_MANAGE, "manage")] {
        let on = agents.may(client, allow);
        may = may.child(box_of(part, label, on, false, Some(Act::Set(client.id.clone(), allow, !on))));
    }
    col().key(key.clone()).role("group").label(name.clone()).w_full().px(24.0).pt(6.0).pb(10.0).gap(2.0).child(who).child(may)
}

/// Settings › Agents: what an agent is here, the two setups Crypt has on one row and what copying
/// one does, then each agent that has connected with what it may do, and the hooks.
pub fn section<S: Host>(k: &Kit, mail: &Mail, agents: &Agents) -> El {
    let mut c = col().key("agents-section").w_full();
    // Its dialog is titled Agents: the key stays for ⌘K's "Settings: Agents" to land on.
    c = c.child(el().key("agents-heading").a11y_hidden());
    c = c.child(note(k, "agents-note", w::AGENTS_NOTE));
    // The two with a setup, side by side: the command each needs, copied.
    // Superhuman's secondary actions, 8 apart; the last one's words end where the text does.
    let mut setups = row().key("agents-setups").gap(8.0).mr(-12.0).center_y();
    for (id, name, tool) in [(OPENCODE_ID, w::OPENCODE, Tool::OpenCode), (CLAUDE_CODE_ID, w::CLAUDE_CODE, Tool::ClaudeCode)] {
        let copied = agents.copied(tool);
        setups = setups.child(button::<S>(k, &format!("agent-{id}-copy"), if copied { w::COPIED } else { name }, Some(super::mark::agent_logo(k, id, 16.0)), Act::Copy(tool)).label(format!("{}, {name}", if copied { w::COPIED } else { w::COPY_SETUP })));
    }
    c = c.child(setting(k, "agents-setup", w::COPY_SETUP, setups));
    c = c.child(note(k, "agents-setup-note", w::COPY_SETUP_NOTE));
    let clients = agents.clients.as_deref().unwrap_or_default();
    // OpenCode and Claude Code first, then any other, as they connected.
    let order = |c: &&Client| match c.id.as_str() {
        OPENCODE_ID => 0,
        CLAUDE_CODE_ID => 1,
        _ => 2,
    };
    let mut sorted: Vec<&Client> = clients.iter().collect();
    sorted.sort_by_key(order);
    for client in sorted {
        c = c.child(agent::<S>(k, mail, agents, client));
    }
    c = c.children(hooks(k, mail, agents));
    if let Some(p) = &agents.problem {
        c = c.child(row().key("agents-problem").w_full().min_h(32.0).px(24.0).pb(6.0).center_y().child(text(p.clone()).font(ty::DIALOG_ROW).color(theme::ink(k.dark).danger).role("alert").wrap().shrink()));
    }
    c
}

/// How a hook's last run went, in one line, and whether it's a problem.
pub(crate) fn last_run(mail: &Mail, hook: &Hook) -> (String, bool) {
    if hook.off {
        return (w::HOOK_OFF.to_owned(), false);
    }
    let Some(run) = &hook.last else { return (w::HOOK_NOT_RUN.to_owned(), false) };
    let time = run.at_ms().map(|ms| mail.clock().list_date(ms)).unwrap_or_default();
    let result = run.result.as_deref().unwrap_or_default();
    let line = match run.state {
        RunState::Done => w::hook_ran(&time),
        RunState::Running => w::HOOK_RUNNING.to_owned(),
        RunState::Retrying => w::hook_retrying(result),
        RunState::Waiting | RunState::Other => result.to_owned(),
        RunState::Unsure => w::hook_unsure(&time),
        RunState::Failed => w::hook_failed(&time, result),
    };
    // A part that wasn't given leaves no stray separator behind.
    (line.trim_end_matches(" · ").trim_end().to_owned(), run.state == RunState::Failed)
}

/// "When mail comes in": each hook with how its last run went, or why hooks.json can't be used.
/// Nothing at all while there are neither. Agents and the file change them; nothing here does.
fn hooks(k: &Kit, mail: &Mail, agents: &Agents) -> Option<El> {
    if agents.hooks.is_empty() && agents.hooks_problem.is_none() {
        return None;
    }
    let i = theme::ink(k.dark);
    let mut c = col().key("agents-hooks").w_full();
    c = c.child(heading(k, "agents-hooks-heading", w::HOOKS_HEADING));
    if let Some(p) = &agents.hooks_problem {
        return Some(c.child(row().key("agents-hooks-problem").w_full().min_h(32.0).px(24.0).pb(6.0).center_y().child(text(p.clone()).font(ty::DIALOG_ROW).color(i.danger).wrap().shrink())));
    }
    let mut list = col().key("agents-hook-list").w_full().role("list");
    for (n, hook) in agents.hooks.iter().enumerate() {
        let (line, problem) = last_run(mail, hook);
        let who = col()
            .grow(1.0)
            .min_w(0.0)
            .child(text(hook.name.clone()).font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong).truncate().a11y_hidden())
            .children((!line.is_empty()).then(|| text(line.clone()).font(ty::DIALOG_ROW).color(if problem { i.danger } else { i.muted }).truncate().a11y_hidden()));
        let label = if line.is_empty() { hook.name.clone() } else { format!("{}, {line}", hook.name) };
        list = list.child(row().key(format!("agents-hook-{n}")).role("listitem").label(label).w_full().min_h(44.0).px(24.0).py(4.0).center_y().child(who));
    }
    Some(c.child(list))
}

/// Contributed commands shown under the pointer on a row (contributed.rs), the first two: their
/// short words in Done and Remind me's size, radius, hover fill, tooltip and key hint. Each acts
/// on its row (alone, while others are picked), as Done does. None where there are none.
pub fn hover_buttons<S: Host>(k: &Kit, mail: &Mail, key: &inbox_api::Key) -> Option<El> {
    let entries = crate::contributed::hovering(mail);
    if entries.is_empty() {
        return None;
    }
    let i = theme::ink(k.dark);
    let mut r = row().key("quick-more").center_y();
    for e in entries {
        let words = e.hover.clone().unwrap_or_default().into_owned();
        let name = e.name.clone().into_owned();
        let (target, id) = (key.clone(), e.id.clone().into_owned());
        let mut b = row()
            .key(format!("quick-{id}"))
            .role("button")
            .label(name.clone())
            .help(name)
            .h(28.0)
            .px(8.0)
            .center()
            .radius(theme::radius::CARD)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .child(text(words).font(ty::META).color(i.muted).a11y_hidden());
        if let Some(hotkey) = e.key {
            b = b.shortcut_hint(crate::keys::label(&hotkey));
        }
        let b = b.on_press_tx(move |s: &mut S, tx: &mut Tx| {
            let inner = Box::new(Event::Contributed(id.clone()));
            let event = if s.mail().picking() { Event::Alone(target.clone(), inner) } else { Event::Bound(target.clone(), inner) };
            s.send(event, tx);
        });
        r = r.child(k.interactive(b));
    }
    Some(r)
}

/// `more` before Done and Remind me (`quick`), on the row's own colour, so the words under them
/// don't show through; a short fade at its start, as the preview's own end fades. It sits over
/// the row's end as Done and Remind me do: nothing on the row moves.
pub fn beside(k: &Kit, more: Option<El>, quick: El, state: RowState) -> El {
    let Some(more) = more else { return quick };
    let i = theme::ink(k.dark);
    let fill = match state {
        RowState::Rest => Color::TRANSPARENT,
        RowState::Selected => i.selected,
        RowState::Focused => i.list_cursor,
    };
    let right = std::f32::consts::FRAC_PI_2;
    let fade = el().w(24.0).h_full().linear_gradient(right, [(0.0, i.page.alpha(0.0)), (1.0, i.page)]).child(el().w_full().h_full().linear_gradient(right, [(0.0, fill.alpha(0.0)), (1.0, fill)]));
    let buttons = row().h_full().center_y().fill(fill).child(more).child(quick);
    row().key("quick-all").h_full().center_y().child(fade).child(row().h_full().fill(i.page).child(buttons))
}
