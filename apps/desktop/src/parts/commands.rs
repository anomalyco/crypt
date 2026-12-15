//! The command menu (⌘K, Ctrl+K elsewhere): every command for the current state, searchable,
//! each with its keys beside it as keycaps. As Superhuman's command palette is: a dark panel in
//! both appearances (the dark look's colours), 680 pt wide, its top a little above the window's
//! middle less half its usual height, nothing dimmed behind it, its height the results' own; the
//! search field in reading size, then quiet groups of 52 pt rows, the one under the keys in the
//! text's ink and the rest a tone back. Going to an account shows its unread count.

use std::cell::RefCell;
use std::collections::HashMap;

use inbox_core::MailScope;
use rune::{El, Key, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput, glyphs};

use crate::host::Host;
use crate::mail::commands::Command;
use crate::mail::{Event, Item, Mail, Overlay};
use crate::keys;
use crate::parts::keycap;
use crate::theme::{self, ty, weight};

/// The search field's key.
pub const INPUT_KEY: &str = "command-input";
/// Rows Page Down and Page Up go by.
const PAGE: i32 = 8;
/// A row, as Superhuman's palette rows are.
const ROW_H: f32 = 52.0;
/// The panel's width (Superhuman's 680).
const PANEL_W: f32 = 680.0;
/// What's typed, in large type as Superhuman's palette (21 px) and search's query (shell/places.rs).
const QUERY: rune::TextStyle = rune::TextStyle::new(20.0, 400.0).lh(26.0);

/// The dark look's kit, for the panel in either appearance (kept while the look stays), and for
/// the floating bar it rises out of (shell/dock.rs).
/// The window's own look's kit, kept between frames as `dark_kit` is (for layers built without
/// the view's kit in hand: the bar at the list's foot).
pub fn look_kit() -> Kit {
    thread_local! {
        static KIT: RefCell<Option<(theme::Look, Kit)>> = const { RefCell::new(None) };
    }
    let look = theme::look();
    KIT.with_borrow_mut(|cached| match cached {
        Some((l, kit)) if *l == look => kit.clone(),
        _ => {
            let kit = theme::kit(look);
            *cached = Some((look, kit.clone()));
            kit
        }
    })
}

pub fn dark_kit() -> Kit {
    thread_local! {
        static DARK: RefCell<Option<(theme::Look, Kit)>> = const { RefCell::new(None) };
    }
    let look = theme::Look { dark: true, ..theme::look() };
    DARK.with_borrow_mut(|cached| match cached {
        Some((l, kit)) if *l == look => kit.clone(),
        _ => {
            let kit = theme::kit(look);
            *cached = Some((look, kit.clone()));
            kit
        }
    })
}

/// Keys as keycaps at a row's end: each cap of a key ("⌘", "K"), or each key of a pair ("G",
/// "O"). A phone or a touch screen has no keys to show.
fn caps(k: &Kit, keys: Vec<String>) -> El {
    if theme::frame::touch() {
        return el();
    }
    let mut r = row().key("cmd-shortcut").gap(4.0).center_y().a11y_hidden();
    for cap in keys {
        r = r.child(keycap::chip(k, &cap));
    }
    r
}

/// A row key for index `index`, for when no command there has one of its own.
pub fn row_key(index: usize) -> String {
    format!("command-{index}")
}

/// A command's row key before repeats are told apart: a conversation's own, or its group and
/// label ("/" in a label would split a key path).
fn item_key_base(c: &Command) -> String {
    match &c.event {
        Event::Space(crate::mail::spaces::Act::Toggle(id)) => format!("space-account-{id}"),
        Event::Space(crate::mail::spaces::Act::Save) => "space-save".into(),
        Event::Space(crate::mail::spaces::Act::Remove) => "space-remove".into(),
        Event::Space(crate::mail::spaces::Act::Confirm) => "space-confirm".into(),
        Event::Activate(Item::Thread(k)) => format!("cmd-thread-{}", crate::mail::key_str(k)),
        _ => format!("cmd-{}-{}", c.group.name(), c.label.replace('/', "_")),
    }
}

/// The row keys of `commands`, each unique: a key that repeats takes `-1`, `-2` after it.
fn row_keys(commands: &[Command]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut keys = Vec::with_capacity(commands.len());
    for c in commands {
        let base = item_key_base(c);
        let occ = seen.entry(base.clone()).or_insert(0);
        keys.push(if *occ == 0 { base } else { format!("{base}-{}", *occ) });
        *occ += 1;
    }
    keys
}

/// The row key of the command at `index` of the filtered list, for scrolling it into view and
/// for the field's active descendant.
pub fn active_row_key(mail: &Mail, index: usize) -> String {
    let commands = mail.filtered_commands();
    row_keys(&commands).get(index).cloned().unwrap_or_else(|| row_key(index))
}

/// Unread conversations in a mailbox, for the "Go to" rows.
fn unread_in(mail: &Mail, scope: &MailScope) -> usize {
    match scope {
        MailScope::Starred => 0,
        other => mail.directory().shown_unread(other),
    }
}

fn command_row<S: Host>(k: &Kit, mail: &Mail, index: usize, item_key: &str, c: &Command, active: bool) -> El {
    let i = theme::ink(k.dark);
    // The row under the keys in the text's ink, the rest a tone back.
    let ink = if active { i.text } else { i.muted };
    let timed = crate::mail::commands::time_hint(mail.command_verb()).is_some();
    let named = c.label.strip_prefix(mail.command_verb()).filter(|_| !mail.command_verb().is_empty()).unwrap_or(&c.label);
    // A time's choice ("Tomorrow · 8:00 AM"): its words, and when it is at the row's end.
    let (named, when) = match named.split_once(" · ") {
        Some((n, w)) if timed => (n, Some(w)),
        _ => (named, None),
    };
    let mut r = row()
        .key(item_key)
        .role("option")
        .label(c.label.clone())
        .w_full()
        .h(ROW_H)
        .px(16.0)
        .gap(10.0)
        .center_y()
        .radius(theme::depth::inner(theme::depth::SHEET, theme::depth::SHEET_INSET))
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
        // Under a verb standing before the field ("Label as"), each row is the name alone (65).
        .child(text(named.to_owned()).key("cmd-label").font(weight(ty::ROW, 400.0)).color(ink).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden());
    if let Some(when) = when {
        r = r.child(text(when.to_owned()).key("cmd-when").font(weight(ty::ROW, 400.0)).color(if active { i.muted } else { i.faint }).a11y_hidden());
    }
    // A conversation (someone's mail under their name): who it's from before it, and its date.
    if let Event::Activate(Item::Thread(key)) = &c.event
        && let Some(s) = mail.summary(key)
    {
        let who = mail.named_other(s);
        let when = mail.clock().list_date(s.facts.date);
        let subject = crate::words::subject(&s.facts.subject);
        r = row()
            .key(item_key)
            .role("option")
            .label(format!("{who}, {subject}, {when}"))
            .w_full()
            .h(ROW_H)
            .px(16.0)
            .gap(10.0)
            .center_y()
            .radius(theme::depth::inner(theme::depth::SHEET, theme::depth::SHEET_INSET))
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
            .child(text(who).key("conv-who").font(weight(ty::ROW, 400.0)).color(ink).truncate().max_w(200.0).a11y_hidden())
            .child(text(subject).key("conv-subject").font(weight(ty::ROW, 400.0)).color(i.muted).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden())
            .child(text(when).key("conv-when").font(ty::META).color(if active { i.muted } else { i.faint }).a11y_hidden());
    }
    if let Event::SetScope(scope) = &c.event {
        let n = unread_in(mail, scope);
        if n > 0 {
            // Said as the folders' rows say it ("Work, 15 unread"), not shown alone.
            r = r.label(format!("{}, {n} unread", c.label));
            r = r.child(text(n.to_string()).key("cmd-unread").font(ty::META).color(if active { i.muted } else { i.faint }).a11y_hidden());
        }
    }
    // Ticked or not only where the command is a toggle: "Search mail for …" isn't "unchecked" (87).
    if let Some(on) = c.checked {
        r = r.checked(on);
    }
    if c.checked == Some(true) {
        r = r.child(icon(&glyphs::CHECK, 14.0).key("cmd-check").color(i.muted).a11y_hidden());
    }
    if matches!(c.event, Event::Space(crate::mail::spaces::Act::Save)) {
        r = r.child(caps(k, vec![if cfg!(target_os = "macos") { "⌘".into() } else { "Ctrl".into() }, "↵".into()]));
    } else if let Some(chord) = c.chord {
        r = r.shortcut_hint(chord).child(caps(k, chord.split(' ').map(str::to_owned).collect()));
    } else if let Some(key) = c.keys.first() {
        r = r.shortcut_hint(keys::label(key)).child(caps(k, keys::keycaps(key)));
    }
    r = k.interactive(r);
    if active {
        // The row under the keys is lifted, as the list's cursor row is (theme::craft).
        r = theme::craft::lift(r, k.dark, i.cursor);
    }
    r.on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::CommandPick(index), tx))
}

/// Mounts the menu in `layer` while it's open. (The window's kit isn't used: the panel is drawn
/// in the dark look's.)
pub fn command_menu<S: Host>(kit: &Kit, mail: &Mail, query: &TextEdit, layer: &mut Vec<El>) {
    let Overlay::Commands { active, .. } = mail.overlay() else { return };
    let active = *active;
    // In the window's own look, light or dark (it was the dark look's in both, as Superhuman's).
    let k = kit;
    let i = theme::ink(k.dark);
    let commands = mail.filtered_commands();
    let keys = row_keys(&commands);
    let field = TextInput::new(query)
        .plain()
        .large()
        .text_style(QUERY)
        .placeholder(if let Some(hint) = mail.task_placeholder() { hint } else if mail.editing_space() { "Name" } else if mail.command_verb().is_empty() { "Search mail, or type a command" } else { crate::mail::commands::time_hint(mail.command_verb()).unwrap_or("") }.to_owned())
        // The dialog is "Command menu"; the field says what it's for, not the name again (87).
        .label("Search mail, or type a command")
        .active_descendant(Some(keys.get(active).cloned().unwrap_or_else(|| row_key(active))))
        .on_edit(|s: &mut S| s.query_edit())
        .on_change(|s: &mut S, tx: &mut Tx| {
            let text = s.query_edit().text.clone();
            s.send(Event::CommandQuery(text), tx);
        })
        .on_key(|s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
            // A composition (Japanese, Chinese, Korean): the arrows and Tab are the input method's.
            if s.query_edit().is_composing() {
                return true;
            }
            // L held (it opens this as "Label as "), and a held Return, act once (4B2).
            if s.opener_blocks(ev, tx) || (tx.key_repeat() && matches!(ev.key, Key::Enter | Key::Escape)) {
                return true;
            }
            // Tab and Shift-Tab, and ⌃N ⌃P, step as the arrows do, so the keys never leave the field;
            // Page Down and Page Up go a screen's worth, stopping at the ends.
            let ctrl = |c: &str| rune::Chord::parse(c).is_ok_and(|ch| ch.matches(ev));
            let page = |s: &S, by: i32| {
                let n = s.mail().filtered_commands().len() as i32;
                let at = match s.mail().overlay() {
                    Overlay::Commands { active, .. } => *active as i32,
                    _ => 0,
                };
                Event::CommandMove((at + by).clamp(0, (n - 1).max(0)) - at)
            };
            let event = match ev.key {
                Key::Backspace if s.query_edit().text.is_empty() && !s.mail().command_verb().is_empty() => Event::CommandVerbOff,
                Key::Up => Event::CommandMove(-1),
                Key::Down => Event::CommandMove(1),
                Key::Tab if !ev.mods.cmd && !ev.mods.alt && !ev.mods.ctrl => Event::CommandMove(if ev.mods.shift { -1 } else { 1 }),
                _ if ctrl("ctrl+n") => Event::CommandMove(1),
                _ if ctrl("ctrl+p") => Event::CommandMove(-1),
                Key::PageDown => page(s, PAGE),
                Key::PageUp => page(s, -PAGE),
                Key::Enter if s.mail().editing_space() && (ev.mods.cmd || ev.mods.ctrl) => Event::Space(crate::mail::spaces::Act::Save),
                Key::Enter => Event::CommandRun,
                Key::Escape => Event::CloseOverlay,
                _ => return false,
            };
            s.send(event, tx);
            true
        })
        .build(k)
        .key(INPUT_KEY)
        .label(if mail.editing_space() { "Space name".to_owned() } else if mail.command_verb().is_empty() { "Search mail and commands".to_owned() } else { format!("{}…", mail.command_verb().trim_end()) });
    // L and V's verb, fixed before the field ("Label as"): what's typed is only the name.
    let verb = mail.command_verb().trim_end().to_owned();
    let field = if verb.is_empty() {
        field
    } else {
        row().key("command-verb-field").w_full().gap(8.0).center_y().pl(16.0).child(text(verb).font(QUERY).color(i.muted).a11y_hidden()).child(field.grow(1.0).shrink().min_w(0.0))
    };
    // The row under the keys moves at once, as Superhuman's (its fill doesn't fade across).
    let mut list = col().key("command-list").role("listbox").label("Commands").w_full().px(theme::depth::SHEET_INSET).pb(theme::depth::SHEET_INSET).motion(theme::motion::INSTANT);
    let mut group = None;
    for (n, c) in commands.iter().enumerate() {
        // A time's verb is the heading of its choices.
        if group != Some(c.group) && crate::mail::commands::time_hint(mail.command_verb()).is_some() {
            group = Some(c.group);
            list = list.child(el().h(6.0));
        } else if group != Some(c.group) {
            let top = if group.is_none() { 6.0 } else { 14.0 };
            list = list.child(
                row()
                    .key(format!("group-{n}-{}", c.group.name()))
                    .h(26.0 + top)
                    .pt(top)
                    .px(12.0)
                    .center_y()
                    .child(text(if mail.editing_space() { mail.space_prompt().unwrap_or("Inboxes") } else if mail.task_placeholder().is_some() { "Due date" } else { c.group.name() }).font(ty::HEADING).color(i.faint)),
            );
            group = Some(c.group);
            // A question's answer, over the conversations it comes from.
            if c.group == inbox_core::Group::Answer
                && let Some(answer) = crate::parts::answer::block(k, mail)
            {
                list = list.child(answer);
            }
        }
        list = list.child(command_row::<S>(k, mail, n, &keys[n], c, n == active));
    }
    if commands.is_empty() {
        let q = mail.command_query().trim().to_owned();
        // "Go to date …" before a month and year is typed: what it takes.
        // Words after it that aren't a month and year: said so (6W3), not "no match".
        let date_hint = q.to_lowercase().strip_prefix(&crate::mail::commands::DATE_VERB.trim().to_lowercase()).map(|rest| {
            if rest.trim().is_empty() { "Type a month and year, like March 2019".to_owned() } else { "That isn't a date Crypt understands.".to_owned() }
        });
        // "Label as …" or "Move to …" with conversations picked in several accounts: why none
        // is offered (7W1).
        let lower = q.to_lowercase();
        let across = (lower.starts_with("label as") || lower.starts_with("move to")) && mail.picking() && mail.alone_target().is_none() && mail.picks_span_accounts();
        let across = across.then(|| if lower.starts_with("label as") { crate::words::LABEL_ACROSS } else { crate::words::MOVE_ACROSS }.to_owned());
        // "Label as …" for a conversation whose account has no labels to give: why.
        let why = q.to_lowercase().starts_with("label as").then(|| {
            let account = match mail.alone_target().map(|k| crate::mail::Item::Thread(k.clone())).or_else(|| mail.cursor()) {
                Some(crate::mail::Item::Thread(key)) => mail.directory().account(&key.account),
                _ => None,
            }?;
            let rights = crate::mail::dir::Rights::of(account);
            (!rights.label).then(|| {
                if mail.directory().demo() {
                    "The demo mail has no labels.".to_owned()
                } else if rights.read_only() {
                    crate::words::READ_ONLY.to_owned()
                } else {
                    format!("{} has no labels.", account.info.name)
                }
            })
        });
        // "Move to …" for a folder account's conversation it can't move (L opens it there too):
        // why, in folder words.
        let why = why.flatten().or_else(|| {
            if !q.to_lowercase().starts_with("move to") {
                return None;
            }
            let account = match mail.alone_target().map(|k| crate::mail::Item::Thread(k.clone())).or_else(|| mail.cursor()) {
                Some(crate::mail::Item::Thread(key)) => mail.directory().account(&key.account),
                _ => None,
            }?;
            let rights = crate::mail::dir::Rights::of(account);
            (crate::mail::dir::folders(account) && !rights.move_to).then(|| crate::words::cant_move(mail.directory().demo(), rights.read_only(), &account.info.name))
        });
        // New label or Rename with nothing typed yet: what to type, not "no match".
        let why = why.or_else(|| {
            mail.label_for().map(|(_, target)| match target {
                None => "Type the new label's name.".to_owned(),
                Some(_) => "Type the label's new name.".to_owned(),
            })
        });
        // Availability comes before parsing a time: "if no reply" belongs to the verb.
        let why = why.or_else(|| {
            let time = crate::mail::commands::followup_time(&q)?;
            Some(mail.followup_unavailable().map(str::to_owned).unwrap_or_else(|| crate::words::not_a_time(time)))
        });
        let why = why.or_else(|| q.strip_prefix(crate::mail::commands::REMIND_VERB.trim_end()).map(str::trim).filter(|t| !t.is_empty()).map(crate::words::not_a_time));
        let why = why.or_else(|| q.strip_prefix(crate::mail::commands::LATER_VERB.trim_end()).map(str::trim).filter(|t| !t.is_empty()).map(crate::words::not_a_time));
        // Label as, Move to: there's none by that name.
        let why = why.or_else(|| {
            let named = |verb: &str| q.get(..verb.len()).filter(|v| v.eq_ignore_ascii_case(verb)).map(|_| q[verb.len()..].trim().to_owned()).filter(|n| !n.is_empty());
            let folders = match mail.alone_target().map(|k| crate::mail::Item::Thread(k.clone())).or_else(|| mail.cursor()) {
                Some(crate::mail::Item::Thread(key)) => mail.directory().folders(&key.account),
                _ => false,
            };
            named("label as").or_else(|| named("move to")).map(|n| crate::words::no_such_mailbox(folders, &n))
        });
        let words = mail.task_problem().map(str::to_owned).or(date_hint).or(across).or(why).unwrap_or_else(|| format!("No mail or commands match “{q}”"));
        // Under a time's verb, a row's height, so a line here in a result's place leaves the
        // panel as it was.
        let timed = crate::mail::commands::time_hint(mail.command_verb()).is_some();
        if timed {
            list = list.child(el().h(6.0));
        }
        list = list.child(row().w_full().min_h(if timed { ROW_H } else { 44.0 }).py(8.0).px(12.0).center_y().child(text(words).font(ty::ROW).color(i.muted).w_full().min_w(0.0).wrap().max_lines(3)));
    }
    let close = |s: &mut S| s.send_quiet(Event::CloseOverlay);
    // Superhuman's place: its top at the window's middle less 199 pt (a quarter down at 800 pt),
    // never higher than just under the band (a short window's edge would cut through its words),
    // its list stopping above the window's foot (640x440).
    // At the window's top, centred, its top where the split pills' track is (it covers the band's
    // row of controls while it's open), and one height whatever matches: the results scroll
    // inside it, so typing never moves its bottom edge (Ryan, 2026-12-02).
    let window = rune::memo::layout_size("window").map_or(900.0, |[_, h]| h);
    let (_, row_top) = crate::shell::zen::head(window);
    let top = theme::frame::safe()[0].max(0.0) + row_top + 9.0;
    let list_h = (window - top - 65.0 - 24.0).clamp(120.0, 8.0 * ROW_H + 12.0);
    let list_h = if mail.editing_space() || mail.task_placeholder().is_some() {
        list_h.min(32.0 + commands.len().max(1) as f32 * ROW_H + theme::depth::SHEET_INSET)
    } else { list_h };
    let morph = crate::shell::turn::palette_motion() == crate::shell::turn::PaletteMotion::Morph;
    let content = col()
        .key("command-content")
        .w_full()
        .child(
            row()
                .w_full()
                .h(64.0)
                .pl(22.0)
                .pr(16.0)
                .gap(4.0)
                .center_y()
                .instant_changes()
                .child(icon(if mail.editing_space() { &crate::icons::TRAY } else { &glyphs::SEARCH }, 16.0).color(i.faint).a11y_hidden())
                .child(field.grow(1.0)),
        )
        .child(el().h(1.0).w_full().fill(i.rule).a11y_hidden())
        // Named as search's is (68): the list inside it is "Commands".
        .child(col().key("command-scroll").label("Results").w_full().h(list_h).instant_changes().scroll(rune::ScrollSpec { stick_bottom: false }).scroll_edge_fade(20.0).child(list));
    let panel = col()
        .key("command-menu")
        .role("dialog")
        .label("Command menu")
        .w_full()
        .max_w(PANEL_W)
        .radius(theme::depth::SHEET)
        .fill(i.raised)
        .border(1.0, i.edge)
        .clip_rounded(theme::depth::SHEET)
        .modal(true, close)
        .modal_click_outside(true);
    // Its rows land at once as it's typed in (acceptance O8). Morphing, it grows out of the split
    // pills' track (shell/zen.rs tabs), the same shape changing place, size and corners, its
    // words fading in as it arrives; swooping, its layer falls into place (`turn::swoop`).
    let panel = if morph {
        panel.transition(rune::Transition::none()).matched(crate::shell::turn::PALETTE_SURFACE).matched_crop().motion(crate::shell::turn::LIFT).child(crate::shell::turn::lift_content(content))
    } else {
        panel.transition(rune::Transition::none()).child(content)
    };
    let panel = k.elevate(panel, &k.elevation.overlay);
    // Tier 3 takes the keys: the tiers under it step back one clear tone, the mail still in view.
    layer.push(el().key("command-scrim").absolute(0.0, 0.0).w_full().h_full().fill(theme::depth::scrim(k.dark)).transition(rune::Transition::opacity().springs(rune::SpringPair::new(crate::shell::turn::SWOOP_IN, crate::shell::turn::SWOOP_OUT))).a11y_hidden());
    let layer_el = col().key("command-layer").absolute(0.0, 0.0).w_full().h_full().px(16.0).pt(top).items_center();
    let layer_el = if morph { layer_el.transition(rune::Transition::none()) } else { layer_el.transition(crate::shell::turn::swoop()) };
    layer.push(layer_el.child(panel));
}
