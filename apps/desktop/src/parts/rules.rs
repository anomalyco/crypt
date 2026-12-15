//! Settings › Rules and the rule sheet, drawn. The section is the OpenCode pattern (a name row
//! with one action, a note line), then a row a rule with its switch and Edit, then what rules
//! did lately with Undo. The sheet takes the Settings sheet's place (`settings::settings_dialog`):
//! the sentence, the When and Then rows it reads as, what it matches in the inbox now, and the
//! foot's Cancel and Turn on (Save), with Delete rule growing into its confirm in place.

use inbox_api::rules::{self as r, MailKind};
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Checkbox, Kit};

use super::settings::heading;
use crate::host::Host;
use crate::mail::rules::{self as m, Act, Field, Then, When};
use crate::mail::{Event, Mail};
use crate::theme::{self, ty, weight};
use crate::theme::Craft as _;
use crate::words as w;

/// The kind choices' width, so the fields beside them start on one edge.
const CHOICE_W: f32 = 178.0;
/// A rule's On | Off choice in Settings.
const ON_OFF_W: f32 = 120.0;
/// A matched conversation's sender column.
const SENDER_W: f32 = 150.0;

fn send<S: Host>(act: Act) -> impl Fn(&mut S, &mut Tx) + 'static {
    move |s: &mut S, tx: &mut Tx| s.send(Event::Rule(act.clone()), tx)
}

/// ⌘↩ in one of the sheet's fields presses its primary button (the field would take it); a
/// held one presses once.
fn keys<S: Host>(s: &mut S, k: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if k.key == rune::Key::Enter && k.mods.cmd {
        if !tx.key_repeat() {
            s.send(Event::Rule(Act::Primary), tx);
        }
        return true;
    }
    false
}

/// A quiet text button: muted words, or (`strong`) the chip's fill with full ink.
fn button<S: Host>(k: &Kit, key: &str, label: &str, strong: bool, enabled: bool, act: Act) -> El {
    let i = theme::ink(k.dark);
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
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(
            text(label.to_owned())
                .font(if strong { ty::UI_MEDIUM } else { ty::UI })
                .color(if strong { i.text } else { i.muted })
                .a11y_hidden(),
        );
    if strong {
        b = b.craft_key(k.dark);
    }
    if !enabled {
        return b.disabled(true).layer_opacity(0.5);
    }
    k.interactive(b).on_press_tx(send::<S>(act))
}

/// The surface's one solid action (Turn on, Save): ink in light, raised with an edge in dark.
fn primary<S: Host>(k: &Kit, label: &str, enabled: bool) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key("rule-primary")
        .role("button")
        .label(label.to_owned())
        .shortcut_hint(crate::words::send_key_hint())
        .h(30.0)
        .px(14.0)
        .center()
        .radius(8.0)
        .craft_primary(k.dark)
        .focusable(enabled)
        .focus_ring(2.0, 2.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(
            text(label.to_owned())
                .font(ty::UI_MEDIUM)
                .color(i.on_primary)
                .a11y_hidden(),
        );
    if !enabled {
        return b.disabled(true).layer_opacity(0.5);
    }
    k.interactive(b).on_press_tx(send::<S>(Act::Primary))
}

/// A field in the box Settings' fields have.
fn boxed(k: &Kit, input: El) -> El {
    let i = theme::ink(k.dark);
    col()
        .grow(1.0)
        .min_w(0.0)
        .h(32.0)
        .px(10.0)
        .justify_center()
        .radius(8.0)
        .border(1.0, i.edge)
        .fill(i.page)
        .child(input)
}

/// One line of words for a row: its own field, placeholder faint.
fn words_field<S: Host>(
    k: &Kit,
    mail: &Mail,
    key: String,
    edit: &rune::TextEdit,
    placeholder: &str,
    label: String,
    field: Field,
) -> El {
    let i = theme::ink(k.dark);
    let input = rune::text_input(edit, ty::UI)
        .key(key)
        .single_line()
        .w_full()
        .color(i.text)
        .placeholder(placeholder.to_owned(), i.faint)
        .caret(i.text, k.selection())
        .label(label)
        .spellcheck(mail.settings().spellcheck && !matches!(field, Field::When(_)))
        .on_edit(move |s: &mut S| s.rule_edit(field))
        .on_input_change(send::<S>(Act::Edited(field)))
        .on_input_key(keys::<S>);
    boxed(k, input)
}

/// A choice that opens its menu at once: its current name and a chevron, as Settings' folder
/// choices are.
fn choice<S: Host>(
    k: &Kit,
    key: String,
    label: String,
    shown: String,
    items: Vec<(String, String, bool)>,
    pick: impl Fn(&str) -> Option<Act> + 'static,
) -> El {
    let i = theme::ink(k.dark);
    let anchor = key.clone();
    let pick = std::rc::Rc::new(pick);
    let b = row()
        .key(key)
        .role("button")
        .label(format!("{label}: {shown}"))
        .w(CHOICE_W)
        .min_w(CHOICE_W)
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
        .child(
            text(shown)
                .font(ty::UI)
                .color(i.text)
                .truncate()
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            icon(&crate::icons::CHEVRON_DOWN, 12.0)
                .color(i.muted)
                .a11y_hidden(),
        )
        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
            use crate::popup::Menu as PopupMenu;
            use rune::PopupItem;
            let mut menu = PopupMenu::new();
            for (id, name, on) in &items {
                menu = menu.item(PopupItem::new(id.as_str(), name.as_str()).checked(*on));
            }
            let pick = pick.clone();
            s.popup_menu(tx, menu, anchor.as_str(), move |s: &mut S, picked, tx| {
                if let Some(act) = picked.and_then(|p| pick(p)) {
                    s.send(Event::Rule(act), tx);
                }
            });
        });
    k.interactive(b)
}

/// A row's small × in a 44 point target.
fn remove<S: Host>(k: &Kit, key: String, label: &str, act: Act) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .size(44.0, 44.0)
        .mr(-12.0)
        .center()
        .radius(8.0)
        .focusable(true)
        .focus_ring(2.0, -6.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(
            icon(&crate::icons::CLOSE, 12.0)
                .color(i.muted)
                .a11y_hidden(),
        )
        .on_press_tx(send::<S>(act));
    k.interactive(b)
}

/// A label over a group of rows ("When", "Then"), in Settings' heading type.
fn label(k: &Kit, key: &str, words: &str) -> El {
    heading(k, key, words)
}

/// A quiet line under the rows: "Add condition", "Add action", its words where the fields' are.
fn add<S: Host>(k: &Kit, key: &str, words: &str, act: Act) -> El {
    row()
        .w_full()
        .px(24.0)
        .pt(2.0)
        .child(button::<S>(k, key, words, false, true, act).ml(-12.0))
}

fn rule_row(key: String, kind: El, value: El, remove: El, field: bool) -> El {
    let head = row().w_full().h(44.0).gap(8.0).center_y();
    if !field {
        return head.key(key).px(24.0).child(kind.shrink().min_w(0.0)).child(el().grow(1.0)).child(remove);
    }
    if theme::frame::width() < 500.0 {
        return col().key(key).w_full().px(24.0).pb(8.0)
            .child(head.child(kind.w(0.0).min_w(0.0).grow(1.0)).child(remove))
            .child(row().w_full().child(value));
    }
    head.key(key).px(24.0).child(kind).child(value).child(remove)
}

fn when_row<S: Host>(k: &Kit, mail: &Mail, at: usize, w: &m::WhenRow) -> El {
    let choices = w.kind.choices();
    let items = choices.iter()
        .map(|x| (x.id(), x.name(), *x == w.kind))
        .collect();
    let kind = choice::<S>(
        k,
        format!("rule-when-{at}-kind"),
        "When".to_owned(),
        w.kind.name(),
        items,
        move |id| choices.iter().find(|x| x.id() == id).map(|&x| Act::SetWhen(at, x)),
    );
    let rest = match w.kind.placeholder() {
        Some(p) => words_field::<S>(
            k,
            mail,
            format!("rule-when-{at}-words"),
            &w.words,
            p,
            w.kind.name(),
            Field::When(at),
        ),
        None if w.kind == When::Is => {
            let items = MailKind::ALL
                .iter()
                .map(|x| (x.bundle().to_owned(), m::kind_name(*x), *x == w.is))
                .collect();
            choice::<S>(
                k,
                format!("rule-when-{at}-is"),
                "Is".to_owned(),
                m::kind_name(w.is),
                items,
                move |id| Some(Act::SetIs(at, MailKind::from_bundle(id))),
            )
            .w(0.0)
            .min_w(0.0)
            .grow(1.0)
        }
        None => el().grow(1.0),
    };
    let remove = remove::<S>(k, format!("rule-when-{at}-remove"), "Remove condition", Act::RemoveWhen(at));
    rule_row(format!("rule-when-{at}"), kind, rest, remove, w.kind.placeholder().is_some() || w.kind == When::Is)
}

fn then_row<S: Host>(k: &Kit, mail: &Mail, at: usize, t: &m::ThenRow) -> El {
    let single = mail.rules().sheet.as_ref().and_then(|s| s.kept.as_ref()).is_some_and(|r| r.message_only);
    let items = Then::ALL
        .iter()
        .filter(|t| !single || !matches!(t, Then::Quiet | Then::Important | Then::Remind))
        .map(|x| (x.id().to_owned(), x.name().to_owned(), *x == t.kind))
        .collect();
    let kind = choice::<S>(
        k,
        format!("rule-then-{at}-kind"),
        "Then".to_owned(),
        t.kind.name().to_owned(),
        items,
        move |id| Then::from_id(id).map(|x| Act::SetThen(at, x)),
    );
    let rest = match t.kind.placeholder() {
        Some(p) => words_field::<S>(
            k,
            mail,
            format!("rule-then-{at}-words"),
            &t.words,
            p,
            t.kind.name().to_owned(),
            Field::Then(at),
        ),
        None => el().grow(1.0),
    };
    let remove = remove::<S>(k, format!("rule-then-{at}-remove"), "Remove action", Act::RemoveThen(at));
    rule_row(format!("rule-then-{at}"), kind, rest, remove, t.kind.placeholder().is_some())
}

/// A matched conversation, as the list has it in one line: who, the subject a tone back, the
/// date at the right in tabular figures.
fn match_row(k: &Kit, mail: &Mail, s: &inbox_api::Summary) -> El {
    let i = theme::ink(k.dark);
    let who = if s.lead.is_empty() {
        s.facts.sender.clone()
    } else {
        s.lead.clone()
    };
    let subject = if s.facts.subject.trim().is_empty() {
        "(No subject)".to_owned()
    } else {
        s.facts.subject.clone()
    };
    let date = mail.clock().list_date(s.facts.date);
    let unread = s.facts.unread;
    let sender_width = (theme::frame::width() * 0.25).min(SENDER_W);
    row()
        .key(format!("rule-match-{}:{}", s.key.account, s.key.id))
        .role("listitem")
        .label(format!("{who}, {subject}, {date}"))
        .w_full()
        .h(32.0)
        .px(24.0)
        .gap(12.0)
        .center_y()
        .child(
            text(who)
                .font(if unread {
                    weight(ty::ROW, 510.0)
                } else {
                    ty::ROW
                })
                .color(i.text)
                .w(sender_width)
                .min_w(sender_width)
                .truncate()
                .a11y_hidden(),
        )
        .child(
            text(subject)
                .font(ty::ROW)
                .color(i.muted)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate_fade()
                .a11y_hidden(),
        )
        .child(text(date).font(ty::META).color(i.muted).a11y_hidden())
}

/// The sheet's title.
pub fn title(mail: &Mail) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    if mail.rules().import.is_some() {
        return "Import Thunderbird filters".to_owned();
    }
    if mail.rules().sheet.as_ref().is_some_and(m::Sheet::editing) {
        "Edit rule".to_owned()
    } else {
        "New rule".to_owned()
    }
}

/// The rule sheet's body and foot, in the Settings sheet's place. `height`: the window's.
pub fn sheet<S: Host>(k: &Kit, mail: &Mail, height: f32) -> El {
    let i = theme::ink(k.dark);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(import) = &mail.rules().import {
        return import_sheet::<S>(k, mail, import, height);
    }
    let Some(s) = mail.rules().sheet.as_ref() else {
        return col();
    };
    let mut body = col().key("rule-body").w_full().pt(16.0).pb(12.0);
    if let Some(rule) = &s.kept && rule.message_only {
        let account = rule.account.as_deref().map(|id| mail.directory().account(id)
            .map(account_name).unwrap_or_else(|| id.to_owned())).unwrap_or_else(|| "All accounts".to_owned());
        let title = if rule.name.is_empty() { account } else { format!("{} · {account}", rule.name) };
        body = body.child(note(k, "rule-account", &title));
        body = body.child(note(k, "rule-scope", "Only the matching message."));
    } else {
        if let Some(rule) = &s.kept && !rule.name.is_empty() {
            body = body.child(note(k, "rule-name", &rule.name));
        }
        let mut items = Vec::new();
        if s.members.is_none() {
            items.push(("all".to_owned(), "All accounts".to_owned(), s.account.is_none()));
        }
        for a in mail.find_accounts().filter(|a| s.allows(&a.info.id)) {
            items.push((format!("account:{}", a.info.id), account_name(a), s.account.as_ref() == Some(&a.info.id)));
        }
        let shown = items.iter().find(|(_, _, on)| *on).map(|(_, name, _)| name.clone())
            .unwrap_or_else(|| if s.needs_account() { "Choose an account…" } else { "Account unavailable" }.to_owned());
        let account = choice::<S>(
            k, "rule-account".to_owned(), "Account".to_owned(), shown, items,
            |id| match id {
                "all" => Some(Act::Account(None)),
                _ => Some(Act::Account(Some(id.strip_prefix("account:")?.to_owned()))),
            },
        ).w(0.0).grow(1.0).min_w(0.0).disabled(s.busy);
        body = body.child(row().w_full().px(24.0).pb(10.0).child(account));
    }
    // Imported filters are edited through their structured rows.
    if s.kept.as_ref().is_none_or(|r| r.name.is_empty() || !r.said.is_empty()) {
        // The sentence: every change reads it again, and the rows below are its reading.
        let sentence = rune::text_input(&s.sentence, ty::CONTROL)
            .key(m::SENTENCE)
            .w_full()
            .color(i.text)
            .placeholder(
                "When a receipt arrives, label it Receipts and mark it done",
                i.faint,
            )
            .caret(i.text, k.selection())
            .label("Rule")
            .spellcheck(mail.settings().spellcheck)
            .autofocus()
            .on_edit(|s: &mut S| s.rule_edit(Field::Sentence))
            .on_input_change(send::<S>(Act::Edited(Field::Sentence)))
            // Return is no line break here; ⌘↩ presses Turn on.
            .on_submit(|_s: &mut S, _tx: &mut Tx| {})
            .on_input_key(keys::<S>);
        body = body.child(
            row().w_full().px(24.0).child(
                col()
                    .w_full()
                    .min_h(56.0)
                    .px(12.0)
                    .py(8.0)
                    .radius(8.0)
                    .border(1.0, i.edge)
                    .fill(i.page)
                    .child(sentence),
            ),
        );
    }
    if !s.unread.is_empty() {
        let quoted: Vec<String> = s.unread.iter().map(|u| format!("“{u}”")).collect();
        body = body.child(
            row().key("rule-unread").w_full().px(24.0).pt(6.0).child(
                text(format!(
                    "Not understood: {}. Take it out of the sentence to turn this on.",
                    quoted.join(", ")
                ))
                .font(ty::META)
                .color(i.muted)
                .wrap()
                .w_full(),
            ),
        );
    }
    body = body.child(label(k, "rule-when-label", "When"));
    for (at, w) in s.when.iter().enumerate() {
        body = body.child(when_row::<S>(k, mail, at, w));
    }
    if s.when.iter().any(|w| w.kind == When::Body) {
        body = body.child(note(k, "rule-body-limit", "Checks the first 128,000 characters of downloaded text. For new mail, waits up to 24 hours for the text."));
    }
    body = body.child(add::<S>(k, "rule-add-when", "Add condition", Act::AddWhen));
    body = body.child(label(k, "rule-then-label", "Then"));
    for (at, t) in s.then.iter().enumerate() {
        body = body.child(then_row::<S>(k, mail, at, t));
    }
    body = body.child(add::<S>(k, "rule-add-then", "Add action", Act::AddThen));
    // What it matches now: nothing until the first answer, then the last one until the next.
    if let Some(found) = &s.matches {
        body = body.child(
            row()
                .key("rule-matches")
                .w_full()
                .px(24.0)
                .pt(16.0)
                .pb(4.0)
                .role("status")
                .child(
                    text(m::matches_line(found))
                        .font(ty::UI)
                        .color(i.muted)
                        .wrap()
                        .w_full(),
                ),
        );
        let mut rows = col().key("rule-match-rows").w_full().role("list");
        for summary in &s.rows {
            rows = rows.child(match_row(k, mail, summary));
        }
        body = body.child(rows);
        if s.offer_existing() {
            let words = m::also_line(found.total);
            let also = s.also;
            // The kit's box, its words in Settings' own type beside it; the whole line presses it.
            let b = Checkbox::new(also)
                .on_toggle_tx(move |s: &mut S, tx: &mut Tx| {
                    s.send(Event::Rule(Act::Also(!also)), tx)
                })
                .build(k)
                .key("rule-also")
                .label(words.clone())
                .cursor(rune::Cursor::Pointer)
                .child(text(words).font(ty::UI).color(i.text).a11y_hidden());
            body = body.child(row().w_full().px(24.0).pt(10.0).child(b));
        }
    }
    pinned(k, mail, height, body, foot::<S>(k, mail, s))
}

fn pinned(k: &Kit, mail: &Mail, height: f32, body: El, foot: El) -> El {
    let i = theme::ink(k.dark);
    let top = if height < 760.0 { 24.0 } else { 64.0 };
    let room = (height - top - 24.0 - 57.0 - 66.0).max(120.0);
    col()
        .key("rule-pinned")
        .w_full()
        .child(
            col()
                .key("rule-scroll")
                .label(title(mail))
                .w_full()
                .max_h(room)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(16.0)
                .child(body),
        )
        .child(el().h(1.0).w_full().fill(i.rule).a11y_hidden())
        .child(foot)
}

fn foot<S: Host>(k: &Kit, mail: &Mail, s: &m::Sheet) -> El {
    let i = theme::ink(k.dark);
    let foot = row()
        .key("rule-foot")
        .w_full()
        .px(24.0)
        .pt(10.0)
        .pb(16.0)
        .gap(8.0)
        .center_y()
        .motion(theme::motion::STANDARD);
    // Delete rule grown into its confirm: the foot's surface a dim red, one line, Cancel and a
    // red Delete.
    if s.confirm {
        let delete = row()
            .key("rule-delete-confirm")
            .role("button")
            .label("Delete")
            .h(30.0)
            .px(12.0)
            .center()
            .radius(8.0)
            .fill(k.c.danger.icon)
            .focusable(!s.busy)
            .focus_ring(2.0, 1.0, i.accent)
            .cursor(rune::Cursor::Pointer)
            .child(
                text("Delete")
                    .font(ty::UI_MEDIUM)
                    .color(rune::Color::WHITE)
                    .a11y_hidden(),
            );
        let delete = k.interactive(delete).on_press_tx(send::<S>(Act::Delete));
        return foot
            .fill(k.alpha(k.c.danger.icon, if k.dark { 0.14 } else { 0.08 }))
            .child(
                text("Delete this rule?")
                    .key("rule-delete-question")
                    .font(ty::UI)
                    .color(i.text)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .role("status"),
            )
            .child(button::<S>(
                k,
                "rule-delete-cancel",
                "Cancel",
                true,
                true,
                Act::AskDelete(false),
            ))
            .child(delete);
    }
    let left = s.editing().then(|| {
        button::<S>(
            k,
            "rule-delete",
            if theme::frame::width() < 370.0 { "Delete" } else { "Delete rule" },
            false,
            !s.busy,
            Act::AskDelete(true),
        )
        .ml(-12.0)
    });
    let clock = *mail.clock();
    let rule = s.rule();
    let problem = s
        .problem
        .map(|p| m::problem_words(p, &rule, |w| clock.parse_when(w).is_some()))
        .or_else(|| s.refused.then(|| m::REFUSED.to_owned()));
    let words = text(problem.unwrap_or_default())
        .key("rule-problem")
        .font(ty::UI)
        .color(k.c.danger.fg)
        .wrap()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .role("alert");
    let cancel = {
        let b = row()
            .key("rule-cancel")
            .role("button")
            .label("Cancel")
            .h(30.0)
            .px(12.0)
            .center()
            .radius(8.0)
            .craft_key(k.dark)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .child(
                text("Cancel")
                    .font(ty::UI_MEDIUM)
                    .color(i.text)
                    .a11y_hidden(),
            );
        k.interactive(b)
            .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::CloseOverlay, tx))
    };
    foot.children(left)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .min_h(30.0)
                .center_y()
                .child(words),
        )
        .child(cancel)
        .child(primary::<S>(
            k,
            if s.editing() { "Save" } else { "Turn on" },
            !s.busy && !s.needs_account() && s.unread.is_empty(),
        ))
}

/// One quiet line in the section, as OpenCode's are.
fn note(k: &Kit, key: &str, words: &str) -> El {
    let i = theme::ink(k.dark);
    row()
        .key(key.to_owned())
        .w_full()
        .min_h(22.0)
        .px(24.0)
        .pb(4.0)
        .child(
            text(words.to_owned())
                .font(ty::META)
                .color(i.muted)
                .wrap()
                .shrink(),
        )
}

#[cfg(not(target_arch = "wasm32"))]
fn import_button<S: Host>(k: &Kit) -> El {
    let b = button::<S>(k, "rule-import", "Import…", false, true, Act::ImportFile(None))
        .label("Import Thunderbird filters")
        .help("Import Thunderbird filters");
    b.on_press_tx(|_: &mut S, tx: &mut Tx| {
        let options = rune::FileDialogOptions {
            title: "Choose Thunderbird’s msgFilterRules.dat".to_owned(),
            directory: None,
            file_name: None,
            filters: vec![("Thunderbird filters".to_owned(), vec!["dat".to_owned()])],
        };
        tx.open_file(options, |s: &mut S, result: rune::FileDialogResult, tx: &mut Tx| {
            if !matches!(result, Ok(None)) {
                s.send(Event::Rule(Act::ImportFile(result.ok().flatten())), tx);
            }
        });
    })
}

fn account_name(a: &inbox_api::Account) -> String {
    match &a.info.address {
        Some(address) if crate::mail::dir::line_name(a) == address => address.clone(),
        Some(address) if !address.eq_ignore_ascii_case(&a.info.name) => format!("{} · {address}", a.info.name),
        _ => a.info.name.clone(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn import_sheet<S: Host>(k: &Kit, mail: &Mail, import: &m::Import, height: f32) -> El {
    let i = theme::ink(k.dark);
    let mut body = col().key("import-body").w_full().py(12.0);
    let mut count = 0;
    let selected = import.account(mail);
    match &import.loaded {
        None => body = body.child(note(k, "import-reading", "Reading filters…")),
        Some(Err(error)) => body = body.child(note(k, "import-error", error)),
        Some(Ok(_)) => {
            let items = mail.find_accounts().map(|a|
                (a.info.id.clone(), account_name(a), Some(&a.info.id) == import.account.as_ref())
            ).collect();
            let account = choice::<S>(
                k, "import-account".to_owned(), "Account".to_owned(),
                selected.map(account_name).unwrap_or_else(|| "Choose an account".to_owned()),
                items, |id| Some(Act::ImportAccount(id.to_owned())),
            ).w(0.0).grow(1.0).min_w(0.0).disabled(import.saving);
            body = body.child(row().w_full().px(24.0).pb(10.0).child(account));
            let review = import.review(mail);
            let skipped = review.iter().filter(|(_, rule)| rule.is_err()).count();
            count = review.iter().filter(|(f, rule)| f.selected && rule.is_ok()).count();
            let hint = if import.failed {
                "Couldn’t import these rules. Try again.".to_owned()
            } else if mail.find_accounts().next().is_none() {
                "Add an account first.".to_owned()
            } else if skipped == review.len() {
                "No filters to import.".to_owned()
            } else if skipped == 0 {
                "Imported rules stay off until you turn them on.".to_owned()
            } else {
                format!("{skipped} skipped. Imported rules stay off until you turn them on.")
            };
            body = body.child(note(k, "import-status", &hint));
            for (index, (filter, result)) in review.iter().take(import.shown).enumerate() {
                let detail = match result {
                    Ok(r) => r::summary(&r.when, &r.then),
                    Err(reason) => format!("Skipped · {reason}"),
                };
                let info = col().grow(1.0).shrink().min_w(0.0).gap(3.0)
                    .child(text(filter.name.clone()).font(ty::UI_MEDIUM).color(if result.is_ok() { i.text } else { i.muted }).truncate_fade().w_full())
                    .child(text(detail.clone()).font(ty::META).color(i.muted).wrap_anywhere().w_full())
                    .a11y_hidden();
                let name = format!("{}. {detail}", filter.name);
                let item = if result.is_ok() {
                    Checkbox::new(filter.selected)
                        .on_toggle_tx(send::<S>(Act::ImportToggle(index)))
                        .build(k).cursor(rune::Cursor::Pointer).disabled(import.saving)
                } else {
                    row().role("listitem").pl(24.0)
                };
                body = body.child(row().w_full().px(24.0).py(5.0).child(
                    item.key(format!("import-filter-{index}")).label(name).min_h(40.0).w_full().center_y().child(info),
                ));
            }
            if review.len() > import.shown {
                body = body.child(row().w_full().px(12.0).child(button::<S>(
                    k, "import-more", "Show more", false, !import.saving, Act::MoreFilters,
                )));
            }
        }
    }
    let ok = count != 0 && selected.is_some() && mail.rules().kept.is_some() && !import.saving;
    let action = if import.saving { "Importing…".to_owned() } else if count == 0 || selected.is_none() { "Import".to_owned() } else { format!("Import {count}") };
    let foot = row().w_full().px(24.0).pt(10.0).pb(16.0).gap(8.0).center_y()
        .child(el().grow(1.0))
        .child(button::<S>(k, "import-cancel", if count == 0 { "Back" } else { "Cancel" }, false, !import.saving, Act::CancelImport))
        .child(primary::<S>(k, &action, ok));
    pinned(k, mail, height, body, foot)
}

/// Settings › Rules.
pub fn section<S: Host>(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let rules = mail.rules();
    let buttons = row().center_y().gap(4.0);
    #[cfg(not(target_arch = "wasm32"))]
    let buttons = buttons.child(import_button::<S>(k));
    let mut c = col().key("rules-section").w_full().gap(2.0).child(
        row()
            .key(m::SECTION)
            .w_full()
            .h(48.0)
            .px(24.0)
            .gap(16.0)
            .center_y()
            .justify_between()
            .child(text("Rules").font(ty::CONTROL).color(i.text))
            .child(buttons.child(button::<S>(
                k,
                "rule-new",
                "New rule",
                true,
                true,
                Act::New(String::new()),
            ))),
    );
    if let Some(issue) = rules.issue {
        c = c.child(note(k, "rule-issue", issue).role("alert").label(issue));
    }
    // Nothing until the engine has said, so "no rules" never shows over rules kept.
    let Some(kept) = rules.kept.as_ref() else {
        return c;
    };
    let compact = theme::frame::width() < 500.0;
    let cold = rules.rule(r::COLD_SALES_TEMPLATE_ID);
    let cold_on = cold.is_some_and(|r| r.on);
    let mut actions = row().gap(4.0).center_y();
    if cold.is_some() {
        actions = actions.child(super::bar::button::<S>(
            k, "rule-view-sales", "View sales", false,
            row().px(10.0).child(text("View sales").font(ty::UI).color(i.muted).a11y_hidden()),
            Event::FindWith("is:sales".into()),
        ));
    }
    actions = actions.child(button::<S>(
        k, "rule-template-cold-sales-toggle", if cold_on { "Turn off" } else { "Turn on" },
        cold_on, true, Act::ToggleColdSales,
    ));
    let cold_row = if compact { col().gap(3.0).items_start() } else { row().gap(12.0).center_y().justify_between() };
    c = c.child(cold_row
        .key("rule-template-cold-sales")
        .role("listitem")
        .label(if cold_on { "Quiet cold sales outreach, on" } else { "Quiet cold sales outreach, off" })
        .w_full().min_h(44.0).px(24.0)
        .child(col().grow(1.0).shrink().min_w(0.0).gap(2.0)
            .child(text("Quiet cold sales outreach").font(ty::CONTROL).color(i.text).wrap().a11y_hidden())
            .child(text("File new pitches under Sales in Other.").font(ty::META).color(i.muted).wrap().a11y_hidden()))
        .child(if compact { actions.ml(-10.0) } else { actions }));
    let expire = rules.rule(r::EXPIRED_OFFERS_ID).is_some_and(|r| r.on);
    let actions = row().gap(4.0).center_y()
        .child(super::bar::button::<S>(
            k, "rule-review-expired", "Review expired offers", false,
            row().px(10.0).child(text("Review").font(ty::UI).color(i.muted).a11y_hidden()),
            Event::FindWith("is:expired".into()),
        ))
        .child(button::<S>(
            k, "rule-expired-toggle", if expire { "Turn off" } else { "Turn on" },
            expire, true, Act::ToggleExpiredOffers,
        ));
    let expire_row = if compact { col().gap(3.0).items_start() } else { row().gap(12.0).center_y().justify_between() };
    c = c.child(expire_row
        .key("rule-expired-offers")
        .role("listitem")
        .label(if expire { "Trash expired offers, on" } else { "Trash expired offers, off" })
        .w_full().min_h(44.0).px(24.0).py(6.0)
        .child(col().grow(1.0).shrink().min_w(0.0).gap(2.0)
            .child(text("Trash expired offers").font(ty::CONTROL).color(i.text).wrap().a11y_hidden())
            .child(text("New, unopened promotions only. Wait a full day past the date in the subject.").font(ty::META).color(i.muted).wrap()))
        .child(if compact { actions.ml(-10.0) } else { actions }));
    let mut custom = kept.rules.iter().filter(|r| !matches!(r.id.as_str(), r::COLD_SALES_TEMPLATE_ID | r::EXPIRED_OFFERS_ID)).peekable();
    if custom.peek().is_none() {
        c = c.child(note(
            k,
            "rules-none",
            "Rules act on new mail as it arrives. Anything one does can be undone here.",
        ));
    }
    let mut list = col().key("rule-list").w_full().px(12.0).role("list");
    for rule in custom {
        let desc = r::summary(&rule.when, &rule.then);
        let account = rule.account.as_deref().map(|id| mail.directory().account(id).map(|a| a.info.name.clone()).unwrap_or_else(|| id.to_owned()));
        let title = match (rule.name.is_empty(), account) {
            (false, Some(a)) => format!("{} · {a}", rule.name),
            (false, None) => rule.name.clone(),
            (true, Some(a)) => a,
            (true, None) => String::new(),
        };
        let summary = if title.is_empty() { desc.clone() } else { format!("{title}: {desc}") };
        let id = rule.id.clone();
        let content = col().w_full().gap(3.0).a11y_hidden()
            .children((!title.is_empty()).then(|| text(title.clone()).font(ty::UI_MEDIUM).color(i.text).wrap_anywhere().w_full()))
            .child(text(desc).font(if title.is_empty() { ty::UI } else { ty::META })
                .color(if rule.on { i.text } else { i.muted }).wrap_anywhere().max_lines(3).w_full());
        let words = row()
            .key(format!("rule-{}-summary", rule.id))
            .role("button")
            .label(format!("Edit rule: {summary}"))
            .help(summary.clone())
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .py(6.0)
            .min_h(if title.is_empty() { 36.0 } else { 50.0 })
            .px(12.0)
            .center_y()
            .radius(8.0)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .child(content)
            .on_press_tx(send::<S>(Act::Edit(id.clone())));
        // On or off, as Settings' other two-way choices are (Bundles, Remote access).
        let on = rule.on;
        let flip = id.clone();
        let toggle = theme::Segmented::new(&["On", "Off"], Some(usize::from(!on)))
            .label(summary.clone())
            .width(Some(if compact { 90.0 } else { ON_OFF_W }))
            .on_pick(move |s: &mut S, n: usize, tx: &mut Tx| {
                if (n == 0) != on {
                    s.send(Event::Rule(Act::Toggle(flip.clone())), tx);
                }
            })
            .build(k)
            .key(format!("rule-{}-on", rule.id));
        list = list.child(
            row()
                .key(format!("rule-{}", rule.id))
                .role("listitem")
                .label(summary)
                .w_full()
                .min_h(44.0)
                .gap(8.0)
                .center_y()
                .child(k.interactive(words))
                .child(toggle)
                .children((!compact).then(|| button::<S>(
                    k,
                    &format!("rule-{}-edit", rule.id),
                    "Edit",
                    false,
                    true,
                    Act::Edit(id),
                ))),
        );
    }
    c = c.child(list);
    if kept.runs.is_empty() {
        return c;
    }
    c = c.child(heading(k, "rules-recently", "Recently"));
    let mut runs = col().key("rule-runs").w_full().pb(8.0).role("list");
    // Every run that can still be undone, and the newest five that can't.
    let mut older = 0;
    for run in &kept.runs {
        if !run.undoable {
            older += 1;
            if older > m::SHOWN {
                continue;
            }
        }
        let subject = if run.conversations > 1 {
            w::plural_grouped(
                run.conversations,
                "{n} conversation",
                "{n} conversations",
            )
        } else if run.subject.trim().is_empty() {
            "(No subject)".to_owned()
        } else {
            run.subject.clone()
        };
        let line = format!(
            "{} · {subject} · {}",
            m::did_line(&run.did),
            mail.clock().list_date(run.at_ms)
        );
        let end = if run.undoable {
            Some(
                button::<S>(
                    k,
                    &format!("rule-run-{}-undo", run.seq),
                    "Undo",
                    false,
                    true,
                    Act::Undo(run.seq),
                )
                .mr(-12.0),
            )
        } else if run.undone {
            Some(text("Undone").font(ty::UI).color(i.faint))
        } else {
            None
        };
        runs = runs.child(
            row()
                .key(format!("rule-run-{}", run.seq))
                .role("listitem")
                .label(line.clone())
                .w_full()
                .h(36.0)
                .px(24.0)
                .gap(12.0)
                .center_y()
                .child(
                    text(line)
                        .font(ty::UI)
                        .color(i.text)
                        .truncate_fade()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .a11y_hidden(),
                )
                .children(end),
        );
    }
    c.child(runs)
}
