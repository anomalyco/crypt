//! A week of invitations, reminders and follow-ups, in local calendar days.
use inbox_api::{AgendaItem, AgendaKind};
use rune::{El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::Kit;

use super::browse::{GRID_KEY, quiet_button};
use crate::app::App;
use crate::host::Host;
use crate::icons;
use crate::mail::agenda::{Export, Week};
use crate::mail::browse::{Act, Place};
use crate::mail::{Event, Mail};
use crate::shell::places::glyph_button;
use crate::theme::{self, frame as f, ty};

pub fn row_key(n: usize) -> String {
    format!("agenda-item-{n}")
}

pub fn layer(frame: El, mail: &Mail, k: &Kit, place: &Place, week: &Week) -> El {
    let i = theme::ink(k.dark);
    let clock = mail.clock();
    let first = week.first;
    let last = clock.day_start(first, 6);
    let width = rune::memo::layout_size(GRID_KEY).map_or(f::width(), |[w, _]| w);
    let inset = if width < 520.0 { 8.0 } else { f::inset() };
    let range = if clock.civil(first).year == clock.civil(last).year && clock.civil(last).year == clock.civil(clock.now_ms).year {
        format!("{} – {}", clock.day_month(first), clock.day_month(last))
    } else {
        format!("{} – {}", clock.day_month(first), clock.long_date(last))
    };
    // Keep the whole date range together, including weeks that cross a year.
    let separate = width < 256.0 + rune::text::measure(&range, &[], ty::UI_MEDIUM, None).0;
    let heading = || text(range.clone()).key("agenda-range").font(ty::UI_MEDIUM).color(i.muted).role("heading").label(range.clone());
    let bar = row().key("agenda-bar").w_full().px(inset + 4.0).py(8.0).gap(4.0).center_y()
        .child(glyph_button(k, "agenda-earlier", &icons::BACK, "Previous week", Some("←".into()), false, Event::Files(Act::Week(-1))))
        .child(quiet_button(k, "agenda-today", "Today", Event::Files(Act::Week(0))).h(f::target()).shortcut_hint("T"))
        .child(glyph_button(k, "agenda-later", &icons::CHEVRON_RIGHT, "Next week", Some("→".into()), false, Event::Files(Act::Week(1))))
        .child(if separate { el().grow(1.0) } else { heading().ml(6.0).grow(1.0).shrink() })
        .children((!week.page.items.is_empty()).then(|| {
            quiet_button(k, "agenda-export", "Export", Event::Files(Act::ExportAgenda(Export::Choose)))
                .h(f::target()).label("Export calendar file").help("Save as .ics")
        }));
    let bar = if separate {
        col().w_full().child(bar).child(heading().pl(inset + 10.0).pb(8.0))
    } else { bar };
    let mut body = col().key(format!("agenda-days-{first}")).w_full().px(inset).pb(super::notice::LIST_ROOM);
    let mut previous = None;
    for (n, item) in week.page.items.iter().enumerate() {
        let overdue = matches!(item.kind, AgendaKind::Task { .. }) && item.start_ms < first;
        let day = if overdue { first - 1 } else { clock.start_of_day(item.start_ms.max(first)) };
        if previous != Some(day) {
            let weekday = if day == clock.at(0, 0, 0) { "Today".to_owned() }
                else if day == clock.at(1, 0, 0) { "Tomorrow".to_owned() }
                else { clock.render("EEEE", day) };
            let label = if overdue { "Overdue".to_owned() } else { format!("{weekday}, {}", clock.day_month(day)) };
            body = body.child(row().key(format!("agenda-day-{day}")).w_full().pl(10.0).pt(if n == 0 { 4.0 } else { 14.0 }).pb(5.0)
                .role("heading").label(label.clone()).child(text(label).font(ty::HEADING).color(if day == clock.at(0, 0, 0) { i.accent } else { i.muted }).a11y_hidden()));
            previous = Some(day);
        }
        body = body.child(item_row(k, mail, place, n, item, first));
    }
    if week.page.more {
        body = body.child(status(k, "agenda-more", "Showing the first 250 items."));
    }
    let empty = week.page.items.is_empty();
    if empty && week.page.pending.is_empty() {
        body = body.child(status(k, "agenda-empty", &place.empty_words()).pt(44.0));
    }
    if !week.page.pending.is_empty() {
        let n = week.loadable(mail).count();
        let mut line = col().key("agenda-load").w_full().pt(if empty { 44.0 } else { 16.0 }).center().gap(4.0);
        if week.reading {
            line = line.child(status(k, "agenda-loading", "Loading invitations…"));
        } else if n == 0 {
            line = line.child(status(k, "agenda-waiting", "More invitations haven’t downloaded yet."));
        } else {
            if week.failed {
                line = line.child(status(k, "agenda-error", "Couldn’t load all invitations."));
            }
            let label = crate::words::plural(n, "Load {n} invitation", "Load {n} invitations");
            line = line.child(quiet_button(k, "agenda-fetch", &label, Event::Files(Act::LoadInvitations)).h(f::target()));
        }
        body = body.child(line);
    }
    let mut grid = col().key(GRID_KEY).transition(rune::Transition::none()).role("listbox").label(place.title.clone())
        .focusable(true).no_focus_ring().w_full().grow(1.0).min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false }).scroll_edge_fade(20.0).child(body);
    if !empty { grid = grid.active_descendant(row_key(place.at)); }
    frame.child(bar).child(k.scroll_bar(grid))
}

fn status(k: &Kit, key: &str, label: &str) -> El {
    row().w_full().center().px(8.0).child(text(label.to_owned()).key(key.to_owned()).font(ty::UI)
        .color(theme::ink(k.dark).muted).wrap().role("status").label(label.to_owned()))
}

fn item_row(k: &Kit, mail: &Mail, place: &Place, n: usize, item: &AgendaItem, first: i64) -> El {
    let i = theme::ink(k.dark);
    let clock = mail.clock();
    let title = crate::words::subject(&item.title);
    let task = crate::mail::tasks::task_at(item);
    let start = if task.is_some() && item.start_ms < first { clock.day_month(item.start_ms) }
        else if task.is_some() { "Task".to_owned() }
        else if item.all_day { "All day".to_owned() }
        else if item.start_ms < first { "Ongoing".to_owned() }
        else { clock.time(item.start_ms) };
    let end = item.end_ms.and_then(|t| {
        if item.all_day {
            (clock.start_of_day(t - 1) > item.start_ms.max(first)).then(|| format!("To {}", clock.day_month(t - 1)))
        } else if clock.start_of_day(t) == clock.start_of_day(item.start_ms.max(first)) {
            Some(clock.time(t))
        } else {
            Some(clock.day_month(t))
        }
    });
    let mut details = Vec::new();
    match &item.kind {
        AgendaKind::Event { location, recurring, tentative } => {
            if *tentative { details.push("Tentative".to_owned()); }
            if *recurring { details.push("Repeats".to_owned()); }
            if !location.trim().is_empty() { details.push(location.split_whitespace().collect::<Vec<_>>().join(" ")); }
        }
        AgendaKind::Reminder => details.push("Snoozed".to_owned()),
        AgendaKind::FollowUp => details.push("Follow up if no reply".to_owned()),
        AgendaKind::Task { .. } if item.start_ms < first => details.push("Task".to_owned()),
        AgendaKind::Task { .. } => {}
    }
    if let Some(account) = mail.directory().account(&item.key.account) {
        details.push(account.info.name.clone());
    }
    let detail = details.join(" · ");
    let label = format!("{title}, {start}{}, {detail}", end.as_ref().map_or_else(String::new, |t| if item.all_day { format!(" {t}") } else { format!(" – {t}") }));
    let time = col().w(80.0).gap(1.0).a11y_hidden()
        .child(text(start).font(ty::UI_MEDIUM).color(i.text).truncate())
        .children(end.map(|to| text(to).font(ty::META).color(i.muted).truncate()));
    let words = col().grow(1.0).min_w(0.0).gap(1.0).a11y_hidden()
        .child(text(title).font(ty::UI_MEDIUM).color(i.text).truncate())
        .child(text(detail).font(ty::META).color(i.muted).truncate());
    let mut r = row().key(row_key(n)).role("option").label(label.clone()).help(label)
        .w_full().px(10.0).py(8.0).radius(8.0).items_start().gap(8.0)
        .focus_selected(place.at == n).position_in_set(n + 1, place.total)
        .hover(i.hover).press(i.pressed).hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::Files(Act::OpenAt(n)), tx))
        .child(time).child(words);
    if let Some(task) = task {
        let action = Event::Task(crate::mail::tasks::Act::Complete(item.key.clone(), task));
        r = r.child(quiet_button(k, &format!("agenda-done-{n}"), "Done", action).h(f::target())
            .label(format!("Complete task: {}", item.title)).shortcut_hint("X"));
    }
    if place.at == n { r = r.fill(i.selected); }
    super::browse::follow_pointer(r, n)
}
