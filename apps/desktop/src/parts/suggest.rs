//! Calm, flat Suggestions surface (zero AI badges, zero layout shift, pure `theme::ink` tokens).
//! Renders either the quiet one-line band prompt or the list-place review view matching `clean.rs`.
use inbox_api::{Recommendation, RecommendationAction, RecommendationKind};
use rune::{Cursor, El, Tx, col, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::host::Host;
use crate::mail::suggest::Act;
use crate::mail::{Event, Mail, UnsubState, UnsubWay};
use crate::theme::{self, frame as f, ty, weight};

pub const TITLE: &str = "Suggestions";
const LINE_MAX: f32 = 340.0;

fn act(k: &Kit, key: String, words: &'static str, primary: bool, event: Event) -> El {
    let i = theme::ink(k.dark);
    k.interactive(
        row()
            .key(key)
            .role("button")
            .label(words)
            .h(if f::touch() { 44.0 } else { 32.0 })
            .px(8.0)
            .center()
            .radius(6.0)
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .hover(i.hover)
            .press(i.pressed)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(Cursor::Pointer)
            .child(text(words).font(ty::CONTROL).color(if primary { i.accent } else { i.muted }).a11y_hidden())
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(event.clone(), tx)),
    )
}

fn suggest_row(k: &Kit, mail: &Mail, n: usize, r: &Recommendation) -> El {
    let i = theme::ink(k.dark);
    let cursor = n == mail.suggest_at();
    let compact = f::width() < 760.0 || (r.actions.len() > 2 && f::width() < 960.0);
    use crate::parts::rows::column::{ROW_TEXT, SENDER_READ};
    let account = mail.directory().account(&r.account).map_or(&r.account, |a| &a.info.name);
    let several = mail.find_accounts().nth(1).is_some();
    let name = if several { format!("{} · {account}", r.name) } else { r.name.clone() };
    let failed = r.unsubscribe.as_ref().and_then(|(id, _, _)| match mail.unsub_state(id) {
        Some(UnsubState::Failed(why)) => Some(why),
        _ => None,
    });
    let why = if let Some(why) = failed {
        why.clone()
    } else if mail.suggest_sending(r) {
        "Unsubscribing…".to_owned()
    } else if r.kind == RecommendationKind::UnsubscribeCandidate {
        format!("You deleted {} emails without opening them.", r.deleted_unopened)
    } else {
        r.reason.clone()
    };
    let who = row().w_full().center_y().gap(5.0)
        .child(text(r.name.clone()).font(weight(ROW_TEXT, SENDER_READ)).color(i.text).shrink().min_w(0.0).truncate_fade())
        .children(several.then(|| {
            let label = format!("· {account}");
            let room = if compact { f::width() * 0.36 } else { f::sender() * 0.48 };
            let width = rune::text::measure(&label, &[], ty::META, None).0.ceil().min(room);
            text(label).font(ty::META).color(i.muted).truncate_fade().min_w(width).max_w(width)
        }));
    let identity = col().min_w(0.0).gap(1.0)
        .child(who)
        .children((r.name != r.sender).then(|| text(r.sender.clone()).font(ty::META).color(i.muted).wrap_anywhere()));
    let reason = text(why.clone()).font(ROW_TEXT).color(i.muted).wrap_anywhere();
    let words = if compact {
        col().w_full().gap(4.0).child(identity.w_full()).child(reason)
    } else {
        row().grow(1.0).min_w(0.0).gap(24.0).center_y()
            .child(identity.w(f::sender()).min_w(f::sender()))
            .child(reason.grow(1.0).shrink().min_w(0.0))
    };
    let mut acts = Vec::new();
    for &action in &r.actions {
        let label = match action {
            RecommendationAction::MoveToFeed => "Feed",
            RecommendationAction::MoveToOther => "Other",
            RecommendationAction::MoveToImportant => "Important",
            RecommendationAction::Unsubscribe => {
                match mail.suggest_way(r) {
                    None => continue,
                    Some(UnsubWay::Page(_)) => "Open unsubscribe page",
                    Some(_) if failed.is_some() => "Try again",
                    Some(_) => "Unsubscribe",
                }
            }
            RecommendationAction::Keep => "Keep",
        };
        let key = if action == RecommendationAction::Unsubscribe && let Some((id, _, _)) = &r.unsubscribe {
            // The shared confirmation menu anchors to the message's link.
            format!("unsubscribe-{id}")
        } else {
            format!("suggest-act-{n}-{label}")
        };
        acts.push(act(k, key, label, acts.is_empty(), Event::Suggest(Act::ApplyAt(n, action))));
    }
    acts.push(act(
        k,
        format!("suggest-dismiss-{n}"),
        "Dismiss",
        false,
        Event::Suggest(Act::DismissAt(n)),
    ));

    let actions = row().key(format!("suggest-acts-{n}")).gap(2.0).center_y().children(acts);
    let main = if compact { col().gap(2.0).items_start() } else { row().gap(12.0).center_y() };
    let mut row_el = main
        .key(format!("suggest-{}", r.id))
        .role("option")
        .label(format!("{name}, {}: {why}", r.sender))
        .w_full()
        .py(if compact { 10.0 } else { 8.0 })
        .pl(f::text_x() - f::inset())
        .pr(f::end() - f::inset())
        .radius(8.0)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(Cursor::Pointer)
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::Suggest(Act::At(n)), tx))
        .child(words.a11y_hidden())
        .child(if compact { actions.w_full().flex_wrap().ml(-8.0) } else { actions.mr(-8.0) });
    if !f::touch() {
        row_el = row_el.on_pointer_move_local(move |s: &mut App, p: rune::PointerEvent, tx: &mut Tx| {
            s.send(Event::Suggest(Act::Point(n, [p.window_x, p.window_y])), tx)
        });
    }
    if cursor {
        row_el = row_el.fill(i.selected).focus_selected(true);
    }
    col()
        .key(format!("suggest-row-{n}"))
        .w_full()
        .px(f::inset())
        .child(k.interactive(row_el))
}

/// Full list-place overlay when Suggestions is open.
pub fn layer(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let base = col()
        .key("suggestions-layer")
        .transition(rune::Transition::none())
        .instant_changes()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(i.page);
    let items = mail.suggestions();
    if items.is_empty() {
        let words = "No suggestions right now.";
        let line = text(words)
            .font(ty::UI)
            .color(i.faint)
            .role("status")
            .label(words);
        return base.center().pb(80.0).child(line);
    }
    let rows: Vec<El> = items
        .iter()
        .enumerate()
        .map(|(n, r)| suggest_row(k, mail, n, r))
        .collect();
    let body = col()
        .key("suggestion-rows")
        .role("listbox")
        .label(TITLE)
        .w_full()
        .pt(4.0)
        .pb(64.0)
        .children(rows);
    let scroll = col()
        .key("suggestions-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .items_center()
        .child(body);
    base.child(k.scroll_bar(scroll))
}

/// Quiet in-band strip shown in the band's own height when suggestions exist (zero layout shift).
pub fn band_line(s: &App, k: &Kit, room: impl Fn() -> f32) -> Option<El> {
    let (named, compact) = s.mail.suggestions_line().filter(|_| !f::phone())?;
    let i = theme::ink(k.dark);
    let font = weight(ty::CONTROL, 520.0);
    let (pad, gap, end) = (10.0, 6.0, 10.0);
    let review = rune::text::measure("Review", &[], font, None).0.ceil() + 2.0 * pad;
    let room = room();
    let avail = (room - review - gap - end).min(LINE_MAX);
    let words = named
        .into_iter()
        .find(|w| rune::text::measure(w, &[], ty::META, None).0.ceil() <= avail);
    let (said, label) = match &words {
        Some(_) => ("Review".to_owned(), "Review suggestions".to_owned()),
        None if rune::text::measure(&compact, &[], font, None).0.ceil() + 2.0 * pad + end <= room => {
            (compact.clone(), format!("Review {compact}"))
        }
        None => return None,
    };
    let button = row()
        .key("suggest-review")
        .role("button")
        .label(label)
        .h(28.0)
        .px(pad)
        .center_y()
        .radius(7.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover(i.hover)
        .press(i.pressed)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(Cursor::Pointer)
        .child(text(said).font(font).color(i.text).a11y_hidden())
        .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::Suggest(Act::Open), tx));
    Some(
        row()
            .key("suggestions-line")
            .gap(gap)
            .mr(end)
            .center_y()
            .children(words.map(|w| {
                text(w.clone())
                    .key("suggestions-words")
                    .font(ty::META)
                    .color(i.muted)
                    .role("status")
                    .label(w)
            }))
            .child(k.interactive(button)),
    )
}