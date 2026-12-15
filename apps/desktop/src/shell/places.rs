//! What the list's place can hold besides the mailbox: search and its results, the drafts, the
//! scheduled messages, what's on its way; and the lines over it (trouble, the selection). The
//! window before any account exists is the first run's (onboard/).

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, glyphs};

use crate::app::App;
use crate::host::Host;
use crate::keybindings::{primary, read_key};
use crate::keys::label as key_label;
use crate::mail::{Event, Finder, Item, Mail};
use crate::mail::find::{self, Filter, Menu};
use crate::parts::{bar, list};
use crate::theme::{self, frame as f, ty, weight};
use crate::icons;

/// The list pane's search field.
pub const FIND_KEY: &str = "find-input";

thread_local! {
    /// Last focusable control on the search filter bar as last drawn (`app::search_cycle`).
    static LAST_CHIP: std::cell::Cell<&'static str> = const { std::cell::Cell::new("chip-files") };
}

/// The filters' last control as last drawn: where Shift-Tab from the search field lands, and
/// where Tab leaves them for the field again (`app::search_cycle`), so every filter is reached.
pub fn last_filter() -> &'static str {
    LAST_CHIP.get()
}
/// The query in the band, in large type as Superhuman's search sets it (about 22 px there).
const QUERY: rune::TextStyle = rune::TextStyle::new(20.0, 400.0).lh(26.0);
/// The conversation band's menu button.
const MORE_KEY: &str = "conversation-more";

/// A 32 point glyph button for a band or the bar at the foot, with its name and keys in the
/// tooltip: a key (theme::craft) that gives under a press; the one that's on is latched into a
/// well.
pub fn glyph_button(k: &Kit, key: &str, glyph: &'static rune::Icon, label: &str, keys: Option<String>, on: bool, event: Event) -> El {
    let i = theme::ink(k.dark);
    let content = row().w(f::target()).h(f::target()).center().child(icon(glyph, 16.0).color(if on { i.text } else { i.muted }).a11y_hidden());
    let b = bar::button::<App>(k, key, label, false, content, event).h(f::target()).help(label.to_owned());
    let b = if on { theme::craft::well(b, k.dark) } else { theme::craft::press(theme::craft::key(b, k.dark)) };
    match keys {
        Some(sc) => b.shortcut_hint(sc),
        None => b,
    }
}

/// Search's field: what it would quietly ignore is marked where it's typed.
pub fn find_field(s: &App, k: &Kit, compact: bool) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let placeholder = match mail.finder() {
        _ if compact => "Search".to_owned(),
        Some(f) if let Some(a) = f.account.as_deref().and_then(|id| mail.directory().account(id)) => format!("Search {}", a.info.name),
        Some(f) if f.everywhere => "Search everywhere".to_owned(),
        _ => format!("Search {}", here_label(mail)),
    };
    // With suggestions under the field, the arrows move through them and Tab or Enter takes
    // one; else who the words name come first: Down moves into them, Tab or Enter scopes the
    // search to one, and with none highlighted Down, Tab and Enter take the keys to the results.
    let keys = |s: &mut App, ev: &rune::KeyEvent, tx: &mut Tx| -> bool {
        use rune::Key as K;
        if crate::app::search_cycle(s, ev, tx) {
            return true;
        }
        let menu_open = s.mail.finder().is_some_and(|f| f.menu.is_some());
        let suggesting = s.mail.find_suggestions().is_some();
        let pick = s.mail.finder().map_or(0, |f| f.pick);
        let picked = s.mail.find_entity_pick();
        let named = !s.mail.find_entities().is_empty();
        let e = match ev.key {
            // One level at a time: open filter menu, suggestions, highlighted entity, then search.
            K::Escape if menu_open => Event::FindMenu(None),
            K::Escape if suggesting => Event::FindHush,
            K::Escape if let Some(n) = picked => Event::FindEntityStep(-(n as i32) - 1),
            K::Escape => Event::FindClose,
            K::Down if suggesting => Event::FindSuggest(1),
            K::Up if suggesting => Event::FindSuggest(-1),
            K::Tab | K::Enter if suggesting => Event::FindPick(pick),
            // Down moves through who the words name; Up takes the highlight back, and Tab or
            // Enter scopes the search to that one.
            K::Down if named => Event::FindEntityStep(1),
            K::Up if picked.is_some() => Event::FindEntityStep(-1),
            K::Tab | K::Enter if let Some(n) = picked => Event::FindEntity(n),
            // Down or Tab: the keys go into the results, where E, S, # and the rest act (with
            // no results they stay in the field; nothing reaches the mailbox behind the search).
            K::Down | K::Tab => Event::FindToResults,
            // Nothing found: the model may read the words as filters (know.rs).
            K::Enter if s.mail.finder().is_some_and(|f| f.hits.is_empty()) => Event::Know(crate::mail::know::KnowEvent::Interpret),
            // Enter runs the search as Superhuman's does: the keys go to the results, the first
            // one under the cursor, and Enter there opens it (J J Enter never replies to all).
            K::Enter => Event::FindToResults,
            _ => return false,
        };
        s.send(e, tx);
        true
    };
    // What the engine would quietly ignore is marked where it's typed.
    let danger = k.alpha(k.c.danger.fg, if k.dark { 0.32 } else { 0.18 });
    let problems: Vec<rune::TextHighlight> = mail.find_problems().into_iter().map(|(r, _)| rune::TextHighlight::new(r, danger)).collect();
    rune::text_input(&s.find, QUERY)
        .key(FIND_KEY)
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .py(2.5)
        .color(i.text)
        .placeholder(placeholder, i.faint)
        .caret(i.text, k.selection())
        .label("Search mail")
        .on_edit(|s: &mut App| &mut s.find)
        .on_input_change(|s: &mut App, tx: &mut Tx| {
            let text = s.find.text.clone();
            s.send(Event::FindQuery(text), tx);
        })
        .on_input_key(keys)
        // Lines pasted are words: each break is a space.
        .on_input_paste(|s: &mut App, content: &rune::ClipboardContent, tx: &mut Tx| {
            let text = content.text();
            if !text.contains(['\n', '\r', '\t']) {
                return false;
            }
            s.find.insert(&text.split_whitespace().collect::<Vec<_>>().join(" "));
            let text = s.find.text.clone();
            s.send(Event::FindQuery(text), tx);
            true
        })
        .text_highlights(problems)
}

/// The store couldn't be read: said where the mail would be.
pub fn unreadable(k: &Kit, mail: &Mail) -> El {
    let i = theme::ink(k.dark);
    col()
        .key("store-unreadable")
        .w_full()
        .h_full()
        .center()
        .pb(80.0)
        .px(32.0)
        .child(text(if mail.repair_now() == crate::mail::RepairNow::Repairing { crate::words::STORE_REPAIRING } else { crate::words::STORE_UNREADABLE }).font(ty::CONTROL).color(i.muted).wrap().max_w(360.0).role("status"))
}

/// What's on its way, at the top of Sent.
pub fn sending_strip(s: &App, k: &Kit) -> Option<El> {
    let holding = sending_rows(s, k, true);
    if holding.is_empty() {
        return None;
    }
    let i = theme::ink(k.dark);
    Some(col().key("sending-strip").w_full().child(row().h(34.0).pl(f::text_x()).items_end().pb(6.0).child(text("On its way").font(ty::HEADING).color(i.muted)).role("heading").label("On its way")).children(holding).child(el().h(16.0).w_full().a11y_hidden()))
}

const CHIP_H: f32 = 30.0;

fn here_label(mail: &Mail) -> String {
    let title = mail.title();
    if title == "All inboxes" { "Inbox".to_owned() } else { title }
}

fn scope_toggle(k: &Kit, here: &str, f: &Finder) -> El {
    let i = theme::ink(k.dark);
    let cell = |key: &str, name: &str, everywhere: bool| {
        let on = f.account.is_none() && f.everywhere == everywhere;
        let label = text(name.to_owned()).font(ty::UI).color(if on { i.text } else { i.muted }).max_w(126.0).truncate().a11y_hidden();
        let b = bar::button::<App>(k, key, name, false, label, Event::FindFilter(Filter::Scope(everywhere)))
            .role("radio").checked(on).focus_selected(on).h(CHIP_H - 4.0).px(10.0).radius(theme::craft::CELL);
        if on { theme::craft::cell(b, k.dark) } else { theme::craft::press(b) }
    };
    let track = row().key("find-scope").role("radiogroup").label("Where to search").focus_group()
        .h(CHIP_H).padding(2.0).gap(2.0).center_y().radius(theme::craft::WELL)
        .child(cell("find-here", here, false))
        .child(cell("find-everywhere", "Everywhere", true));
    theme::craft::well(track, k.dark)
}

/// A toggle, a picker, or a shortcut to the matching files. A selected picker has two
/// targets: its label changes the choice and its × removes just that filter.
fn chip(k: &Kit, key: &str, name: &str, glyph: &'static rune::Icon, on: bool, event: Event, remove: Option<Filter>) -> El {
    let i = theme::ink(k.dark);
    let color = if on { i.text } else { i.muted };
    let toggle = matches!(event, Event::FindFilter(Filter::Toggle(_)));
    let picker = matches!(event, Event::FindMenu(_));
    let lead = if key == "chip-unread" && on {
        row().size(13.0, 13.0).center().child(el().size(6.0, 6.0).radius(3.0).fill(i.accent))
    } else {
        icon(glyph, 13.0).color(color)
    };
    let content = row().gap(5.0).center_y().a11y_hidden().child(lead)
        .child(text(name.to_owned()).font(ty::UI).color(color).group_color(i.text).max_w(128.0).truncate())
        .children((picker && remove.is_none()).then(|| icon(&icons::CHEVRON_DOWN, 11.0).color(i.faint)));
    let mut b = bar::button::<App>(k, key, name, false, content, event).h(CHIP_H).px(10.0).hover_group().radius(theme::craft::KEY);
    if toggle {
        b = b.role("checkbox").checked(on);
    }
    if let Some(filter) = remove {
        let label = format!("Remove {name}");
        let close = bar::button::<App>(k, &format!("{key}-clear"), &label, false, icon(&icons::CLOSE, 11.0).color(i.muted).a11y_hidden(), Event::FindFilter(filter))
            .size(24.0, 26.0).center().mr(2.0).radius(5.0).help(label);
        return theme::craft::key(row().h(CHIP_H).center_y().radius(theme::craft::KEY).child(b.pr(3.0)).child(close), k.dark);
    }
    theme::craft::press(if on { theme::craft::key(b, k.dark) } else { b.border(1.0, i.tray_edge) })
}

fn menu_row(k: &Kit, key: &str, title: &str, detail: Option<&str>, checked: bool, event: Event) -> El {
    let i = theme::ink(k.dark);
    let mut content = row().w_full().px(8.0).gap(8.0).center_y().a11y_hidden()
        .child(text(title.to_owned()).font(ty::UI).color(i.text).truncate().max_w(184.0))
        .child(el().grow(1.0));
    let mut name = title.to_owned();
    if let Some(d) = detail.filter(|d| *d != title) {
        name = format!("{title}, {d}");
        content = content.child(text(d.to_owned()).font(ty::META).color(i.faint).truncate_middle().shrink().min_w(0.0).max_w(232.0));
    }
    if checked {
        content = content.child(icon(&glyphs::CHECK_SMALL, 14.0).color(i.text));
    } else if matches!(event, Event::FindMenu(_)) {
        content = content.child(icon(&icons::CHEVRON_RIGHT, 12.0).color(i.faint));
    }
    let b = bar::button::<App>(k, key, &name, false, content, event).w_full().role("menuitem")
        .radius(theme::depth::inner(theme::depth::FLOAT, theme::depth::FLOAT_INSET))
        .focus_selected(checked).focus_highlight(i.hover).no_focus_ring();
    if checked { b.checked(true).fill(i.selected) } else { b }
}

fn menu_rule(k: &Kit) -> El {
    el().w_full().h(1.0).my(4.0).fill(theme::ink(k.dark).tray_edge).a11y_hidden()
}

fn filter_bar(mail: &Mail, k: &Kit, f: &Finder, active: &find::Active) -> (El, Option<El>) {
    let i = theme::ink(k.dark);
    let account = f.account.as_deref().and_then(|id| mail.directory().account(id)).map(|a| a.info.name.as_str());
    let multi = account.is_some() || mail.find_accounts().nth(1).is_some();
    let from = active.from.as_deref().map(|value| {
        if value.eq_ignore_ascii_case("me") {
            return "Me".to_owned();
        }
        mail.name_for(value).unwrap_or_else(|| value.split('@').next().unwrap_or(value).to_owned())
    });
    let date = active.date.as_deref().map(find::date_label);
    let date_choice = date.as_deref().or_else(|| active.sort.map(find::order_label));
    let clear_date = if date.is_none() { Filter::Sort(None) } else { Filter::Date(None) };
    let mut pickers = vec![
        (Menu::Account, "chip-account", "Account", &icons::TRAY, account, Filter::Account(None)),
        (Menu::From, "chip-from", "From", &icons::PERSON, from.as_deref(), Filter::From(None)),
        (Menu::Recipient, "chip-recipient", "To", &icons::SENT, active.recipient.map(find::recipient_name), Filter::Recipient(None)),
        (Menu::Folder, "chip-folder", "Folder", &glyphs::FOLDER, active.folder.as_deref(), Filter::Folder(None)),
        (Menu::Date, "chip-date", "Date", &icons::CALENDAR, date_choice, clear_date),
    ];
    if active.category.is_some() || mail.find_has_google() {
        pickers.push((Menu::Category, "chip-category", "Category", &icons::TAG, active.category.map(|c| c.name), Filter::Category(None)));
    }
    let toggles = [
        ("chip-unread", "Unread", &icons::ENVELOPE, active.unread, find::UNREAD),
        ("chip-attachment", "Attachments", &icons::PAPERCLIP, active.attachment, "has:attachment"),
        ("chip-starred", "Starred", if active.starred { &glyphs::STAR_FILLED } else { &glyphs::STAR }, active.starred, find::STARRED),
    ];
    let count = toggles.iter().filter(|(_, _, _, on, _)| *on).count()
        + pickers.iter().filter(|(_, _, _, _, value, _)| value.is_some()).count();
    let reset = f.account.is_some() || active.resettable;
    let here = here_label(mail);
    let room = rune::memo::layout_size("find-chips-scroll").map_or(f::width(), |[w, _]| w);
    let caption = |n: usize| {
        let (menu, _, label, _, value, _) = pickers[n];
        match (menu, value) {
            (Menu::From, Some(v)) => format!("From: {v}"),
            (Menu::Folder, Some(v)) => format!("In: {v}"),
            _ => value.unwrap_or(label).to_owned(),
        }
    };
    // The well, separator and trailing actions keep their room, even before typing. Each
    // control adds its padding, glyphs and gap to the width of its current label.
    let width = |s: &str| rune::text::measure(s, &[], ty::UI, None).0.ceil().min(128.0);
    let need = f::text_x() + width(&here) + 300.0
        + toggles.iter().map(|(_, label, ..)| width(label) + 44.0).sum::<f32>()
        + (usize::from(!multi)..pickers.len()).map(|n| width(&caption(n)) + 64.0).sum::<f32>();
    let fold = need > room;
    let mut chips = row().key("find-chips").on_key(crate::app::search_cycle)
        .pl(if room < 390.0 { f::inset() } else { f::text_x() }).pr(12.0).py(2.0).gap(6.0).center_y()
        .child(scope_toggle(k, &here, f))
        .child(el().w(1.0).h(16.0).mx(4.0).fill(i.tray_edge).a11y_hidden());
    let mut last;
    let toggle = |n: usize| {
        let (key, label, icon, on, token) = toggles[n];
        chip(k, key, label, icon, on, Event::FindFilter(Filter::Toggle(token)), None)
    };
    let picker = |n: usize| {
        let (menu, key, _, icon, value, clear) = &pickers[n];
        chip(k, key, &caption(n), icon, value.is_some(), Event::FindMenu(Some(*menu)), value.map(|_| clear.clone()))
    };
    if fold {
        let label = if count == 0 { "Filters".to_owned() } else { format!("Filters · {count}") };
        chips = chips.child(chip(k, "chip-filters", &label, &icons::SLIDERS, count > 0, Event::FindMenu(Some(Menu::Filters)), None));
        last = "chip-filters";
        if room >= 800.0 {
            chips = chips.children((0..toggles.len()).map(toggle));
            last = "chip-starred";
        }
    } else {
        if multi {
            chips = chips.child(picker(0));
        }
        chips = chips.child(toggle(0)).child(toggle(1)).children((1..pickers.len()).map(picker)).child(toggle(2));
        last = "chip-starred";
    }
    if room >= 480.0 {
        chips = chips.child(chip(k, "chip-files", "Files", &glyphs::FILE, false, Event::Files(crate::mail::browse::Act::InSearch), None));
        last = "chip-files";
    }
    if reset && room >= 480.0 {
        chips = chips.child(bar::button::<App>(k, "chip-clear", "Reset filters", false, text("Reset").font(ty::UI).color(i.muted).a11y_hidden(), Event::FindFilter(Filter::Reset)).h(CHIP_H).px(9.0));
        last = "chip-clear";
    }
    LAST_CHIP.set(last);
    let bar = row().key("find-chips-scroll").label("Filters").w_full().scroll_x().scroll_edge_fade(16.0).child(chips);
    let Some(menu) = f.menu else { return (bar, None) };
    let anchor = if fold { "chip-filters" } else { pickers.iter().find(|p| p.0 == menu).map_or("find-scope", |p| p.1) };
    let mut items = col().key("find-menu-items").w_full().gap(2.0);
    let same = |v: &Option<String>, name: &str| v.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(name));
    match menu {
        Menu::Account => {
            for a in mail.find_accounts() {
                let on = f.account.as_ref() == Some(&a.info.id);
                let event = Event::FindFilter(Filter::Account((!on).then(|| a.info.id.clone())));
                items = items.child(menu_row(k, &format!("find-menu-account-{}", a.info.id), &a.info.name, a.info.address.as_deref(), on, event));
            }
        }
        Menu::From => {
            let me = same(&active.from, "me");
            items = items.child(menu_row(k, "find-menu-me", "Me", None, me, Event::FindFilter(Filter::From((!me).then(|| "me".to_owned())))));
            for (n, (name, addr)) in mail.find_senders().into_iter().enumerate() {
                let on = same(&active.from, addr) || same(&active.from, name);
                let title = if name.is_empty() { addr } else { name };
                items = items.child(menu_row(k, &format!("find-menu-sender-{n}"), title, Some(addr), on, Event::FindFilter(Filter::From((!on).then(|| addr.to_owned())))));
            }
            items = items.child(menu_rule(k)).child(menu_row(k, "find-menu-type", "Other sender…", None, false, Event::FindFilter(Filter::From(Some(String::new())))));
        }
        Menu::Recipient => {
            for choice in find::RECIPIENTS {
                let on = active.recipient == Some(choice);
                let event = Event::FindFilter(Filter::Recipient((!on).then_some(choice)));
                items = items.child(menu_row(k, &format!("find-menu-{choice:?}"), find::recipient_name(choice), Some(choice.token()), on, event));
            }
        }
        Menu::Folder => {
            let folder = |n, name: &str| {
                let on = same(&active.folder, name);
                menu_row(k, &format!("find-menu-folder-{n}"), name, None, on, Event::FindFilter(Filter::Folder((!on).then(|| name.to_owned()))))
            };
            let names = mail.label_names(false);
            for (n, name) in names.iter().enumerate() {
                items = items.child(folder(n, name));
            }
            if !names.is_empty() {
                items = items.child(menu_rule(k));
            }
            for (n, name) in ["Inbox", "Sent", "Drafts", "Archive"].into_iter().enumerate() {
                items = items.child(folder(names.len() + n, name));
            }
        }
        Menu::Category => {
            for category in inbox_api::GmailCategory::ALL {
                let on = active.category == Some(category);
                let event = Event::FindFilter(Filter::Category((!on).then_some(category)));
                items = items.child(menu_row(k, &format!("find-menu-{}", category.label), category.name, None, on, event));
            }
        }
        Menu::Date => {
            for order in find::ORDERS {
                let on = active.sort == Some(order);
                let event = Event::FindFilter(Filter::Sort((!on).then_some(order)));
                items = items.child(menu_row(k, &format!("find-menu-{}", order.token()), find::order_label(order), None, on, event));
            }
            items = items.child(menu_rule(k));
            for (n, &(token, label)) in find::DATE_PRESETS.iter().enumerate() {
                let on = same(&active.date, token);
                items = items.child(menu_row(k, &format!("find-menu-date-{n}"), label, None, on, Event::FindFilter(Filter::Date((!on).then(|| token.to_owned())))));
            }
        }
        Menu::Filters => {
            for (key, label, _, on, token) in toggles {
                items = items.child(menu_row(k, &format!("find-menu-{key}"), label, None, on, Event::FindFilter(Filter::Toggle(token))));
            }
            items = items.child(menu_rule(k));
            for (menu, key, label, _, value, _) in pickers.iter().skip(usize::from(!multi)) {
                items = items.child(menu_row(k, &format!("find-menu-{key}"), label, *value, false, Event::FindMenu(Some(*menu))));
            }
            if room < 480.0 {
                items = items.child(menu_row(k, "find-menu-files", "Files", None, false, Event::Files(crate::mail::browse::Act::InSearch)));
            }
            if reset {
                items = items.child(menu_rule(k)).child(menu_row(k, "find-menu-reset", "Reset filters", None, false, Event::FindFilter(Filter::Reset)));
            }
        }
    }
    if let Some((_, _, _, _, Some(_), clear)) = pickers.iter().find(|p| p.0 == menu) {
        let label = match menu {
            Menu::Account => "All accounts",
            Menu::From => "Any sender",
            Menu::Recipient => "Any recipient",
            Menu::Folder => "Any folder",
            Menu::Category => "Any category",
            Menu::Date if date.is_none() => "Automatic order",
            Menu::Date => "Any time",
            Menu::Filters => "Reset filters",
        };
        items = items.child(menu_rule(k)).child(menu_row(k, "find-menu-remove", label, None, false, Event::FindFilter(clear.clone())));
    }
    let width: f32 = match menu {
        Menu::From | Menu::Account => 372.0,
        Menu::Date | Menu::Category => 196.0,
        _ => 244.0,
    };
    let scroll = col().key("find-menu-scroll").w_full().shrink().min_h(0.0).max_h(372.0).scroll(rune::ScrollSpec { stick_bottom: false }).child(items);
    let card = col().key(format!("find-menu-{menu:?}")).role("menu").label("Search filters").focus_group()
        .modal_tx(true, |s: &mut App, tx: &mut Tx| s.send(Event::FindMenu(None), tx))
        .anchored_fit(anchor, rune::Side::Bottom, rune::Align::Start, 6.0).anchored_round()
        .w(width.min(room - 16.0)).padding(theme::depth::FLOAT_INSET).child(k.scroll_bar(scroll));
    (bar, Some(theme::depth::float(card, k.dark, theme::depth::FLOAT)))
}

/// The element that has the keys while they're in search's results.
pub const RESULTS_KEY: &str = "search-results";

/// Search's results, laid over the list (which keeps its place and scroll underneath). Under
/// the field: filter chips, suggestions, unrecognised operators and a conversation count; then
/// the matches in the list's own rows, page by page as the person scrolls, with where they
/// matched marked. Recent searches while empty.
pub fn find_results(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let Some(f) = mail.finder() else { return el() };
    // One of the person's own splits: its rows alone, as the inbox's are, the list showing until
    // they land (mail/splits.rs).
    let split = f.split.is_some();
    // A search the engine can't read (nothing after "from:", over 1,024 bytes) has nothing in
    // it, whatever the split before it answered: the one line a split that matched nothing
    // shows, on the results' centre.
    if split && !crate::mail::splits::readable(&f.query) {
        return col()
            .key("find-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(i.page)
            .transition(rune::Transition::none())
            .instant_changes()
            .child(col().key("find-empty-room").w_full().grow(1.0).min_h(0.0).child(super::splits::nothing_here(k, &mail.list_name())));
    }
    if split && f.answered.is_empty() {
        return el();
    }
    let look = list::look(mail);
    let q = f.query.trim();
    let line = |key: &str, words: String, color: rune::Color| row().key(key.to_owned()).w_full().min_h(30.0).pl(f::text_x()).pr(12.0).center_y().child(text(words).font(ty::UI).color(color).wrap().shrink().min_w(0.0)).role("status");
    let mut head = col().key("find-head").w_full().pt(6.0).pb(4.0).gap(2.0);
    let mut empty: Option<El> = None;

    let active = find::active(q);
    let has_reset = active.resettable || f.account.is_some();
    let mut menu = None;
    if !split {
        let (bar, picker) = filter_bar(mail, k, f, &active);
        head = head.child(bar);
        menu = picker;
    }
    // The model reading a search that found nothing (know.rs).
    head = head.children(crate::parts::answer::reading_search(k, mail));
    // What the operator being typed can take.
    if let Some((_, choices)) = mail.find_suggestions() {
        let mut list = col().key("find-suggestions").role("listbox").label("Suggestions").w_full().px(f::inset()).pt(4.0);
        for (n, (shown, _)) in choices.iter().enumerate() {
            let here = n == f.pick.min(choices.len() - 1);
            let mut r = row()
                .key(format!("suggest-{n}"))
                .role("option")
                .label(shown.clone())
                .w_full()
                .h(32.0)
                .pl(f::text_x() - f::inset())
                .center_y()
                .radius(theme::depth::row())
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(text(shown.clone()).font(ty::ROW).color(i.text).truncate().a11y_hidden())
                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::FindPick(n), tx));
            r = k.interactive(r);
            if here {
                r = r.fill(i.selection);
            }
            list = list.child(r);
        }
        head = head.child(list);
    }
    // Who the words name, above the conversations: Down from the field highlights one, Enter
    // or Tab scopes the search to it.
    if !split && !q.is_empty() && !mail.find_entities().is_empty() {
        let picked = mail.find_entity_pick();
        head = head.child(row().key("people-heading").h(36.0).pl(f::text_x()).items_end().pb(6.0).child(text("People").font(ty::HEADING).color(i.muted)).role("heading").label("People"));
        let mut people = col().key("find-people").role("listbox").label("People").w_full();
        for (n, e) in mail.find_entities().iter().enumerate() {
            let count = match e.conversations {
                1 => "1 conversation".to_owned(),
                c => format!("{} conversations", crate::mail::dir::grouped(c)),
            };
            let mut r = row()
                .key(format!("entity-{n}"))
                .role("option")
                .label(format!("{}, {}", e.name, e.address))
                .w_full()
                .h(36.0)
                // On the results' grid: the mark over their unread dots, the name on their senders.
                .pl(f::dot_x() - f::inset() - 8.0)
                .gap(f::dot() / 2.0 - 8.0)
                .center_y()
                .radius(theme::depth::row())
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(crate::parts::mark::avatar(k, &e.name, 16.0))
                .child(text(e.name.clone()).spans(crate::parts::rows::column::ranged(k, &e.name, &e.ranges, 0)).font(ty::ROW).color(i.text).truncate().a11y_hidden())
                .child(text(e.address.clone()).font(ty::UI).color(i.muted).truncate().shrink().a11y_hidden())
                .child(el().grow(1.0).a11y_hidden())
                .child(text(count).font(ty::UI).color(i.muted).pr(f::end() - f::inset()).a11y_hidden())
                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::FindEntity(n), tx));
            r = k.interactive(r);
            if picked == Some(n) {
                r = r.fill(i.selection);
            }
            people = people.child(col().w_full().px(f::inset()).child(r));
        }
        // The room the entities had while the words only grew, so the results under it hold still
        // as typing narrows three people to one.
        let room = f.entity_room.saturating_sub(mail.find_entities().len());
        head = head.child(people.child(el().h(36.0 * room as f32).a11y_hidden()));
    }
    for (n, (_, why)) in mail.find_problems().into_iter().enumerate() {
        head = head.child(line(&format!("find-problem-{n}"), why, k.c.danger.fg));
    }
    let answered = !f.answered.is_empty() && f.answered == crate::mail::find::engine_text(q);
    if q.is_empty() {
        if !mail.recent().is_empty() {
            head = head.child(row().key("recent-heading").h(36.0).pl(f::text_x()).items_end().pb(6.0).child(text("Recent searches").font(ty::HEADING).color(i.muted)).role("heading").label("Recent searches"));
            for (n, r) in mail.recent().iter().enumerate() {
                let words = r.clone();
                let b = row()
                    .key(format!("recent-{n}"))
                    .role("button")
                    .label(format!("Search for {r}"))
                    .w_full()
                    .h(36.0)
                    .pl(f::text_x() - 26.0)
                    .gap(10.0)
                    .center_y()
                    .radius(theme::depth::row())
                    .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                    .cursor(rune::Cursor::Pointer)
                    .child(icon(&glyphs::SEARCH, 14.0).color(i.faint).a11y_hidden())
                    .child(text(r.clone()).font(ty::ROW).color(i.text).truncate().a11y_hidden())
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::FindText(words.clone()), tx));
                head = head.child(col().w_full().px(f::inset()).child(k.interactive(b)));
            }
        }
        // Nothing searched and nothing recent: no line explaining the interface (60, 44); the
        // field's placeholder and the filters say what it does.
    } else if mail.find_scope_answered() && (answered || (!f.answered.is_empty() && (f.total > 0 || f.stale))) {
        // A query in flight keeps the last answer's results on screen, and its count line with
        // them: the head holds its height, so the list doesn't jump while the person types. A
        // sentence about a query names the one answered, not the one still being typed.
        let shown = if answered { q } else { f.answered.as_str() };
        let here = here_label(mail);
        let active_account = f.account.as_deref().and_then(|id| mail.directory().account(id)).map(|a| a.info.name.as_str());
        let place = active_account.unwrap_or(&here);
        let count = match (f.total, f.more) {
            (0, _) if f.everywhere && active_account.is_none() && shown.eq_ignore_ascii_case("is:pinned") => "No pinned conversations.".into(),
            (0, _) if f.everywhere && active_account.is_none() && shown.eq_ignore_ascii_case("is:watched") => "No watched conversations.".into(),
            (0, _) if f.everywhere && active_account.is_none() && shown.eq_ignore_ascii_case("is:muted") => "No muted conversations.".into(),
            (0, _) if f.everywhere && active_account.is_none() && shown.eq_ignore_ascii_case("is:expired") => "No unopened offers past their end date.".into(),
            (0, _) if f.everywhere && active_account.is_none() && shown.eq_ignore_ascii_case("is:sales") => "No mail filed as sales.".into(),
            (0, _) if f.everywhere && active_account.is_none() => format!("Nothing matches “{shown}” anywhere."),
            (0, _) => format!("Nothing in {place} matches “{shown}”."),
            (n, true) => format!("More than {} conversations", crate::mail::dir::grouped(n)),
            (1, _) => "1 conversation".to_owned(),
            (n, _) => format!("{} conversations", crate::mail::dir::grouped(n)),
        };
        let count = match active_account {
            Some(name) if f.total > 0 => format!("{count} in {name}"),
            _ => count,
        };
        // While older mail is still on its way, the results can't cover it: said with the count.
        let missing = |a: &&inbox_api::Account| f.account.as_ref().is_none_or(|id| a.info.id == *id) && a.info.kind != "synthetic" && matches!(a.backfill, inbox_api::BackfillState::NotStarted | inbox_api::BackfillState::Partial) && a.trouble.is_none();
        let accounts = &mail.directory().accounts;
        let partial = accounts.iter().filter(missing).any(|a| a.inventory.paused.is_none() && (a.inventory.eta.is_some() || matches!(a.sync, inbox_api::SyncState::Syncing { .. })));
        let paused = !partial && accounts.iter().filter(missing).any(|a| a.inventory.paused.is_some());
        let count = match (partial, paused, count.ends_with('.')) {
            (true, _, true) => format!("{count} Older mail is still downloading."),
            (true, _, false) => format!("{count} · older mail still downloading"),
            (false, true, true) => format!("{count} Older mail is paused."),
            (false, true, false) => format!("{count} · older mail paused"),
            _ => count,
        };
        let count_words = count.clone();
        // Said once: the status's name (its text is drawn, not read again: 68).
        let mut status = row().key("find-count").w_full().min_h(30.0).pl(f::text_x()).pr(12.0).gap(10.0).center_y().child(text(count.clone()).font(ty::UI).color(i.muted).a11y_hidden()).role("status").label(count);
        // Mail changed since: the results hold still until the person asks.
        if f.stale {
            status = status.child(text("·").font(ty::UI).color(i.faint).a11y_hidden()).child(small_button(k, "find-refresh".into(), "Mail changed · Refresh", Event::FindRefresh));
        }
        // Keep the way out beside the empty result: widen the scope or remove filters.
        if answered && f.total == 0 && !f.stale {
            let mut center = col().key("find-empty").w_full().h_full().center().pb(80.0).px(24.0).gap(12.0).child(text(count_words.clone()).font(ty::UI).color(i.muted).wrap().max_w(520.0).role("status"));
            let mut actions = row().gap(8.0).center_y();
            if !f.everywhere || f.account.is_some() {
                actions = actions.child(small_button(k, "find-wider".into(), "Search everywhere", Event::FindFilter(Filter::Scope(true))));
            }
            let sales = f.everywhere && f.account.is_none() && q.eq_ignore_ascii_case("is:sales");
            if sales {
                actions = actions.child(small_button(k, "find-sales-rule".into(), "Sales rule", Event::OpenSettingsAt(crate::mail::rules::SECTION)));
            } else if has_reset {
                actions = actions.child(small_button(k, "find-reset-empty".into(), "Reset filters", Event::FindFilter(Filter::Reset)));
            }
            if !f.everywhere || f.account.is_some() || has_reset || sales {
                center = center.child(actions);
            }
            empty = Some(center);
        } else {
            head = head.child(status);
        }
    } else {
        // No earlier count to keep: the count line's room, held.
        head = head.child(row().key("find-count").w_full().h(30.0));
    }
    if !q.is_empty() && f.indexing > 0 {
        head = head.child(line("find-indexing", "Indexing mail and attachments…".to_owned(), i.faint));
    }
    // The matches, as a virtual list: rows build as they scroll in, and the next page is asked
    // for before the person reaches the end.
    let kit = k.clone();
    // Headings among the hits: "Top results" over the first few, then by day (round 6).
    let found = std::rc::Rc::new(mail.found_rows());
    let n = found.len();
    let (keys_of, rows_of, seen_of) = (found.clone(), found.clone(), found.clone());
    // A fresh set of results is a list of its own: the virtual rows keep their scroll anchor by
    // row, and the last set's top row would hold this one scrolled down past its first results.
    let rows = col()
        .key(mail.found_key())
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            n,
            list::estimate(look),
            move |s: &App, i| {
                std::borrow::Cow::Owned(match keys_of.get(i) {
                    Some(crate::mail::FoundRow::Hit(h)) => s.mail.found_hits().get(*h).map_or_else(|| format!("find-gone-{i}"), |hit| crate::mail::key_str(&hit.row.key)),
                    Some(crate::mail::FoundRow::Heading(w)) => format!("find-heading-{w}"),
                    None => format!("find-gone-{i}"),
                })
            },
            move |s: &App, n| {
                let mail = &s.mail;
                let hit_at = match rows_of.get(n) {
                    Some(crate::mail::FoundRow::Hit(h)) => *h,
                    // A split's days as the inbox's list has them.
                    Some(crate::mail::FoundRow::Heading(words)) if split => return crate::parts::rows::column::header_row(&kit, words, n == 0, look.density),
                    Some(crate::mail::FoundRow::Heading(words)) => {
                        let ink = theme::ink(kit.dark);
                        return row().h(44.0).pl(f::text_x()).items_end().pb(6.0).child(text(words.clone()).font(weight(ty::HEADING, 450.0)).color(ink.muted).a11y_hidden()).role("heading").label(words.clone());
                    }
                    None => return el(),
                };
                let Some(hit) = mail.found_hits().get(hit_at) else { return el() };
                let t = &hit.row;
                let item = Item::Thread(t.key.clone());
                let state = list::state_of(mail, Some(&item));
                let key = t.key.clone();
                let open = item.clone();
                let marks = crate::parts::rows::column::Marks { matches: (!split).then_some(&hit.matches) };
                let selected = mail.is_picked(&t.key) || (mail.cursor().as_ref() == Some(&item) && !mail.picking());
                crate::parts::rows::column::set_keys_driving(mail.keys_driving());
                let row_key = crate::mail::key_str(&t.key);
                let style = (theme::look(), mail.keys_driving(), mail.in_sent(), f::text_x().to_bits(), f::sender().to_bits());
                let facts = (
                    t.facts.unread, t.facts.starred, t.facts.messages, t.facts.date, t.fresh,
                    t.facts.preview.len(), mail.has_draft(&t.key),
                    (t.facts.draft, t.facts.unread_count, t.facts.attachment, mail.is_picked(&t.key)),
                    (mail.sending_in(&t.key), crate::parts::rows::column::hold_words(mail, &t.key)),
                );
                let room = (crate::parts::rows::column::one_line_room() / 24.0).round() as i32;
                let match_sig = if split {
                    0usize
                } else {
                    hit.matches.subject.len()
                        ^ (hit.matches.preview.len() << 4)
                        ^ (hit.matches.sender.len() << 8)
                        ^ (hit.matches.addresses.len() << 12)
                        ^ (usize::from(hit.matches.body.is_some()) << 16)
                        ^ (hit.matches.subject.first().map_or(0, |r| r.0 ^ (r.1 << 8)) << 20)
                        ^ (hit.matches.preview.first().map_or(0, |r| r.0 ^ (r.1 << 8)) << 24)
                };
                let answered = mail.finder().map_or("", |f| f.answered.as_str());
                rune::memo(row_key, (facts, state, look, style, mail.picking(), mail.directory().row_meta_rev, room, match_sig, answered), || {
                    crate::parts::rows::column::thread_row_marked::<App>(&kit, mail, t, look, state, marks)
                })
                    .focus_selected(selected)
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                        let m = tx.mods();
                        let event = match &open {
                            Item::Thread(k) if m.shift => Event::PickTo(k.clone()),
                            Item::Thread(k) if m.cmd => Event::TogglePickOf(k.clone()),
                            _ => Event::Activate(open.clone()),
                        };
                        s.send(event, tx);
                    })
                    .on_secondary_press(move |s: &mut App, p, tx: &mut Tx| {
                        s.send(Event::Point(Item::Thread(key.clone())), tx);
                        list::open_menu::<App>(s, &key, p.into(), tx);
                    })
            },
        )
        .virtual_rows_version((f.answered.clone(), n, mail.revisions().list, theme::look(), look, format!("{:?}{}", mail.cursor(), mail.typing_search()), mail.list_focused(), mail.pick_rev()))
        .on_visible_rows(move |s: &mut App, r: std::ops::Range<usize>| {
            if r.end + 20 >= seen_of.len() {
                s.send_quiet(Event::FindMore);
            }
            false
        });
    // The results take the keys (Down from the field) here: the inbox under them is inert and
    // can't. Not a "find-" key, which holder() reads as the search field's own controls.
    let body = col().key("find-list").w_full().pt(if split { 4.0 } else { 0.0 }).pb(64.0).child(col().key(RESULTS_KEY).role("listbox").label("Search results").active_descendant(mail.cursor().map(|c| crate::mail::item_key(&c)).unwrap_or_default()).focusable(true).no_focus_ring().on_key(super::splits::tab_keys).w_full().child(col().key("find-rows").w_full().child(rows)));
    let scroll = col().key("find-scroll").label("Results").w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).scroll_margin(list::margin(look, "find-scroll")).items_center().child(body);
    // Whole the frame it opens, its results landing at once as they're typed for, and gone the
    // frame it closes, onto the list as it was (nothing of it fading over the list).
    let layer = col().key("find-layer").absolute(0.0, 0.0).w_full().h_full().fill(i.page).transition(rune::Transition::none()).instant_changes().children((!split).then(|| col().w_full().items_center().child(head)));
    if split && empty.is_some() {
        empty = Some(super::splits::nothing_here(k, &mail.list_name()));
    }
    let layer = match empty {
        Some(center) => layer.child(col().key("find-empty-room").w_full().grow(1.0).min_h(0.0).child(center)),
        None => layer.child(k.scroll_bar(scroll)),
    };
    layer.children(menu)
}

/// A quiet text button in a list (Check again, Undo).
fn small_button(k: &Kit, key: String, words: &str, event: Event) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key)
        .role("button")
        .label(words.to_owned())
        .h(f::target())
        .px(12.0)
        .center_y()
        .radius(theme::craft::KEY)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(text(words.to_owned()).font(weight(ty::UI, 520.0)).color(i.text).shrink().min_w(0.0).truncate().a11y_hidden())
        .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(event.clone(), tx));
    k.interactive(theme::craft::press(theme::craft::key(b, k.dark)))
}

/// Messages on their way or of unknown fate, as rows: to whom, the subject, where it stands
/// and what can be done (Undo in the hold, Check again and Send again when unsure).
fn sending_rows(s: &App, k: &Kit, holding: bool) -> Vec<El> {
    use crate::mail::SendingState as St;
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    mail.sending()
        .iter()
        // On its way (in its hold, or waiting to go) leads Sent; one that may not have gone leads
        // Drafts. A scheduled one isn't on its way yet: it's in Scheduled.
        .filter(|o| o.state != St::Scheduled && matches!(o.state, St::Holding | St::Waiting) == holding)
        .map(|o| {
            let (state, problem) = match o.state {
                St::Holding => (o.waiting.as_deref().unwrap_or("Sending…"), false),
                St::Waiting => (o.waiting.as_deref().unwrap_or("Waiting to send"), false),
                St::Unsure => ("Not sure it was sent", true),
                St::NotFound => ("Not sure it was sent: it isn't in Sent", true),
                St::Scheduled => ("", false),
                St::MaybeSent => (crate::words::MAYBE_SENT, true),
            };
            let to = if o.to.is_empty() { "No recipients".to_owned() } else { format!("To {}", o.to) };
            let subject = crate::words::subject(&o.subject);
            let mut acts = row().gap(6.0).center_y();
            match o.state {
                St::Holding => acts = acts.child(small_button(k, format!("undo-send-{}", o.id), "Undo", Event::UndoSend(o.id))),
                // Not sent yet, but its hold is over: it can still come back to be edited.
                St::Waiting => acts = acts.children(o.waiting.is_some().then(|| small_button(k, format!("try-send-{}", o.id), "Try now", Event::TrySend(o.id)))).child(small_button(k, format!("edit-send-{}", o.id), "Edit", Event::UndoSend(o.id))),
                St::Unsure => acts = acts.child(small_button(k, format!("check-{}", o.id), "Check again", Event::CheckAgain(o.id))),
                St::NotFound => acts = acts.child(small_button(k, format!("check-{}", o.id), "Check again", Event::CheckAgain(o.id))).child(small_button(k, format!("again-{}", o.id), "Send again", Event::SendAgain(o.id))),
                St::Scheduled => {}
                St::MaybeSent => acts = acts.child(small_button(k, format!("again-{}", o.id), "Send anyway", Event::SendAgain(o.id))).child(small_button(k, format!("edit-send-{}", o.id), "Edit", Event::UndoSend(o.id))),
            }
            let words = col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(text(to).font(weight(ty::ROW, 560.0)).color(i.text).truncate())
                .child(text(subject).font(ty::ROW).color(i.text).truncate())
                .child(text(state.to_owned()).font(ty::META).color(if problem { k.c.danger.fg } else { i.muted }));
            col().key(format!("out-row-{}", o.id)).w_full().px(f::inset()).child(row().w_full().py(12.0).pl(f::text_x() - f::inset()).pr(12.0).gap(12.0).center_y().child(words).child(acts))
        })
        .collect()
}

/// A row's height here, as the list's.
fn line_height() -> f32 {
    crate::parts::rows::column::row_height(inbox_core::Density::Default, f::phone())
}

/// A row set as the list's are: who, then the subject and how it starts, and what it ends with;
/// on a phone's width two lines.
fn line_row(r: El, who: El, subject: String, preview: String, preview_color: rune::Color, ink: rune::Color, end: El) -> El {
    let row_text = crate::parts::rows::column::ROW_TEXT;
    let subject = text(subject).font(row_text).color(ink).truncate().shrink();
    let preview = text(preview).font(row_text).color(preview_color).truncate_fade().grow(1.0).shrink().min_w(0.0);
    let r = r
        .w_full()
        .h(line_height())
        .pl(f::text_x() - f::inset())
        .pr(f::end() - f::inset())
        .radius(8.0)
        .center_y()
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer);
    if f::phone() {
        let top = row().w_full().gap(10.0).center_y().child(who.truncate().grow(1.0).shrink()).child(end);
        return r.child(col().grow(1.0).min_w(0.0).gap(1.0).child(top).child(row().w_full().gap(8.0).child(subject).child(preview)).a11y_hidden());
    }
    r.child(row().w(f::sender()).min_w(f::sender()).child(who.truncate().shrink()).a11y_hidden())
        .child(el().w(24.0))
        .child(row().grow(1.0).min_w(0.0).gap(14.0).clip_rounded(0.0).child(subject).child(preview).a11y_hidden())
        .child(el().w(16.0))
        .child(end.a11y_hidden())
}

/// The Drafts mailbox: every draft, the app's own and the server's (DraftRows), newest first,
/// each saying to whom, its subject and how it starts; a press opens it where it belongs, and
/// the app's own can be deleted (Undo brings it back). Messages that may not have gone lead.
pub fn drafts_list(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    // Drafts replaces the ordinary list, including its keyboard and accessibility focus.
    let mut viewport = col().key(list::KEY).role("listbox").label("Drafts").focusable(true).no_focus_ring().w_full().h_full().min_h(0.0);
    let mut body = col().key("draft-rows").w_full().pt(4.0).pb(64.0);
    let unsure = sending_rows(s, k, false);
    let rows_shown = unsure.len();
    if !unsure.is_empty() {
        body = body.child(row().key("unsure-heading").h(34.0).pl(f::text_x()).items_end().pb(6.0).child(text("Not sure these were sent").font(ty::HEADING).color(i.muted))).children(unsure).child(el().h(12.0));
    }
    let rows = mail.draft_rows();
    if rows.is_empty() && mail.sending().iter().all(|o| matches!(o.state, crate::mail::SendingState::Holding | crate::mail::SendingState::Waiting | crate::mail::SendingState::Scheduled)) {
        // Said once, where every empty mailbox says it.
        if rows_shown == 0 {
            let line = text("No drafts.").font(ty::UI).color(i.faint).role("status").label("No drafts.");
            return col().key("drafts-layer").transition(rune::Transition::none()).instant_changes().absolute(0.0, 0.0).w_full().h_full().fill(i.page).child(viewport.center().pb(80.0).child(line));
        }
    }
    for (n, d) in rows.iter().enumerate() {
        let to = if d.to.is_empty() { "No recipients yet".to_owned() } else { format!("To {}", d.to.join(", ")) };
        let subject = crate::words::subject(&d.subject);
        let failure = mail.draft_failure(&d.id).map(str::to_owned);
        let date = crate::words::draft_row_mark(d.local && !d.on_server, &mail.clock().list_date(d.date));
        let mark = match &failure {
            Some(_) => text("Not sent").font(weight(ty::META, 560.0)).color(k.c.danger.fg),
            None if !d.local => text("On the server").font(ty::META).color(i.faint),
            None => text(date.clone()).font(ty::META).color(i.muted),
        };
        let (preview, preview_color) = match failure {
            Some(why) => (why, k.c.danger.fg),
            None => (d.preview.clone(), i.faint),
        };
        let label = format!("Draft, {to}, {subject}, {date}");
        let who = text(to).font(weight(crate::parts::rows::column::ROW_TEXT, crate::parts::rows::column::SENDER_READ)).color(if d.to.is_empty() { i.muted } else { i.text });
        let here = n == mail.draft_at();
        if here {
            viewport = viewport.active_descendant(format!("draft-{}", d.id));
        }
        let mut r = row()
            .key(format!("draft-{}", d.id))
            .role("option")
            .label(label)
            .position_in_set(n + 1, rows.len())
            .hover_group()
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::OpenDraftRow(n), tx));
        // Under a finger there's no hover to see it by: Discard is in the draft.
        let delete = d.local && !f::touch();
        let end = if delete { mark.group_opacity(1.0, 0.0) } else { mark };
        r = line_row(r, who, subject, preview, preview_color, i.text, end);
        if delete {
            let del = row()
                .key(format!("delete-draft-{n}"))
                .role("button")
                .label("Delete draft")
                .help("Delete draft")
                .size(28.0, 28.0)
                .center()
                .radius(7.0)
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(icon(&icons::TRASH, 15.0).color(i.muted).a11y_hidden())
                .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::DeleteDraftRow(n), tx))
                .pin(None, Some((line_height() - 28.0) / 2.0), Some(f::end() - f::inset() - 6.0), None)
                .group_opacity(0.0, 1.0);
            r = r.child(k.interactive(del));
        }
        if here {
            r = r.fill(i.selected).focus_selected(true);
        }
        body = body.child(col().key(format!("draft-row-{n}")).w_full().px(f::inset()).child(k.interactive(r)));
    }
    let scroll = viewport.scroll(rune::ScrollSpec { stick_bottom: false }).items_center().child(body);
    col().key("drafts-layer").transition(rune::Transition::none()).instant_changes().absolute(0.0, 0.0).w_full().h_full().fill(i.page).child(k.scroll_bar(scroll))
}

/// The Scheduled place: each message waiting for its time, soonest first, saying to whom, when it
/// goes, its subject and how it starts. Return or a press opens it (Edit, Send now, Cancel).
pub fn scheduled_list(s: &App, k: &Kit) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    let mut body = col().key("sched-rows").role("listbox").label(crate::words::SCHEDULED).w_full().pt(4.0).pb(64.0);
    let at = mail.sched_at();
    for (n, o) in mail.scheduled().into_iter().enumerate() {
        let to = if o.to.is_empty() { "No recipients".to_owned() } else { format!("To {}", o.to) };
        let subject = crate::words::subject(&o.subject);
        let when = o.at_ms.map(|t| crate::words::goes_at(mail.clock(), t)).unwrap_or_default();
        let preview = s.composer.outbox.outgoing.iter().find(|x| x.id == o.id).map(|x| x.draft.fields.body.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let mut r = row()
            .key(format!("sched-{}", o.id))
            .role("option")
            .label(format!("{subject}, {when}"))
            .on_press_tx(move |s: &mut App, tx: &mut Tx| s.send(Event::OpenScheduled(n), tx));
        r = line_row(r, text(to).font(weight(crate::parts::rows::column::ROW_TEXT, crate::parts::rows::column::SENDER_READ)).color(i.text), subject.clone(), preview, i.faint, i.text, text(when.clone()).key("goes").font(ty::META).color(i.muted));
        if n == at {
            r = r.fill(i.selected).focus_selected(true);
        }
        body = body.child(col().key(format!("sched-row-{n}")).w_full().px(f::inset()).child(k.interactive(r)));
    }
    let scroll = col().key("sched-scroll").w_full().h_full().min_h(0.0).scroll(rune::ScrollSpec { stick_bottom: false }).items_center().child(body);
    col().key("sched-layer").transition(rune::Transition::none()).instant_changes().absolute(0.0, 0.0).w_full().h_full().fill(i.page).child(k.scroll_bar(scroll))
}

/// The scheduled message under the Scheduled place's cursor.
pub fn sched_cursor(s: &App) -> Option<&crate::compose::Outgoing> {
    let id = s.mail.scheduled().get(s.mail.sched_at())?.id;
    s.composer.outbox.outgoing.iter().find(|o| o.id == id)
}

/// "More": every action on the conversation in a menu, Reply all, Forward, Label and Move
/// included, as a right-click on its row offers them.
pub fn more_button(k: &Kit, key: inbox_api::Key) -> El {
    more_key(k, MORE_KEY).on_press_tx(move |s: &mut App, tx: &mut Tx| {
        list::open_menu::<App>(s, &key, MORE_KEY.into(), tx);
    })
}

/// When the window buttons crowd out the title, keep Search and Compose together.
pub fn browse_more(k: &Kit) -> El {
    const KEY: &str = "files-more";
    more_key(k, KEY).on_press_tx(|s: &mut App, tx: &mut Tx| {
        let menu = crate::popup::Menu::new()
            .item(rune::PopupItem::new("search", "Search"))
            .item(rune::PopupItem::new("compose", "New message"));
        s.popup_menu(tx, menu, KEY, |s: &mut App, picked, tx| match picked {
            Some("search") => s.send(Event::FindOpen, tx),
            Some("compose") => s.send(Event::Compose(crate::compose::Mode::New), tx),
            _ => {}
        });
    })
}

fn more_key(k: &Kit, key: &'static str) -> El {
    let i = theme::ink(k.dark);
    let b = row()
        .key(key)
        .role("button")
        .label("More actions")
        .help("More actions")
        .size(f::target(), f::target())
        .center()
        .radius(8.0)
        .focusable(true)
        .focus_ring(2.0, 1.0, i.accent)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
        .child(icon(&icons::MORE, 16.0).color(i.muted).a11y_hidden());
    k.interactive(theme::craft::press(theme::craft::key(b, k.dark)))
}

/// A problem with the mail coming in that lasts: an account's, or the Mac being offline.
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    /// The account's id; None: the Mac is offline (every account).
    pub account: Option<String>,
    /// In its line's words (`parts::accounts::trouble_words`), the account named where there
    /// are several: what's wrong, since when.
    pub words: String,
    /// Only the person can fix it (signing in again, a certificate): the stronger tone.
    pub needs: bool,
    /// What its notice's button does: Try again, or Sign in again (none offline).
    pub action: crate::mail::UndoRef,
    /// Which problem it is, so a different one of the same account (not syncing, then signing
    /// in) is said again while the same one going on isn't.
    pub what: String,
}

/// Every lasting problem with the mail coming in, each said once as a notice as it starts
/// (`app::tend_troubles`) and on its account's own line while it lasts: the drawer's foot, the
/// right column's foot (`aside`), Settings. Never a line over the list (it moved the list down
/// for as long as the problem lasted). Plainly offline, nothing failing yet, is one, without an
/// account.
pub fn troubles(mail: &crate::mail::Mail) -> Vec<Trouble> {
    let dir = mail.directory();
    let own: Vec<&inbox_api::Account> = dir.accounts.iter().filter(|a| a.info.kind != "synthetic").collect();
    let mut out = Vec::new();
    for a in &own {
        let Some((words, needs)) = crate::parts::accounts::trouble_words(mail, a) else { continue };
        let words = if own.len() > 1 { format!("{}: {words}", a.info.name) } else { words };
        let sign_in = needs && crate::parts::accounts::sign_in_refused(a) || a.trouble.is_some_and(|t| t.kind == inbox_api::TroubleKind::SignIn);
        let id = a.info.id.clone();
        let action = if sign_in { crate::mail::UndoRef::SignIn(id.clone()) } else { crate::mail::UndoRef::Retry(id.clone()) };
        let what = format!("{:?} {needs} {sign_in}", a.trouble.map(|t| t.kind));
        out.push(Trouble { account: Some(id), words, needs, action, what });
    }
    if out.is_empty() && !own.is_empty() && own.iter().all(|a| a.prefetch.path == inbox_api::NetworkPath::Offline) {
        out.push(Trouble { account: None, words: crate::words::OFFLINE_LINE.to_owned(), needs: false, action: crate::mail::UndoRef::None, what: "offline".to_owned() });
    }
    out
}

/// The selection's filing button: "Label…" (L) while every pick is a Gmail conversation,
/// else "Move to…" (V), the word both kinds share (round 18: a folder is never "labeled"; picks
/// in several accounts are declined in the menu, 7W1).
fn file_button(mail: &crate::mail::Mail, k: &Kit) -> El {
    let dir = mail.directory();
    let folders = if mail.picking_everything() {
        match dir.account_of(&mail.route().scope) {
            Some(a) => crate::mail::dir::folders(a),
            None => dir.accounts.iter().any(crate::mail::dir::folders),
        }
    } else {
        dir.accounts.iter().any(|a| crate::mail::dir::folders(a) && mail.picked().iter().any(|p| p.account == a.info.id))
    };
    if folders {
        glyph_button(k, "pick-move", &glyphs::FOLDER, &format!("{}…", crate::words::MOVE_TO), primary("move").as_ref().map(key_label), false, Event::CommandsWith("Move to ".into()))
    } else {
        glyph_button(k, "pick-label", &icons::TAG, &format!("{}…", crate::words::LABEL), primary("label").as_ref().map(key_label), false, Event::CommandsWith("Label as ".into()))
    }
}

/// With conversations picked: how many, what to do with all of them, the rest of the mailbox
/// when more than are loaded, and Clear, in the floating bar at the list's foot
/// (dock.rs). It stood under the band, the list's width, pushing the rows down (Ryan,
/// 2026-12-02: "move this down to our floating bar on the bottom").
pub fn selection_bar(s: &App, k: &Kit, room: f32) -> Option<El> {
    let mail = &s.mail;
    // The attachment browser takes the list's place: its picks are not the person's there.
    if !mail.picking() || mail.browsing() {
        return None;
    }
    let i = theme::ink(k.dark);
    let n = mail.picked_count();
    let count = if mail.selecting_matches() { "Selecting…".to_owned() } else if mail.picking_everything() { format!("All {} selected", crate::mail::dir::grouped(n)) } else { format!("{} selected", crate::mail::dir::grouped(n)) };
    let all_starred = mail.all_picked_marked(true);
    let all_read = mail.all_picked_marked(false);
    // In Trash and Spam, what's done there.
    let held = |key: &inbox_api::Key| mail.in_trash(key) || mail.in_spam(key);
    let can = |f: fn(&crate::mail::dir::Rights) -> bool| mail.picked().iter().any(|key| !held(key) || f(&mail.rights(key)));
    let more = mail.more_to_pick_words();
    // Touch targets grow to 40 pt on small windows. Keep the count and
    // Clear inside the tray even with six-digit selections in Zen.
    let compact = room < 6.0 * f::target() + 210.0 || (more.is_some() && (mail.split_on() || room < 720.0));
    let tight = compact && room < 6.0 * f::target() + 94.0;
    let gap = if tight { 1.0 } else if compact { 4.0 } else { 6.0 };
    let actions = row()
        .key("pick-actions")
        .gap(gap)
        .center_y()
        .children(can(|r| r.archive).then(|| glyph_button(k, "pick-archive", &icons::ARCHIVE, &format!("{} ({n})", crate::words::ARCHIVE), primary("archive").as_ref().map(key_label), false, Event::Archive).transition(super::dock::fade())))
        .children(can(|r| r.trash).then(|| glyph_button(k, "pick-delete", &icons::TRASH, &format!("Delete {n}"), primary("delete").as_ref().map(key_label), false, Event::Delete).transition(super::dock::fade())))
        .child(glyph_button(k, "pick-star", if all_starred { &glyphs::STAR_FILLED } else { &glyphs::STAR }, if all_starred { "Remove star" } else { "Star" }, primary("star").as_ref().map(key_label), false, Event::ToggleStar))
        .child(glyph_button(k, "pick-read", if all_read { &icons::ENVELOPE } else { &icons::ENVELOPE_OPEN }, if all_read { "Mark as unread" } else { "Mark as read" }, read_key(!all_read).as_ref().map(key_label), false, Event::ToggleRead))
        .child(file_button(mail, k));
    let number = match (compact, mail.selecting_matches()) {
        (true, true) => "…".to_owned(),
        (true, false) => crate::mail::dir::grouped(n),
        _ => count.clone(),
    };
    let status = text(number).key("pick-count").label(count.clone()).help(count).font(rune::TextStyle { features: "'tnum' 1", ..weight(if tight { ty::META } else { ty::UI }, 560.0) }).color(i.text).pl(if tight { 0.0 } else if compact { 4.0 } else { 10.0 }).pr(if tight { 1.0 } else { 4.0 }).role("status");
    let mut line = row()
        .key("selection-line")
        .role("toolbar")
        // Named for what it is; the count inside it is its status, said once (80).
        .label("Selection")
        .gap(if compact { gap } else { 8.0 })
        .center_y()
        .transition(super::dock::fade())
        .child(status)
        .child(actions);
    // Keep the full scope of a mailbox-wide action legible above the keys.
    let all = more.map(|words| small_button(k, "pick-everything".into(), &words, Event::PickEverything).help(words).transition(super::dock::fade()));
    if compact {
        line = line.child(glyph_button(k, "pick-clear", &glyphs::CLOSE, "Clear selection", Some("Esc".into()), false, Event::ClearPicks));
        return Some(match all {
            Some(button) => col().gap(4.0).items_center().child(button.max_w(room)).child(line),
            None => line,
        });
    }
    Some(line.children(all).child(small_button(k, "pick-clear".into(), "Clear", Event::ClearPicks)))
}

