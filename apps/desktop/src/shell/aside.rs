//! The right column: who the conversation under the cursor (or the open one) is with, the
//! latest conversations with them, and at its foot the accounts and Settings. It has a quiet
//! ground of its own and stays where it is when a conversation opens.

use rune::{El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::{Chrome, zen};
use crate::app::App;
use crate::host::Host;
use crate::mail::{Event, Mail};
use crate::theme::{self, frame as f, ty, weight};

/// What rows' fills reach past the column's text.
const REACH: f32 = 10.0;

pub fn column(s: &App, k: &Kit, chrome: Chrome) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let (h, top) = zen::head(chrome.height);
    let band = row().key("aside-band").w_full().h(h).pt(top).pr(chrome.trailing).window_drag().a11y_hidden();
    let what = crate::parts::tips::search(k, mail).unwrap_or_else(|| person(k, mail));
    let body = col().key("aside-body").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).scroll_edge_fade(16.0).child(what);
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
        .child(body)
        .child(foot(s, k))
}

fn person(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    let mut body = col().key("person").w_full().pt(4.0).pb(24.0).transition(rune::Transition::none()).instant_changes();
    let Some((name, address)) = mail.person() else { return body };
    let same = address.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&name));
    let mut who = col().key("who").w_full().px(f::SIDE_PAD).gap(2.0).items_start().child(text(name.clone()).key("person-name").font(weight(ty::ROW, 600.0)).color(i.text).wrap().max_lines(2).selectable(true).role("heading").level(2).label(name));
    if let Some(a) = address.filter(|_| !same) {
        who = who.child(text(a).key("person-address").font(ty::UI).color(i.muted).truncate().w_full().selectable(true));
    }
    body = body.child(who);
    // Their files, in the attachment browser (parts/browse.rs), and their conversations, once both
    // are known: one landing after the other would move it.
    let Some(recent) = mail.person_recent().filter(|_| mail.browse_count().is_some()) else { return body };
    body = body.children(crate::parts::browse::aside_line(k, mail));
    if recent.is_empty() {
        // Nothing else with them (a newsletter's first issue, someone new): said, so the column
        // reads as whole rather than still coming.
        let none = mail.browse_count().is_some_and(|(n, _)| n == 0);
        return body.children(none.then(|| text(crate::words::ONLY_CONVERSATION).key("person-only").font(ty::UI).color(i.faint).px(f::SIDE_PAD).pt(22.0)));
    }
    let mut list = col().key("recent").role("list").label("Recent conversations").w_full().px(f::SIDE_PAD - REACH).pt(22.0);
    for s in recent {
        let subject = crate::words::subject(&s.facts.subject);
        let when = mail.clock().list_date(s.facts.date);
        let key = s.key.clone();
        list = list.child(
            row()
                .key(format!("recent-{}", crate::mail::key_str(&s.key)))
                .role("button")
                .label(format!("{subject}, {when}"))
                .w_full()
                .h(32.0)
                .px(REACH)
                .gap(12.0)
                .center_y()
                .radius(8.0)
                .focusable(true)
                .focus_ring(2.0, 0.0, i.accent)
                .hover(i.hover)
                .press(i.pressed)
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(text(subject).font(ty::UI).color(i.text).truncate().grow(1.0).shrink().min_w(0.0).a11y_hidden())
                .child(text(when).font(ty::META).color(i.faint).a11y_hidden())
                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::ActivateBeside(key.clone()), tx)),
        );
    }
    body.child(list)
}

/// An account's problem's action beside its name: Try again, or Sign in again (its notice's).
fn mark_action(k: &Kit, a: &inbox_api::Account, t: &super::places::Trouble) -> El {
    let i = theme::ink(k.dark);
    let id = a.info.id.clone();
    let name = a.info.name.clone();
    let b = row().role("button").focusable(true).focus_ring(2.0, 0.0, i.accent).h(26.0).center().radius(7.0).hover(i.hover).press(i.pressed).hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer);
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

/// The accounts by name (the one in view in stronger text), and Settings.
fn foot(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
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
                    .h(28.0)
                    .center_y()
                    .min_w(0.0)
                    .focusable(true)
                    .focus_ring(2.0, 2.0, i.accent)
                    .radius(6.0)
                    .hover_group()
                    .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                    .cursor(rune::Cursor::Pointer)
                    .child(text(name).font(ty::UI).color(if on { i.text } else { i.muted }).group_color(i.text).truncate().shrink().a11y_hidden())
                    .children(mark)
                    .children(arrived(s, k, &a.info.id))
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::SetScope(scope.clone()), tx));
            names = names.child(row().key(format!("account-line-{}", a.info.id)).w_full().min_w(0.0).gap(2.0).center_y().child(line.shrink()).children(act));
        }
    } else if let Some(add) = crate::parts::bar::add_account::<App>(k, mail, ty::UI) {
        names = names.child(row().ml(-10.0).child(add));
    }
    let update = crate::native::update_state(s) == crate::native::Update::Ready;
    let foot = row().key("aside-foot").w_full().pl(f::SIDE_PAD).pr(14.0).pb(14.0).pt(8.0).items_end().child(names).child(el().w(8.0)).child(zen::settings_glyph(k, mail, false));
    if !update {
        return foot;
    }
    // A new version ready: its line over the accounts, beside Settings.
    col().key("aside-foot-update").w_full().child(row().w_full().pl(f::SIDE_PAD - REACH).child(crate::parts::bar::update_line::<App>(k, "update-restart", REACH, 8.0).animated_changes())).child(foot)
}
