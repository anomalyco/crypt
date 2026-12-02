//! Settings › Rules and the rule sheet, drawn. The section is the OpenCode pattern (a name row
//! with one action, a note line), then a row a rule with its switch and Edit, then what rules
//! did lately with Undo. The sheet takes the Settings sheet's place (`settings::settings_dialog`):
//! the sentence, the When and Then rows it reads as, what it matches in the inbox now, and the
//! foot's Cancel and Turn on (Save), with Delete rule growing into its confirm in place.

use inbox_api::rules::{self as r, MailKind};
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::settings::{checkbox, dialog_button, heading, switch};
use crate::host::Host;
use crate::mail::rules::{self as m, Act, Field, Then, When};
use crate::mail::{Event, Mail};
use crate::theme::{self, ty, weight};
use crate::words as w;

/// The kind choices' width, so the fields beside them start on one edge.
const CHOICE_W: f32 = 150.0;
/// A matched conversation's sender column: 30% of the row (Superhuman's dialog table).
const SENDER_FRAC: f32 = 0.3;
/// A When or Then row: 28 tall, 8 apart.
const ROW_H: f32 = 28.0;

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

/// A word link (Add condition, Add action): 12/20 in the link colour, no box or fill; a ring in
/// `bar` for the keys. As Add account's word links (`accounts::word_link`).
fn link<S: Host>(k: &Kit, key: &str, label: &str, act: Act) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .h(24.0)
        .center_y()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_ring(2.0, 2.0, i.bar)
        .cursor(rune::Cursor::Pointer)
        .child(text(label.to_owned()).font(ty::DIALOG_ROW).color(i.link).a11y_hidden());
    k.interactive(b).on_press_tx(send::<S>(act))
}

/// A field's font: its words at 600 (Superhuman's `.Dialog-input`), the placeholder at 400 (one
/// font a field, so 400 while nothing's typed).
fn field_font(edit: &rune::TextEdit) -> rune::TextStyle {
    weight(ty::DIALOG_ROW, if edit.text.is_empty() { 400.0 } else { 600.0 })
}

/// A field as Superhuman's `.Dialog-input`: no box or fill, a 1 pt underline in `underline`,
/// `bar` while the keys are in it; 8 between the words and the line. Belongs with `settings`'
/// shared dialog pieces.
fn underlined(k: &Kit, input: El, focused: bool) -> El {
    let i = theme::ink(k.dark);
    col()
        .grow(1.0)
        .min_w(0.0)
        .h(ROW_H)
        .pb(8.0)
        .justify_end()
        .border_sides([0.0, 0.0, 1.0, 0.0], if focused { i.bar } else { i.underline })
        .child(input)
}

/// One line of words for a row: its own field, placeholder at the AA floor.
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
    let input = rune::text_input(edit, field_font(edit))
        .key(key)
        .single_line()
        .w_full()
        .color(i.text)
        .placeholder(placeholder.to_owned(), i.faint)
        .caret(i.text, k.selection())
        .label(label)
        .spellcheck(mail.settings().spellcheck)
        .on_edit(move |s: &mut S| s.rule_edit(field))
        .on_input_change(send::<S>(Act::Edited(field)))
        .on_input_key(keys::<S>);
    underlined(k, input, edit.focused)
}

/// A choice that opens its menu at once, as Superhuman's dropdown trigger in a dialog: its value
/// 12/16 with a small caret after it, no box, on a 1 pt underline in `underline`; the keys' sign
/// is Superhuman's keyboard-focus fill (as Settings' folder choices). The menu is the theme's.
/// Belongs with `settings`' shared dialog pieces.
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
        .h(ROW_H)
        .pt(4.0)
        .pb(8.0)
        .gap(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], i.underline)
        .focusable(true)
        .focus_fill(i.selected)
        .no_focus_ring()
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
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
            icon(&crate::icons::CHEVRON_DOWN, 10.0)
                .color(i.glyph)
                .group_color(i.glyph_on)
                .a11y_hidden(),
        )
        .on_press_tx(move |_s: &mut S, tx: &mut Tx| {
            use rune::{PopupItem, PopupMenu};
            let mut menu = PopupMenu::new();
            for (id, name, on) in &items {
                menu = menu.item(PopupItem::new(id.as_str(), name.as_str()).checked(*on));
            }
            let pick = pick.clone();
            tx.popup_menu(menu, anchor.as_str(), move |s: &mut S, picked, tx| {
                if let Some(act) = picked.and_then(|p| pick(p)) {
                    s.send(Event::Rule(act), tx);
                }
            });
        });
    k.interactive(b)
}

/// A row's 12 pt remove glyph at its right, in the glyph tone (`glyph_on` under the pointer), in
/// a target the row's height.
fn remove<S: Host>(k: &Kit, key: String, label: &str, act: Act) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .size(ROW_H, ROW_H)
        .mr(-8.0)
        .center()
        .radius(theme::radius::ROW)
        .focusable(true)
        .focus_ring(2.0, 0.0, i.bar)
        .hover_motion(theme::motion::FADE, theme::motion::FADE)
        .group_color(i.glyph_on)
        .cursor(rune::Cursor::Pointer)
        .child(
            icon(&crate::icons::CLOSE, 12.0)
                .color(i.glyph)
                .a11y_hidden(),
        )
        .on_press_tx(send::<S>(act));
    k.interactive(b)
}

/// A label over a group of rows ("When", "Then"), in Settings' heading type.
fn label(k: &Kit, key: &str, words: &str) -> El {
    heading(k, key, words)
}

/// A word link under the rows: "Add condition", "Add action", on the fields' edge.
fn add<S: Host>(k: &Kit, key: &str, words: &str, act: Act) -> El {
    row()
        .w_full()
        .px(24.0)
        .pt(4.0)
        .child(link::<S>(k, key, words, act))
}

fn when_row<S: Host>(k: &Kit, mail: &Mail, at: usize, w: &m::WhenRow) -> El {
    let items = When::ALL
        .iter()
        .map(|x| (x.id().to_owned(), x.name().to_owned(), *x == w.kind))
        .collect();
    let kind = choice::<S>(
        k,
        format!("rule-when-{at}-kind"),
        "When".to_owned(),
        w.kind.name().to_owned(),
        items,
        move |id| When::from_id(id).map(|x| Act::SetWhen(at, x)),
    );
    let rest = match w.kind.placeholder() {
        Some(p) => words_field::<S>(
            k,
            mail,
            format!("rule-when-{at}-words"),
            &w.words,
            p,
            w.kind.name().to_owned(),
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
    row()
        .key(format!("rule-when-{at}"))
        .w_full()
        .h(ROW_H)
        .px(24.0)
        .gap(16.0)
        .center_y()
        .child(kind)
        .child(rest)
        .child(remove::<S>(
            k,
            format!("rule-when-{at}-remove"),
            "Remove condition",
            Act::RemoveWhen(at),
        ))
}

fn then_row<S: Host>(k: &Kit, mail: &Mail, at: usize, t: &m::ThenRow) -> El {
    let items = Then::ALL
        .iter()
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
    row()
        .key(format!("rule-then-{at}"))
        .w_full()
        .h(ROW_H)
        .px(24.0)
        .gap(16.0)
        .center_y()
        .child(kind)
        .child(rest)
        .child(remove::<S>(
            k,
            format!("rule-then-{at}-remove"),
            "Remove action",
            Act::RemoveThen(at),
        ))
}

/// A matched conversation as a row of Superhuman's dialog table: 12/20 on a 24 pt pitch, the
/// sender at 600 in a 30% column, the subject at 400 a tone back, the date at the quiet tone at
/// the right in tabular figures.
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
    row()
        .key(format!("rule-match-{}:{}", s.key.account, s.key.id))
        .role("listitem")
        .label(format!("{who}, {subject}, {date}"))
        .w_full()
        .h(24.0)
        .px(24.0)
        .center_y()
        .child(
            row().w_frac(SENDER_FRAC).shrink().min_w(0.0).pr(12.0).child(
                text(who)
                    .font(weight(ty::DIALOG_ROW, 600.0))
                    .color(i.strong)
                    .truncate()
                    .shrink()
                    .min_w(0.0)
                    .a11y_hidden(),
            ),
        )
        .child(
            text(subject)
                .font(ty::DIALOG_ROW)
                .color(i.muted)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate_fade()
                .a11y_hidden(),
        )
        .child(text(date).font(ty::DIALOG_ROW.features("'tnum' 1")).color(i.faint).pl(12.0).a11y_hidden())
}

/// The sheet's title.
pub fn title(mail: &Mail) -> String {
    if mail.rules().sheet.as_ref().is_some_and(m::Sheet::editing) {
        "Edit rule".to_owned()
    } else {
        "New rule".to_owned()
    }
}

/// The rule sheet's body and foot, in the Settings sheet's place. `height`: the window's.
pub fn sheet<S: Host>(k: &Kit, mail: &Mail, height: f32) -> El {
    let i = theme::ink(k.dark);
    let Some(s) = mail.rules().sheet.as_ref() else {
        return col();
    };
    let mut body = col().key("rule-body").w_full().pt(4.0).pb(12.0);
    // The sentence: every change reads it again, and the rows below are its reading. A dialog
    // field over lines: no fill or box, the underline under its last line.
    let sentence = rune::text_input(&s.sentence, field_font(&s.sentence))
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
                .min_h(ROW_H)
                .pb(8.0)
                .justify_end()
                .border_sides(
                    [0.0, 0.0, 1.0, 0.0],
                    if s.sentence.focused { i.bar } else { i.underline },
                )
                .child(sentence),
        ),
    );
    if !s.unread.is_empty() {
        let quoted: Vec<String> = s.unread.iter().map(|u| format!("“{u}”")).collect();
        body = body.child(
            row().key("rule-unread").w_full().px(24.0).pt(6.0).child(
                text(format!(
                    "Not understood: {}. Take it out of the sentence to turn this on.",
                    quoted.join(", ")
                ))
                .font(ty::DIALOG_ROW)
                .color(i.muted)
                .wrap()
                .w_full(),
            ),
        );
    }
    body = body.child(label(k, "rule-when-label", "When"));
    let mut whens = col().key("rule-when-rows").w_full().gap(8.0);
    for (at, w) in s.when.iter().enumerate() {
        whens = whens.child(when_row::<S>(k, mail, at, w));
    }
    body = body.child(whens);
    body = body.child(add::<S>(k, "rule-add-when", "Add condition", Act::AddWhen));
    body = body.child(label(k, "rule-then-label", "Then"));
    let mut thens = col().key("rule-then-rows").w_full().gap(8.0);
    for (at, t) in s.then.iter().enumerate() {
        thens = thens.child(then_row::<S>(k, mail, at, t));
    }
    body = body.child(thens);
    body = body.child(add::<S>(k, "rule-add-then", "Add action", Act::AddThen));
    // What it matches now: nothing until the first answer, then the last one until the next.
    if let Some(found) = &s.matches {
        // A section header's line (12/16 at 600, quiet), then the table's rows.
        body = body.child(
            row()
                .key("rule-matches")
                .w_full()
                .px(24.0)
                .pt(20.0)
                .pb(8.0)
                .role("status")
                .child(
                    text(m::matches_line(found))
                        .font(ty::HEADING)
                        .color(i.faint)
                        .wrap()
                        .w_full(),
                ),
        );
        let mut rows = col().key("rule-match-rows").w_full().role("list");
        for summary in &s.rows {
            rows = rows.child(match_row(k, mail, summary));
        }
        body = body.child(rows);
        if !s.editing() && found.total > 0 {
            let words = m::also_line(found.total);
            let also = s.also;
            // The dialogs' checkbox, its words beside it; the whole line presses it.
            let b = checkbox::<S>(k, "rule-also", &words, also, false, move |s: &mut S, tx: &mut Tx| {
                s.send(Event::Rule(Act::Also(!also)), tx)
            });
            body = body.child(row().w_full().px(24.0).pt(12.0).child(b));
        }
    }
    let top = if height < 760.0 { 24.0 } else { 64.0 };
    let room = (height - top - 24.0 - 57.0 - 52.0).max(120.0);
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
        // Superhuman's sticky dialog foot: a hairline over it, its buttons 16 under that.
        .child(el().h(1.0).w_full().fill(i.rule).a11y_hidden())
        .child(foot::<S>(k, mail, s))
}

/// The foot: Delete rule at the left (a tertiary action), what's wrong, then Cancel and Turn on
/// (Save) at the right, the dialog's word buttons; Delete rule grows into its
/// confirm in place (the question, Cancel and Delete).
fn foot<S: Host>(k: &Kit, mail: &Mail, s: &m::Sheet) -> El {
    let i = theme::ink(k.dark);
    let foot = col().key("rule-foot").w_full().px(24.0).pt(16.0).pb(3.0).motion(theme::motion::STANDARD);
    let actions = row().key("rule-actions").w_full().min_h(28.0).gap(8.0).center_y();
    if s.confirm {
        let busy = s.busy;
        let cancel = dialog_button::<S>(k, "rule-delete-cancel", "Cancel", false, true, send::<S>(Act::AskDelete(false)));
        let delete = dialog_button::<S>(k, "rule-delete-confirm", "Delete", true, !busy, send::<S>(Act::Delete)).mr(-12.0);
        return foot.child(
            actions
                .child(
                    text("Delete this rule?")
                        .key("rule-delete-question")
                        .font(ty::DIALOG_ROW)
                        .color(i.text)
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .role("status"),
                )
                .child(cancel)
                .child(delete),
        );
    }
    let left = s.editing().then(|| dialog_button::<S>(k, "rule-delete", "Delete rule", false, !s.busy, send::<S>(Act::AskDelete(true))).ml(-12.0));
    let clock = *mail.clock();
    let rule = s.rule();
    let problem = s
        .problem
        .map(|p| m::problem_words(p, &rule, |w| clock.parse_when(w).is_some()))
        .or_else(|| s.refused.then(|| m::REFUSED.to_owned()));
    // Said where it always was: in the foot's row, before the buttons.
    let words = text(problem.unwrap_or_default())
        .key("rule-problem")
        .font(ty::DIALOG_ROW)
        .color(i.danger)
        .wrap()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .role("alert");
    let cancel = dialog_button::<S>(k, "rule-cancel", "Cancel", false, true, |s: &mut S, tx: &mut Tx| s.send(Event::CloseOverlay, tx));
    let primary = dialog_button::<S>(k, "rule-primary", if s.editing() { "Save" } else { "Turn on" }, true, !s.busy && s.unread.is_empty(), send::<S>(Act::Primary))
        .shortcut_hint(crate::words::send_key_hint())
        .mr(-12.0);
    foot.child(actions.children(left).child(row().grow(1.0).min_w(0.0).min_h(28.0).center_y().child(words)).child(cancel).child(primary))
}

/// Settings › Rules.
pub fn section<S: Host>(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let rules = mail.rules();
    // Its name 12/20 at 600 and New rule, the dialog's primary action, at the row's end.
    let mut c = col().key("rules-section").w_full().child(
        row()
            .key(m::SECTION)
            .w_full()
            .h(44.0)
            .px(24.0)
            .gap(16.0)
            .center_y()
            .justify_between()
            .child(text("Rules").font(weight(ty::DIALOG_ROW, 600.0)).color(i.strong))
            .child(dialog_button::<S>(k, "rule-new", "New rule", true, true, send::<S>(Act::New(String::new()))).mr(-12.0)),
    );
    // Nothing until the engine has said, so "no rules" never shows over rules kept.
    let Some(kept) = rules.kept.as_ref() else {
        return c;
    };
    if kept.rules.is_empty() {
        return c.child(super::settings::note(
            k,
            "rules-none",
            "Rules act on new mail as it arrives. Anything one does can be undone here.",
        ));
    }
    let mut list = col().key("rule-list").w_full().px(12.0).role("list");
    for rule in &kept.rules {
        let summary = r::summary(&rule.when, &rule.then);
        let id = rule.id.clone();
        let words = row()
            .key(format!("rule-{}-summary", rule.id))
            .role("button")
            .label(format!("Edit rule: {summary}"))
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h(36.0)
            .px(12.0)
            .center_y()
            // A dialog row (Superhuman's `.Dialog-item`, 12/20 at 600): the dialog's hover fill under
            // the pointer or the keys, no ring.
            .radius(theme::radius::ROW)
            .focusable(true)
            .focus_fill(i.hover)
            .no_focus_ring()
            .hover_motion(theme::motion::FADE, theme::motion::FADE)
            .cursor(rune::Cursor::Pointer)
            .child(
                text(summary.clone())
                    .font(weight(ty::DIALOG_ROW, 600.0))
                    .color(if rule.on { i.strong } else { i.muted })
                    .truncate_fade()
                    .w_full()
                    .a11y_hidden(),
            )
            .on_press_tx(send::<S>(Act::Edit(id.clone())));
        // On or off: Superhuman's switch, as Settings' other on/off settings are.
        let flip = id.clone();
        let toggle = switch::<S>(k, &format!("rule-{}-on", rule.id), &summary, rule.on, move |s: &mut S, tx: &mut Tx| s.send(Event::Rule(Act::Toggle(flip.clone())), tx));
        list = list.child(
            row()
                .key(format!("rule-{}", rule.id))
                .role("listitem")
                .label(summary)
                .w_full()
                .min_h(44.0)
                .gap(16.0)
                .center_y()
                .child(k.interactive(words))
                .child(toggle)
                // The list is 12 in and the button's padding 12: its words end where the text does.
                .child(dialog_button::<S>(k, &format!("rule-{}-edit", rule.id), "Edit", false, true, send::<S>(Act::Edit(id)))),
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
            Some(dialog_button::<S>(k, &format!("rule-run-{}-undo", run.seq), "Undo", false, true, send::<S>(Act::Undo(run.seq))).mr(-12.0))
        } else if run.undone {
            Some(text("Undone").font(ty::DIALOG_ROW).color(i.faint))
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
                        .font(ty::DIALOG_ROW)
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
