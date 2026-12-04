//! The command menu (⌘K, Ctrl+K elsewhere): every command for the current state, searchable,
//! each with its keys beside it as keycaps. Superhuman's palette's geometry (spec.md 3.1) in
//! Crypt's face: Crypt's dark raised panel in both appearances (the dark look's inks), 680 pt
//! wide, its top at the window's middle less 199, nothing dimmed behind it, shown and gone at
//! once; at the root the field comes first, 16 under the panel's top; a sub-view (Remind me,
//! Label, Move, Saved replies, Send later) has a header with a glyph and its name over a hairline. The
//! field in 21/28 (no bar at its edge: the caret says it has the keys); 60 pt rows overlapping by
//! 8 (a 52 pt pitch) in 16/20, muted at rest, the one under the keys in the text's tone on the
//! list cursor's fill, each with its glyph before it and its keys as keycaps at its end; the list
//! at most 244 tall. Going to an account shows its unread count.

use std::collections::HashMap;

use inbox_core::{Group, MailScope};
use rune::{Color, El, Icon, Key, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, glyphs};

use crate::host::Host;
use crate::icons;
use crate::mail::commands::Command;
use crate::mail::{Event, Item, Mail, Overlay};
use crate::keys;
use crate::parts::keycap;
use crate::theme::{self, ty};

/// The search field's key.
pub const INPUT_KEY: &str = "command-input";
/// Rows Page Down and Page Up go by.
const PAGE: i32 = 8;
/// A row's pitch: Superhuman's 60 pt rows (padding 20 / 36) overlapping by 8.
const ROW_H: f32 = 52.0;
const ROW_FILL: f32 = 60.0;
/// The panel's width (Superhuman's 680).
const PANEL_W: f32 = 680.0;
/// The panel's 1 pt border, white at this alpha: OpenCode's border-base in dark.
const EDGE: f32 = 0.195;
/// The header's, the field's and the rows' side padding (Superhuman's 36).
const SIDE: f32 = 36.0;
/// The list's most height before it scrolls (Superhuman's 244).
const LIST_MAX: f32 = 244.0;
/// A row's glyph and the room after it (Superhuman's 20 and 13); the header's title stands 33
/// after its glyph.
const GLYPH: f32 = 20.0;
const GLYPH_GAP: f32 = 13.0;
const TITLE_GAP: f32 = 33.0;
/// A sub-view's name and its glyph: white at 70%, raised where AA needs it.
const SEVENTY: f32 = 0.70;
/// Words and glyphs at rest, and a description under the keys: the text's muted tone (white at
/// 65%), raised where AA needs it.
const MUTED: f32 = 0.65;

fn encode(c: f32) -> f32 {
    if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// `top` (straight alpha) laid on the opaque `ground`, blended in sRGB as Rune's windows draw it.
fn over(top: Color, ground: Color) -> Color {
    let blend = |t: f32, g: f32| rune::color::srgb_decode(top.a * encode(t) + (1.0 - top.a) * encode(g));
    Color { r: blend(top.r, ground.r), g: blend(top.g, ground.g), b: blend(top.b, ground.b), a: 1.0 }
}

/// White at `a` over an opaque `ground`, blended in sRGB as Rune's windows draw it.
fn white_over(ground: Color, a: f32) -> Color {
    let blend = |g: f32| {
        let s = encode(g);
        rune::color::srgb_decode(s + a * (1.0 - s))
    };
    Color { r: blend(ground.r), g: blend(ground.g), b: blend(ground.b), a: 1.0 }
}

fn luminance(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// WCAG's contrast ratio between two opaque colours.
fn contrast(a: Color, b: Color) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// White at the least alpha from `from` up that holds `ratio` on `ground`.
fn white_holding(ground: Color, from: f32, ratio: f32) -> Color {
    let mut a = from;
    while a < 1.0 && contrast(white_over(ground, a), ground) < ratio {
        a += 0.01;
    }
    Color::WHITE.alpha(a.min(1.0))
}

/// The panel's colours this frame, from the dark look's inks: its fill (`raised`), the row under
/// the keys (`list_cursor`), keycaps (`chip`), and the tones on them (each checked against its
/// ground: text 4.5:1, glyphs 3:1).
#[derive(Clone, Copy)]
struct Tones {
    fill: Color,
    key: Color,
    /// A sub-view's name, and words at rest (a row's title, its description, the placeholder).
    title: Color,
    rest: Color,
    /// Glyphs at rest.
    glyph: Color,
    /// Under the keys: the row's title, its description.
    on: Color,
    on_quiet: Color,
}

fn tones(k: &Kit) -> Tones {
    let look = theme::look();
    // The dark look's inks (`k` is its kit), in either appearance.
    let i = theme::ink(k.dark);
    let fill = over(i.raised, Color::BLACK);
    let lit = over(i.list_cursor, fill);
    // Increase Contrast: every tone a step further.
    let up = if look.contrast { 0.1 } else { 0.0 };
    Tones {
        fill,
        key: i.chip,
        title: white_holding(fill, SEVENTY + up, 4.5),
        rest: white_holding(fill, MUTED + up, 4.5),
        glyph: white_holding(fill, MUTED + up, 3.0),
        on: white_holding(lit, if look.contrast { 0.96 } else { 0.90 }, 4.5),
        on_quiet: white_holding(lit, MUTED + up, 4.5),
    }
}

/// A sub-view's name while one is open (a verb stands before the field, or only snippets are
/// listed); none at the menu's root, which has no title line.
fn title(mail: &Mail, commands: &[Command]) -> Option<String> {
    let verb = mail.command_verb().trim_end();
    if verb.is_empty() {
        return (!commands.is_empty() && commands.iter().all(|c| matches!(c.event, Event::Snippet(_)))).then(|| crate::words::SNIPPETS.to_owned());
    }
    Some(
        match verb {
            "Label as" => "Label",
            "Move to" => "Move",
            crate::words::INSERT_SNIPPET => crate::words::SNIPPETS,
            other => other,
        }
        .to_owned(),
    )
}

/// A command's glyph: what it does, else its group's.
fn glyph_of(c: &Command) -> &'static Icon {
    fn of(e: &Event, group: Group) -> &'static Icon {
        match e {
            Event::Bound(_, inner) | Event::Alone(_, inner) => of(inner, group),
            Event::Archive | Event::ArchiveItem(_) => &icons::ARCHIVE,
            Event::Unarchive => &icons::TRAY,
            Event::Delete => &icons::TRASH,
            Event::Spam(_) => &icons::SPAM,
            Event::ToggleStar => &glyphs::STAR,
            Event::ToggleRead => &icons::ENVELOPE_OPEN,
            Event::Remind(_) | Event::FollowUp(_) | Event::SendLater(_) => &icons::CLOCK,
            Event::CommandsWith(v) if v.starts_with("Label") || v.starts_with(crate::mail::NEW_LABEL_VERB) => &icons::TAG,
            Event::CommandsWith(v) if v.starts_with("Move") => &glyphs::FOLDER,
            Event::CommandsWith(v) if v.as_str() == crate::mail::commands::DATE_VERB => &icons::CALENDAR,
            Event::CommandsWith(_) => &icons::CLOCK,
            Event::Label { .. } => &icons::TAG,
            Event::MoveTo(_) => &glyphs::FOLDER,
            Event::Compose(_) => &icons::COMPOSE,
            Event::OpenReply => &icons::REPLY,
            Event::Activate(Item::Thread(_)) => &icons::ENVELOPE,
            Event::SetScope(_) | Event::Go(_) => &icons::TRAY,
            Event::OpenSettings | Event::OpenSettingsAt(_) => &icons::SLIDERS,
            Event::Snippet(_) => &icons::DRAFT,
            Event::GoToDate { .. } => &icons::CALENDAR,
            Event::Undo => &icons::RETRY,
            _ => match group {
                Group::Mail | Group::Answer | Group::Conversation => &icons::ENVELOPE,
                Group::Move => &glyphs::FOLDER,
                Group::GoTo => &icons::TRAY,
                Group::SignIn => &icons::ENVELOPE_OPEN,
                Group::Layout | Group::Density | Group::Appearance | Group::Settings => &icons::SLIDERS,
            },
        }
    }
    of(&c.event, c.group)
}

/// Keys as keycaps at a row's end: each cap of a key ("⌘", "K"), or each key of a pair ("G",
/// "O"). A phone or a touch screen has no keys to show.
fn caps(k: &Kit, keys: Vec<String>, fill: Color) -> El {
    if theme::frame::touch() {
        return el();
    }
    let mut r = row().key("cmd-shortcut").gap(4.0).center_y().a11y_hidden();
    for cap in keys {
        r = r.child(keycap::chip_on(k, &cap, fill));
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

/// A row: 60 tall with 20 / 36 padding, 8 of it under the next (a 52 pt pitch); the one under
/// the keys on the list cursor's fill, full width and square. The pointer's row takes the kit's
/// hover.
fn row_base(k: &Kit, key: &str, label: String, active: bool) -> El {
    let r = row()
        .key(key.to_owned())
        .role("option")
        .label(label)
        .w_full()
        .min_h(ROW_FILL)
        .py((ROW_FILL - 20.0) / 2.0)
        .px(SIDE)
        .my(-(ROW_FILL - ROW_H) / 2.0)
        .gap(10.0)
        .center_y()
        .cursor(rune::Cursor::Pointer);
    if active { r.fill(theme::ink(k.dark).list_cursor) } else { r.hover(theme::ink(k.dark).hover).hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT) }
}

#[allow(clippy::too_many_arguments)]
fn command_row<S: Host>(k: &Kit, mail: &Mail, index: usize, item_key: &str, c: &Command, active: bool, t: &Tones) -> El {
    // The row under the keys in the text's ink, the rest at the quiet tone that holds AA.
    let ink = if active { t.on } else { t.rest };
    let quiet = if active { t.on_quiet } else { t.rest };
    let glyph = icon(glyph_of(c), GLYPH).key("cmd-glyph").color(if active { Color::WHITE } else { t.glyph }).mr(GLYPH_GAP - 10.0).a11y_hidden();
    let timed = crate::mail::commands::time_hint(mail.command_verb()).is_some();
    let named = c.label.strip_prefix(mail.command_verb()).filter(|_| !mail.command_verb().is_empty()).unwrap_or(&c.label);
    // A time's choice ("Tomorrow · 8:00 AM"): its words, and when it is at the row's end.
    let (named, when) = match named.split_once(" · ") {
        Some((n, w)) if timed => (n, Some(w)),
        _ => (named, None),
    };
    // Under a verb standing before the field ("Label as"), each row is the name alone (65).
    let mut r = row_base(k, item_key, c.label.clone(), active)
        .child(glyph)
        .child(text(named.to_owned()).key("cmd-label").font(ty::COMMAND_ROW).color(ink).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden());
    if let Some(when) = when {
        r = r.child(text(when.to_owned()).key("cmd-when").font(ty::COMMAND_DETAIL).color(quiet).a11y_hidden());
    }
    // A conversation (someone's mail under their name): who it's from before it, and its date.
    if let Event::Activate(Item::Thread(key)) = &c.event
        && let Some(s) = mail.summary(key)
    {
        let who = mail.named_other(s);
        let when = mail.clock().list_date(s.facts.date);
        let subject = crate::words::subject(&s.facts.subject);
        r = row_base(k, item_key, format!("{who}, {subject}, {when}"), active)
            .child(icon(&icons::ENVELOPE, GLYPH).key("cmd-glyph").color(if active { Color::WHITE } else { t.glyph }).mr(GLYPH_GAP - 10.0).a11y_hidden())
            .child(text(who).key("conv-who").font(ty::COMMAND_ROW).color(ink).truncate().max_w(200.0).a11y_hidden())
            .child(text(subject).key("conv-subject").font(ty::COMMAND_DETAIL).color(quiet).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden())
            .child(text(when).key("conv-when").font(ty::COMMAND_DETAIL).color(quiet).a11y_hidden());
    }
    if let Event::SetScope(scope) = &c.event {
        let n = unread_in(mail, scope);
        if n > 0 {
            // Said as the folders' rows say it ("Work, 15 unread"), not shown alone.
            r = r.label(format!("{}, {n} unread", c.label));
            r = r.child(text(n.to_string()).key("cmd-unread").font(ty::COMMAND_DETAIL).color(quiet).a11y_hidden());
        }
    }
    // Ticked or not only where the command is a toggle: "Search mail for …" isn't "unchecked" (87).
    if let Some(on) = c.checked {
        r = r.checked(on);
    }
    if c.checked == Some(true) {
        r = r.child(icon(&glyphs::CHECK, 14.0).key("cmd-check").color(quiet).a11y_hidden());
    }
    if let Some(chord) = c.chord {
        r = r.shortcut_hint(chord).child(caps(k, chord.split(' ').map(str::to_owned).collect(), t.key));
    } else if let Some(key) = c.keys.first() {
        r = r.shortcut_hint(keys::label(key)).child(caps(k, keys::keycaps(key), t.key));
    }
    r.on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::CommandPick(index), tx))
}

/// Mounts the menu in `layer` while it's open. (The window's kit isn't used: the panel is drawn
/// in the dark look's.)
pub fn command_menu<S: Host>(_kit: &Kit, mail: &Mail, query: &TextEdit, layer: &mut Vec<El>) {
    let Overlay::Commands { active, .. } = mail.overlay() else { return };
    let active = *active;
    // Crypt's dark raised panel in both appearances: drawn in the dark look's colours.
    let dark = theme::kit_for(theme::Look { dark: true, ..theme::look() });
    let k = &dark;
    let i = theme::ink(k.dark);
    let t = tones(k);
    let commands = mail.filtered_commands();
    let keys = row_keys(&commands);
    let field = rune::text_input(query, ty::COMMAND_INPUT)
        .key(INPUT_KEY)
        .single_line()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .color(t.on)
        .placeholder(if mail.command_verb().is_empty() { "Search mail, or type a command" } else { crate::mail::commands::time_hint(mail.command_verb()).unwrap_or("") }, t.rest)
        // Selected words in the accent, as Superhuman's.
        .caret(t.on, i.accent)
        .label(if mail.command_verb().is_empty() { "Search mail and commands".to_owned() } else { format!("{}…", mail.command_verb().trim_end()) })
        .active_descendant(keys.get(active).cloned().unwrap_or_else(|| row_key(active)))
        .on_edit(|s: &mut S| s.query_edit())
        .on_input_change(|s: &mut S, tx: &mut Tx| {
            let text = s.query_edit().text.clone();
            s.send(Event::CommandQuery(text), tx);
        })
        .on_input_key(|s: &mut S, ev: &rune::KeyEvent, tx: &mut Tx| {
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
                Key::Enter => Event::CommandRun,
                Key::Escape => Event::CloseOverlay,
                _ => return false,
            };
            s.send(event, tx);
            true
        });
    // L and V's verb, fixed before the field ("Label as"): what's typed is only the name.
    let verb = mail.command_verb().trim_end().to_owned();
    let field = if verb.is_empty() {
        field
    } else {
        row().key("command-verb-field").w_full().gap(12.0).center_y().child(text(verb).font(ty::COMMAND_INPUT).color(t.rest).a11y_hidden()).child(field)
    };
    // The row under the keys moves at once, as Superhuman's (its fill doesn't fade across). Room
    // above the first row and under the last for their fills' overlap.
    let lap = (ROW_FILL - ROW_H) / 2.0;
    let mut list = col().key("command-list").role("listbox").label("Commands").w_full().pt(lap).pb(lap).motion(theme::motion::INSTANT);
    let mut group = None;
    for (n, c) in commands.iter().enumerate() {
        // A time's verb is the heading of its choices.
        if group != Some(c.group) && crate::mail::commands::time_hint(mail.command_verb()).is_some() {
            group = Some(c.group);
        } else if group != Some(c.group) {
            // A group's name on the rows' edge, in their description type at the quiet tone.
            let top = if group.is_none() { 12.0 } else { 20.0 };
            list = list.child(
                row()
                    .key(format!("group-{n}-{}", c.group.name()))
                    .h(20.0 + top + 4.0)
                    .pt(top)
                    .pb(4.0)
                    .px(SIDE)
                    .center_y()
                    .child(text(c.group.name()).font(ty::COMMAND_DETAIL).color(t.rest)),
            );
            group = Some(c.group);
            // A question's answer, over the conversations it comes from.
            if c.group == Group::Answer
                && let Some(answer) = crate::parts::answer::block(k, mail, t.on, t.rest)
            {
                list = list.child(answer);
            }
        }
        list = list.child(command_row::<S>(k, mail, n, &keys[n], c, n == active, &t));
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
        // Remind me: the words aren't a time.
        let why = why.or_else(|| q.strip_prefix(crate::mail::commands::FOLLOW_VERB.trim_end()).map(str::trim).filter(|t| !t.is_empty()).map(crate::words::not_a_time));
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
        let words = date_hint.or(across).or(why).unwrap_or_else(|| format!("No mail or commands match “{q}”"));
        // Under a time's verb, a row's height, so a line here in a result's place leaves the
        // panel as it was.
        list = list.child(row().w_full().min_h(ROW_H).py(16.0).px(SIDE).center_y().child(text(words).font(ty::COMMAND_DETAIL).color(t.rest).w_full().min_w(0.0).wrap().max_lines(3)));
    }
    let close = |s: &mut S| s.send_quiet(Event::CloseOverlay);
    // Superhuman's place: its top at the window's middle less 199 pt, never over the traffic
    // lights' strip, its list stopping above the window's foot (640x440).
    let window = rune::memo::layout_size("window").map_or(900.0, |[_, h]| h);
    let safe = theme::frame::safe()[0];
    let top = (safe + window / 2.0 - 199.0).max(safe + theme::LIGHTS);
    // Over the list: 16 of padding, a sub-view's header (20 + 16 + its hairline) and 24 under it,
    // the field's row and 24 under it.
    let named = title(mail, &commands);
    let above = 16.0 + if named.is_some() { 37.0 + 24.0 } else { 0.0 } + 32.0 + 24.0;
    let most = (window - top - above - 16.0).clamp(ROW_H * 2.0, LIST_MAX);
    // A sub-view's name over a hairline; the root has no title line.
    let header = named.map(|named| {
        col()
            .key("command-header")
            .w_full()
            .px(SIDE)
            .child(
                row()
                    .w_full()
                    .pb(16.0)
                    .center_y()
                    .child(icon(&glyphs::SEARCH, GLYPH).color(t.glyph).a11y_hidden())
                    .child(text(named).key("command-title").font(ty::COMMAND_TITLE).color(t.title).ml(TITLE_GAP).truncate().shrink().min_w(0.0).a11y_hidden()),
            )
            .child(el().h(1.0).w_full().fill(i.rule).a11y_hidden())
    });
    // The field's row, its words on the rows' edge: first in the panel at the root, 24 under a
    // sub-view's header. No bar at its edge (contract: no side or edge accent bars): the caret
    // is the sign the keys are here.
    let input = row().key("command-input-row").w_full().h(32.0).mt(if header.is_some() { 24.0 } else { 0.0 }).mb(24.0).px(SIDE).center_y().child(field);
    let panel = col()
        .key("command-menu")
        .role("dialog")
        .label("Command menu")
        .w_full()
        .max_w(PANEL_W)
        .pt(16.0)
        .radius(theme::radius::CARD)
        .fill(t.fill)
        // OpenCode's border-base (white 19.5%): the panel's edge over a card of nearly its colour.
        .border(1.0, Color::WHITE.alpha(EDGE))
        .clip_rounded(theme::radius::CARD)
        // Whole the frame it opens, its rows landing at once as it's typed in, and gone the frame
        // it closes: what it ran shows at once, nothing fading over it (acceptance O8).
        .transition(rune::Transition::none())
        .instant_changes()
        .modal(true, close)
        .modal_click_outside(true)
        .children(header)
        .child(input)
        // Named as search's is (68): the list inside it is "Commands".
        // As tall as its results (the bottom edge snaps to them), up to 244.
        .child(k.scroll_bar(col().key("command-scroll").label("Results").w_full().max_h(most).scroll(rune::ScrollSpec { stick_bottom: false }).child(list)));
    // The shadow goes on a box of its own around the panel: `clip_rounded` clips an element's
    // own shadow with its children, so on the panel it never showed.
    let panel = theme::shadow::apply(col().w_full().max_w(PANEL_W).radius(theme::radius::CARD).transition(rune::Transition::none()), theme::shadow::panel()).child(panel);
    // Nothing dimmed behind it, as Superhuman's palette (the mail stays in view).
    layer.push(col().key("command-layer").absolute(0.0, 0.0).w_full().h_full().px(16.0).pt(top).items_center().transition(rune::Transition::none()).child(panel));
}
