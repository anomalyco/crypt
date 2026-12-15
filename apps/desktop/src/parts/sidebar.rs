//! The folders' drawer and the optional docked sidebar: every place the person can go (the
//! inbox, starred, the account's drafts, sent, archive, spam and trash, then its labels or
//! folders, nested), with unread counts where they mean something; with several accounts,
//! each account's inbox, the one in view opened to the rest. The account and Settings sit at
//! its foot. Quiet text rows: the current one has a soft fill and heavier type.

use inbox_core::MailScope;
use rune::{El, Icon, Tx, col, el, icon, row, text};
use rune_kit::{Kit, glyphs};

use crate::app::App;
use crate::host::Host;
use crate::mail::dir::Rights;
use crate::mail::{Event, Glyph, Mail, SwitchEntry};
use crate::parts::keycap;
use crate::theme::{self, ty, weight};
use crate::theme::Craft as _;
use crate::{icons, keys};

/// The drawer's width.
pub const WIDTH: f32 = 300.0;

thread_local! {
    /// Where each entry's row is in the window (by its index in the visible navigation), as layout
    /// last put it: rows dragged from the list find their target here (a handler can't read
    /// layout).
    static NAV_RECTS: std::cell::RefCell<std::collections::HashMap<usize, [f32; 4]>> = Default::default();
    /// The dock's visible portion: scrolled-off entries aren't drop targets behind the footer.
    static DOCK_CLIP: std::cell::Cell<Option<[f32; 4]>> = const { std::cell::Cell::new(None) };
    /// The sidebar is open in this frame (set where a layout draws it): with it closed, clipped
    /// to nothing or another layout's, its rows' last places are no targets.
    static SIDEBAR_SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The start of a frame's view: the sidebar isn't shown until a layout says it is.
pub fn begin_frame() {
    SIDEBAR_SHOWN.with(|s| s.set(false));
}

/// This frame's layout draws the sidebar open.
pub fn shown_this_frame() {
    SIDEBAR_SHOWN.with(|s| s.set(true));
}

/// The sidebar entry whose row is under `at` (window points).
pub fn entry_at(at: [f32; 2]) -> Option<usize> {
    if !SIDEBAR_SHOWN.with(std::cell::Cell::get) {
        return None;
    }
    let inside = |[x, y, w, h]: [f32; 4]| at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h;
    if DOCK_CLIP.get().is_some_and(|rect| !inside(rect)) {
        return None;
    }
    NAV_RECTS.with_borrow(|m| m.iter().find(|(_, rect)| inside(**rect)).map(|(n, _)| *n))
}

/// A sidebar row's height.
const ROW: f32 = 32.0;
/// The foot's glyph buttons beside Try again: the 28 pt target the app keeps.
const SMALL: f32 = 28.0;
/// How far a nested label steps in.
const NEST: f32 = 16.0;
/// The keys' column at a row's end ("G I"), kept on every row so the counts line up.
const KEYS_W: f32 = 30.0;

/// A navigation entry's glyph.
pub fn glyph(g: Glyph) -> &'static Icon {
    match g {
        Glyph::Inbox | Glyph::Account => &icons::TRAY,
        Glyph::Starred => &glyphs::STAR,
        Glyph::Drafts => &icons::DRAFT,
        Glyph::Sent => &icons::SENT,
        Glyph::Archive => &icons::ARCHIVE,
        Glyph::Spam => &icons::SPAM,
        Glyph::Trash => &icons::TRASH,
        Glyph::Label => &icons::TAG,
        Glyph::Folder => &glyphs::FOLDER,
        Glyph::Scheduled => &icons::CLOCK,
    }
}

fn count(k: &Kit, n: usize, strong: bool) -> El {
    let i = theme::ink(k.dark);
    text(n.to_string()).key("count").font(if strong { weight(ty::META, 560.0) } else { ty::META }).color(if strong { i.muted } else { i.faint }).a11y_hidden()
}

/// One pressable row: an 18 point lead, the label, then a count or keys.
fn nav_row(k: &Kit, key: String, lead: El, label: &str, current: bool, trailing: Option<El>) -> El {
    let i = theme::ink(k.dark);
    let mut r = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, i.accent)
        .w_full()
        .h(theme::frame::target())
        // Its glyph under the band's, its words on the rows' text.
        .pl(theme::frame::dot_x() - theme::frame::inset() - 9.0)
        .pr(12.0)
        .gap((theme::frame::text_x() - theme::frame::dot_x() - 9.0).max(6.0))
        .center_y()
        // Concentric with the sheet it's in (theme::depth).
        .radius(theme::depth::row())
        .hover(i.hover)
        .press(i.pressed)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
        .child(row().key("lead").size(18.0, 18.0).center().child(lead).a11y_hidden())
        .child(text(label.to_owned()).key("label").font(if current { ty::NAV_CURRENT } else { ty::NAV }).color(i.text).truncate().grow(1.0).shrink().a11y_hidden())
        .children(trailing);
    if current {
        r = r.checked(true);
    }
    r
}

/// Whether an entry is where the list is: the inbox row also stands for a lone account's inbox.
/// While search is open it is the one current row: the list shows its results, Escape leaves
/// it, and the mailbox it looks in is named in its own band.
fn is_here(mail: &Mail, e: &SwitchEntry) -> bool {
    mail.finder().is_none() && in_scope(mail, e)
}

/// Whether an entry is the mailbox in view (search looks in it while open).
fn in_scope(mail: &Mail, e: &SwitchEntry) -> bool {
    let here = &mail.route().scope;
    if *here == e.scope {
        return true;
    }
    e.scope == MailScope::Inboxes && mail.directory().accounts.len() == 1 && matches!(here, MailScope::Mailbox(id) if mail.directory().inbox_of(&mail.directory().accounts[0].info.id).is_some_and(|b| b.id == id.as_str()))
}

fn entry_row<S: Host>(k: &Kit, mail: &Mail, n: usize, e: &SwitchEntry, open: bool, chord: Option<&'static str>, docked: bool) -> El {
    let i = theme::ink(k.dark);
    let active = !docked && matches!(mail.overlay(), crate::mail::Overlay::Switcher { active } if *active == n);
    let current = is_here(mail, e) && (!docked || mail.browse_place().is_none());
    let lead = match e.glyph {
        Glyph::Account | Glyph::Label | Glyph::Folder if docked => icon(glyph(e.glyph), 14.0).color(if current { i.text } else { i.faint }),
        Glyph::Account | Glyph::Label | Glyph::Folder => el(),
        g => icon(glyph(g), 16.0).color(if current { i.text } else { i.muted }),
    };
    // No "Read-only" badge in normal use: it reads as something wrong. A refused change says
    // so, with Allow changes, where it happens; Settings has the account's state.
    let trailing = (e.unread > 0).then(|| if docked { docked_count(k, e.unread, e.strong, current) } else { count(k, e.unread, e.strong) });
    let label = if e.unread > 0 && e.strong { format!("{}, {} unread", e.label, e.unread) } else { e.label.clone() };
    // A label with labels under it: a chevron after its name opens them (closed until opened,
    // and kept as left).
    let disclose = e.kids.then(|| {
        let id = e.id.clone().unwrap_or_default();
        let b = row()
            .key(if docked { format!("left-open-{n}") } else { format!("nav-open-{n}") })
            .role("button")
            .label(crate::words::nested_in(e.glyph == Glyph::Folder, open, &e.label))
            .expanded(open)
            .focusable(true)
            .focus_ring(2.0, 0.0, i.accent)
            .size(22.0, 22.0)
            .center()
            .radius(6.0)
            .hover(i.hover)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
            .cursor(rune::Cursor::Pointer)
            .child(icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 10.0).color(i.faint).a11y_hidden())
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::ToggleLabel(id.clone()), tx));
        k.interactive(b)
    });
    // Its count, then the pair of keys that goes there, one under the other down the drawer: every
    // row keeps that column (a label's chevron stands in it), so the counts make one column too.
    // A phone has no keys, so its counts stand at the row's end.
    let end = if docked || theme::frame::touch() {
        disclose
    } else {
        // The keys start together ("G I" over "G S"); a chevron keeps to the column's end.
        Some(match disclose {
            Some(d) => row().w(KEYS_W).justify_end().center_y().child(d),
            None => row().w(KEYS_W).center_y().children(chord.map(|c| keycap::words(k, c))),
        })
    };
    let trailing = match (trailing, end) {
        (Some(t), Some(d)) => Some(row().gap(10.0).center_y().child(t).child(d)),
        (t, d) => t.or(d),
    };
    // A right-click: Mark All as Read on any mailbox or label with unread mail; on the
    // person's own Gmail labels, New label…, Rename… and Delete… (the engine's round 5).
    let unread = mail.directory().unread(&e.scope);
    // One engine action where the mailbox allows it; row by row only for the one in view.
    let can_read = unread > 0 && !e.read_only && (mail.one_action_in(&e.scope) || in_scope(mail, e));
    let own = e.role == Some(crate::mail::dir::Role::Other) && !e.read_only;
    // The label's account, id and whole name ("Projects/Inbox app"), on Gmail.
    let gmail_label = match (&e.account, &e.scope) {
        (Some(account), MailScope::Mailbox(id)) if own && mail.directory().account(account).is_some_and(|a| a.info.kind == "google") => mail.directory().mailbox(id).map(|b| (account.clone(), id.as_str().to_owned(), b.name.clone())),
        _ => None,
    };
    let menu_scope = e.scope.clone();
    let space = e.scope.mailbox_id().starts_with(inbox_api::SPACE_SCOPE).then(|| e.label.clone());
    let new_space = e.scope == MailScope::Inboxes && mail.directory().accounts.len() > 1;
    let pin = match &e.scope {
        MailScope::Mailbox(id) if mail.can_pin(id.as_str()) => Some((id.as_str().to_owned(), mail.is_pinned(id.as_str()))),
        _ => None,
    };
    let r = if docked {
        let scope = e.scope.clone();
        let key = match &scope {
            _ if space.is_some() => format!("left-space-{n}"),
            MailScope::Mailbox(id) => format!("left-mailbox-{}", id.as_str()),
            _ => format!("left-nav-{n}"),
        };
        let mut r = docked_row(k, key.clone(), lead, &e.label, current, trailing)
            .label(label)
            .pl(10.0 + f32::from(e.depth) * DOCKED_NEST)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                navigate(s, Event::SetScope(scope.clone()), tx);
                tx.scroll_into_view_in("left-sidebar-scroll", key.clone());
            });
        if own && mail.directory().accounts.len() > 1 && mail.docked_account().is_none()
            && let Some(a) = e.account.as_deref().and_then(|id| mail.directory().account(id))
        {
            r = r.help(format!("{} · {}", e.label, a.info.name));
        }
        r
    } else {
        nav_row(k, format!("nav-{n}"), lead, &e.label, current, trailing)
            .label(label)
            .pl(theme::frame::dot_x() - theme::frame::inset() - 9.0 + f32::from(e.depth) * NEST)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::SwitcherPick(n), tx))
    };
    let r = r
        .on_secondary_press(move |s: &mut S, p, tx| {
            use crate::popup::Menu as PopupMenu;
            use rune::PopupItem;
            let mut menu = PopupMenu::new().item(PopupItem::new("read-all", crate::words::title(crate::words::MARK_ALL_READ, false)).enabled(can_read));
            if space.is_some() {
                menu = menu.item(PopupItem::new("edit-space", crate::words::title("Edit space", true)));
            } else if new_space {
                menu = menu.item(PopupItem::new("new-space", crate::words::title("New space", true)));
            }
            if let Some((_, on)) = &pin {
                menu = menu.item(PopupItem::new("pin", crate::words::title(if *on { crate::words::UNPIN } else { crate::words::PIN }, false)));
            }
            if gmail_label.is_some() {
                menu = menu
                    .separator()
                    .item(PopupItem::new("new", crate::words::title(crate::words::NEW_LABEL, true)))
                    .item(PopupItem::new("rename", crate::words::title(crate::words::RENAME, true)))
                    .item(PopupItem::new("delete", crate::words::title(crate::words::DELETE, true)));
            }
            let scope = menu_scope.clone();
            let space = space.clone();
            let label = gmail_label.clone();
            let pin = pin.clone();
            s.popup_menu(tx, menu, p, move |s: &mut S, picked, tx| match (picked, &label) {
                (Some("pin"), _) => {
                    if let Some((id, _)) = &pin {
                        s.send(Event::TogglePin(id.clone()), tx);
                    }
                }
                (Some("read-all"), _) => s.send(Event::MarkAllRead(scope.clone()), tx),
                (Some("new-space"), _) => s.send(Event::Space(crate::mail::spaces::Act::New), tx),
                (Some("edit-space"), _) => {
                    if let Some(name) = &space {
                        s.send(Event::Space(crate::mail::spaces::Act::Edit(name.clone())), tx);
                    }
                }
                (Some("new"), Some((account, _, _))) => s.send(Event::LabelNew(account.clone()), tx),
                (Some("rename"), Some((account, id, name))) => s.send(Event::LabelRenameAsk { account: account.clone(), label: id.clone(), name: name.clone() }, tx),
                (Some("delete"), Some((account, id, name))) => s.send(Event::LabelDeleteAsk { account: account.clone(), label: id.clone(), name: name.clone() }, tx),
                _ => {}
            });
        });
    let r = if active { r.fill(i.selected) } else { r };
    // A chevron stands in the keys' column like the keys, at the same edge (on a phone, its end).
    let r = if e.kids && theme::frame::touch() { r.pr(4.0) } else { r };
    // The modal drawer can open over the dock for keyboard navigation. It must not
    // replace the dock's drop targets with its own.
    if !docked && mail.left_sidebar_on() {
        return r;
    }
    let r = r.on_layout_tx(move |_s: &mut S, rect, tx: &mut Tx| {
        NAV_RECTS.with_borrow_mut(|m| m.insert(n, rect));
        tx.live_only();
    });
    // Rows dragged over it: marked where a drop does something here, nothing where it doesn't.
    match mail.row_drag() {
        Some(d) if d.over == Some(n) && mail.drop_event(d, n).is_some() => {
            let i = theme::ink(k.dark);
            r.fill(i.selection)
        }
        _ => r,
    }
}

/// What the sidebar shows of its entries: every place, and of each account's labels those in
/// use (unread, gone to lately, or where the list is), at most `SHOWN` of them, the rest behind
/// "More labels"; a label's nested ones only while it's open (or the list is in one of them).
enum Shown {
    /// An entry, and whether its nested labels show (opened, or the list is in one of them).
    Entry(usize, bool),
    /// "More labels (n)", or "Fewer labels" with every one showing ("folders" for a folder
    /// account's).
    More { hidden: usize, all: bool, folders: bool },
}

/// The entries in sight, in order: what the drawer's arrows move over.
pub fn visible(mail: &Mail) -> Vec<usize> {
    shown(mail, &mail.switcher_entries(), false).into_iter().filter_map(|s| if let Shown::Entry(n, _) = s { Some(n) } else { None }).collect()
}

/// Labels shown before the rest fold behind "More labels".
const SHOWN: usize = 8;

fn shown(mail: &Mail, entries: &[SwitchEntry], docked: bool) -> Vec<Shown> {
    let fold = mail.labels();
    let here = |e: &SwitchEntry| in_scope(mail, e);
    let mut out = Vec::new();
    let mut n = 0;
    while n < entries.len() {
        if entries[n].role != Some(crate::mail::dir::Role::Other) || entries[n].id.is_none() {
            out.push(Shown::Entry(n, false));
            n += 1;
            continue;
        }
        // The drawer folds each account separately. The dock pools the accounts' labels
        // in one section with a single More button.
        let mut end = n;
        while end < entries.len() && entries[end].role == Some(crate::mail::dir::Role::Other)
            && (docked || (entries[end].account == entries[n].account && (end == n || entries[end].group.is_none())))
        {
            end += 1;
        }
        let run = &entries[n..end];
        let index_of = |id: &str| run.iter().position(|e| e.id.as_deref() == Some(id));
        let parent_of = |j: usize| run[j].parent.as_deref().and_then(index_of);
        // In use: unread, gone to lately, or where the list is, itself or below it.
        let mut used = vec![false; run.len()];
        let mut rank = vec![usize::MAX; run.len()];
        for (j, e) in run.iter().enumerate() {
            let visit = e.id.as_ref().and_then(|id| fold.visits.iter().position(|v| v == id));
            let r = if here(e) { 0 } else if e.unread > 0 || e.has_unread { 1 + visit.unwrap_or(16) } else { visit.map_or(usize::MAX, |v| 40 + v) };
            if r == usize::MAX {
                continue;
            }
            let mut at = Some(j);
            while let Some(x) = at {
                used[x] = true;
                rank[x] = rank[x].min(r);
                at = parent_of(x);
            }
        }
        let tops: Vec<usize> = (0..run.len()).filter(|&j| parent_of(j).is_none()).collect();
        let folding = tops.len() > SHOWN + 1;
        let keep: std::collections::HashSet<usize> = if folding && !fold.all {
            let mut by: Vec<usize> = tops.iter().copied().filter(|&j| docked || used[j]).collect();
            by.sort_by_key(|&j| (rank[j], j));
            by.into_iter().take(SHOWN).collect()
        } else {
            tops.iter().copied().collect()
        };
        // Where the list is: its labels' parents open themselves.
        let on_path = |j: usize| run.iter().enumerate().any(|(x, e)| here(e) && {
            let mut at = parent_of(x);
            let mut hit = false;
            while let Some(p) = at {
                if p == j { hit = true; break; }
                at = parent_of(p);
            }
            hit
        });
        let is_open = |j: usize| run[j].id.as_ref().is_some_and(|id| fold.open.contains(id)) || on_path(j);
        let visible = |j: usize| -> bool {
            let mut at = j;
            while let Some(p) = parent_of(at) {
                if !is_open(p) {
                    return false;
                }
                at = p;
            }
            keep.contains(&at)
        };
        let mut hidden = 0;
        for (j, e) in run.iter().enumerate() {
            if visible(j) {
                out.push(Shown::Entry(n + j, e.kids && is_open(j)));
            } else if parent_of(j).is_none() {
                hidden += 1;
            }
        }
        if folding {
            out.push(Shown::More { hidden, all: fold.all, folders: run.iter().all(|e| e.glyph == Glyph::Folder) });
        }
        n = end;
    }
    out
}

fn more_labels<S: Host>(k: &Kit, n: usize, hidden: usize, all: bool, folders: bool) -> El {
    let words = crate::words::more_mailboxes(folders, hidden, all);
    nav_row(k, format!("nav-more-{n}"), el(), &words, false, None)
        .expanded(all)
        .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::ToggleAllLabels, tx))
}

/// A group's name over its rows ("Labels", "Folders").
fn group(k: &Kit, name: &str) -> El {
    let i = theme::ink(k.dark);
    row().h(30.0).pl(theme::frame::text_x() - theme::frame::inset()).items_end().pb(7.0).child(text(name.to_owned()).font(ty::META).color(i.faint)).role("heading").label(name.to_owned())
}

/// Whether any account can write (a read-only Google account offers it, and asks to allow
/// changes on the first try).
pub fn can_compose(mail: &Mail) -> bool {
    let dir = mail.directory();
    dir.accounts.iter().any(|a| crate::compose::can_account(a) != crate::compose::Can::No)
}

/// The drawer: the places, over the list from the left, as tall as the tray; `top` is where the
/// tray starts under the band. Esc, ← or a press outside closes it.
pub fn drawer<S: Host>(k: &Kit, mail: &Mail, accounts: &crate::accounts::Accounts, top: f32, update: bool) -> El {
    let i = theme::ink(k.dark);
    let mut body = col().key("nav-body").w_full().px(theme::frame::inset()).pb(16.0);
    let entries = mail.switcher_entries();
    let places = mail.go_places();
    let seen = shown(mail, &entries, false);
    // Rows folded away or gone since aren't targets.
    let seen_now: std::collections::HashSet<usize> = seen.iter().filter_map(|s| if let Shown::Entry(n, _) = s { Some(*n) } else { None }).collect();
    if !mail.left_sidebar_on() {
        DOCK_CLIP.set(None);
        NAV_RECTS.with_borrow_mut(|m| m.retain(|n, _| seen_now.contains(n)));
    }
    let mut mores = 0;
    for show in seen {
        let (n, open) = match show {
            Shown::Entry(n, open) => (n, open),
            Shown::More { hidden, all, folders } => {
                body = body.child(more_labels::<S>(k, mores, hidden, all, folders));
                mores += 1;
                continue;
            }
        };
        let e = &entries[n];
        if let Some(g) = &e.group {
            body = body.child(el().h(14.0)).child(group(k, g));
        } else if e.group_start && n > 0 {
            body = body.child(el().h(14.0));
        }
        let chord = places.iter().find(|(_, p)| p.scope == e.scope).map(|(c, _)| crate::mail::commands::place_chord(*c));
        body = body.child(entry_row::<S>(k, mail, n, e, open, chord, false));
        if e.scope == MailScope::Inboxes {
            for (key, glyph, title, active, chord) in [
                ("nav-agenda", &icons::CALENDAR, "Agenda", mail.in_agenda(), 'c'),
                ("nav-files", &glyphs::FILE, "Files", mail.browse_place().is_some() && !mail.in_agenda(), 'f'),
            ] {
                let hint = (!theme::frame::touch()).then(|| row().w(KEYS_W).center_y().child(keycap::words(k, crate::mail::commands::place_chord(chord))));
                body = body.child(nav_row(k, key.into(), icon(glyph, 16.0).color(i.muted), title, active, hint)
                    .on_press_tx(move |s: &mut S, tx| s.send(Event::Go(chord), tx)));
            }
        }
        if e.scope == MailScope::Inboxes && mail.directory().accounts.len() > 1 {
            body = body.child(nav_row(k, "nav-new-space".into(), icon(&icons::PLUS, 14.0).color(i.muted), "New space…", false, None)
                .on_press_tx(|s: &mut S, tx| s.send(Event::Space(crate::mail::spaces::Act::New), tx)));
        }
    }
    let scroll = col()
        .key("nav-scroll")
        .role("navigation")
        .label("Folders")
        // The row the arrows are on, for a screen reader: the keys stay here as they move.
        .active_descendant(match mail.overlay() { crate::mail::Overlay::Switcher { active } => format!("nav-{active}"), _ => String::new() })
        .focusable(true)
        .no_focus_ring()
        .autofocus()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(16.0)
        .scroll_margin(20.0)
        .child(body);
    // A sheet (tier 3) floating over the tray it came out across, on the tray's own top edge and
    // a gutter in from the window's side and foot: the tray's corners, so the two register, and
    // the sheet's edge, light and shadow (theme::depth). Its first row keeps a row's inset from
    // its top, as its rows do from its sides.
    let g = theme::depth::gutter();
    let sheet = col()
        .key("nav-sheet")
        .w(WIDTH)
        .h_full()
        .min_h(0.0)
        .radius(theme::depth::TRAY)
        .fill(i.raised)
        .border(1.0, i.edge)
        .child(col().key("nav-held").w_full().h_full().min_h(0.0).pt(theme::frame::inset()).clip_rounded(theme::depth::TRAY).child(k.scroll_bar(scroll)).child(foot::<S>(k, mail, accounts, WIDTH, update)));
    let sheet = k.elevate(sheet, &k.elevation.overlay);
    col()
        .key("nav")
        .w(WIDTH + 2.0 * g + theme::frame::safe()[3])
        .h_full()
        .min_h(0.0)
        .pr(g)
        .pt(top)
        .pl(g + theme::frame::safe()[3])
        .pb(g + theme::frame::safe()[2])
        .child(sheet)
        .transition(rune::Transition::none())
}

/// The drawer in `layer` while it's open: the arrows or J and K move, Return goes, Escape or a
/// press outside closes. Rows being dragged open it too, to drop on (not modal then: the drag
/// keeps the pointer).
pub fn mount<S: Host>(k: &Kit, mail: &Mail, accounts: &crate::accounts::Accounts, top: f32, update: bool, layer: &mut Vec<El>) {
    let dragging = mail.row_drag().is_some();
    if !(matches!(mail.overlay(), crate::mail::Overlay::Switcher { .. }) || (dragging && !mail.left_sidebar_on())) {
        return;
    }
    shown_this_frame();
    // Out of the window's leading edge, where its glyph is, and back into it; what it holds
    // comes whole with it.
    let panel = drawer::<S>(k, mail, accounts, top, update).transition(crate::shell::turn::drawer()).instant_changes();
    if dragging {
        layer.push(panel.absolute(0.0, 0.0));
        return;
    }
    layer.push(el().key("drawer-scrim").absolute(0.0, 0.0).w_full().h_full().fill(theme::depth::scrim(k.dark)).transition(crate::shell::turn::drawer_scrim()).a11y_hidden());
    let close = |s: &mut S| s.send_quiet(Event::CloseOverlay);
    layer.push(panel.absolute(0.0, 0.0).role("dialog").label("Folders").modal(true, close).modal_click_outside(true));
}

/// The foot: the account (one of the person's own) and Settings.
/// The foot, with the mail store's state over it: the disk full, damage seen while running,
/// mail downloading again after a repair (quiet lines), or what a repair couldn't keep (a
/// notice that stays until OK).
fn foot<S: Host>(k: &Kit, mail: &Mail, accounts: &crate::accounts::Accounts, width: f32, update: bool) -> El {
    let i = theme::ink(k.dark);
    let body = foot_body::<S>(k, mail, accounts, width);
    let dir = mail.directory();
    // One quiet line each, nothing modal: what still works is the point.
    let quiet = |key: &str, words: &str| row().key(key.to_owned()).w_full().px(20.0).pt(8.0).child(text(words.to_owned()).font(ty::META).color(i.muted).wrap().w_full()).role("status");
    let mut lines = Vec::new();
    if dir.disk_full {
        lines.push(quiet("nav-disk-full", DISK_FULL));
    }
    // (A store that can't be read at all is said once, where the mail would be.)
    if dir.damaged && !dir.unreadable {
        lines.push(quiet("nav-store-damaged", crate::words::STORE_DAMAGED));
    }
    match mail.repair_now() {
        crate::mail::RepairNow::Repairing => lines.push(quiet("nav-store-repairing", crate::words::STORE_REPAIRING)),
        crate::mail::RepairNow::Refused => lines.push(quiet("nav-store-refused", crate::words::STORE_REFUSED)),
        crate::mail::RepairNow::Done => {}
    }
    // Older mail waiting for a better network, said once whole (the account's line says no more).
    // With Download anyway, for this session (6W8).
    let chip = |key: &str, words: &str, on: bool| {
        k.interactive(
            row()
                .key(key.to_owned())
                .role("button")
                .label(words)
                .focusable(true)
                .focus_ring(2.0, 1.0, i.accent)
                .h(26.0)
                .px(10.0)
                .center()
                .radius(7.0)
                .craft_key(k.dark)
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(text(words.to_owned()).font(weight(ty::META, 520.0)).color(i.text).a11y_hidden())
                .on_press_tx(move |s: &mut S, tx: &mut Tx| s.send(Event::DownloadAnyway(on), tx)),
        )
    };
    if let Some(reason) = paused(mail) {
        lines.push(col().key("nav-paused-wrap").w_full().gap(6.0).child(quiet("nav-paused", crate::words::backfill_paused(reason))).child(row().w_full().px(20.0).child(chip("nav-download-anyway", "Download anyway", true))));
    } else if dir.download_anyway && downloading_on_metered(mail) {
        lines.push(col().key("nav-anyway-wrap").w_full().gap(6.0).child(quiet("nav-anyway", crate::words::DOWNLOADING_ANYWAY)).child(row().w_full().px(20.0).child(chip("nav-download-stop", "Stop", false))));
    }
    match &dir.repair {
        // Not beside "Paused on a metered connection": nothing is downloading then.
        crate::mail::dir::RepairSay::Downloading if !dir.damaged && paused(mail).is_none() => lines.push(quiet("nav-store-repaired", crate::words::STORE_REDOWNLOADING)),
        crate::mail::dir::RepairSay::Lost(words) => {
            let ok = row()
                .key("nav-repair-ok")
                .role("button")
                .label("OK")
                .focusable(true)
                .focus_ring(2.0, 1.0, i.accent)
                .h(28.0)
                .px(12.0)
                .center()
                .radius(7.0)
                .craft_key(k.dark)
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                .cursor(rune::Cursor::Pointer)
                .child(text("OK").font(weight(ty::NAV, 520.0)).color(i.text).a11y_hidden())
                .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::DismissRepair, tx));
            let note = col()
                .key("nav-store-lost")
                .role("status")
                .w_full()
                .padding(12.0)
                .gap(10.0)
                .radius(10.0)
                .fill(i.raised)
                .border(1.0, i.edge)
                .child(text(words.clone()).font(ty::UI).color(i.text).wrap().w_full())
                .child(row().w_full().justify_end().child(k.interactive(ok)));
            lines.push(row().key("nav-store-lost-wrap").w_full().px(10.0).pt(8.0).child(note));
        }
        _ => {}
    }
    // A new version ready: Restart to update, its dot where the rows' glyphs stand, its words on
    // theirs.
    if update {
        let glyph = theme::frame::dot_x() - theme::frame::inset() - 9.0;
        let gap = (theme::frame::text_x() - theme::frame::dot_x() - 9.0).max(6.0);
        lines.push(row().key("nav-update-wrap").w_full().px(theme::frame::inset()).pt(8.0).child(crate::parts::bar::update_line::<S>(k, "nav-update", glyph + 6.0, gap + 6.0)));
    }
    if lines.is_empty() {
        return body;
    }
    col().key("nav-foot-disk").w_full().children(lines).child(body)
}

/// Why older mail waits (metered, Low Data Mode), when it waits for one of the person's accounts
/// whose sync is otherwise well.
fn paused(mail: &Mail) -> Option<&'static str> {
    mail.directory().accounts.iter().filter(|a| a.info.kind != "synthetic").find_map(|a| {
        (a.backfill != inbox_api::BackfillState::Complete && matches!(a.sync, inbox_api::SyncState::Idle | inbox_api::SyncState::Syncing { .. }) && a.trouble.is_none()).then_some(a.inventory.paused).flatten()
    })
}

/// Older mail still coming while Download anyway is on (the path the engine reports is then
/// the one it acts on, not the metered one, so it isn't asked).
fn downloading_on_metered(mail: &Mail) -> bool {
    mail.directory().accounts.iter().filter(|a| a.info.kind != "synthetic").any(|a| a.backfill != inbox_api::BackfillState::Complete)
}

/// Said in the sidebar's foot and Settings while the disk is full.
pub const DISK_FULL: &str = "The disk is full. Mail already here still reads; free some space to keep syncing.";

fn foot_body<S: Host>(k: &Kit, mail: &Mail, accounts: &crate::accounts::Accounts, width: f32) -> El {
    let i = theme::ink(k.dark);
    let dir = mail.directory();
    let settings_keys = crate::keybindings::hint("settings");
    let mut foot = row().key("nav-foot").w_full().px(theme::frame::inset()).pt(8.0).pb(12.0).gap(4.0).center_y();
    // While the mail is the demo's, what it is and adding one's own sit at the foot, in sight.
    let demo = (dir.ready && dir.demo()).then(|| {
        let add = row()
            .key("nav-add-account")
            .role("button")
            .label("Add account")
            .focusable(true)
            .focus_ring(2.0, 1.0, i.accent)
            .h(theme::frame::target())
            .px(12.0)
            .center_y()
            .radius(8.0)
            .craft_key(k.dark)
            .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
            .child(text("Add account").font(weight(ty::NAV, 520.0)).color(i.text).a11y_hidden())
            .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::AddAccount, tx));
        col()
            .key("nav-demo")
            .w_full()
            .px(20.0)
            .pt(10.0)
            .pb(4.0)
            .gap(10.0)
            // A fact, not instructions (appearance 60): the button says the rest.
            .child(text("Demo mail").font(ty::UI).color(i.muted).w_full())
            .child(row().child(k.interactive(add)))
    });
    // No account yet: the foot is Settings alone (the one action is in the pane).
    if dir.none() {
        let settings = nav_row(k, "nav-settings".into(), icon(&icons::SLIDERS, 16.0).color(i.muted), "Settings", false, crate::keybindings::primary("settings").map(|key| keycap::words_for(k, &key)))
            .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::OpenSettings, tx));
        return col().key("nav-foot-all").w_full().child(foot.child(settings));
    }
    match dir.accounts.as_slice() {
        [a] if !dir.demo() => {
            let read_only = Rights::of(a).read_only();
            // Where its mail stands, only when that's news. A failure that will retry by itself is a
            // quiet fact; only what needs the person (signing in again, a certificate) is
            // emphasised, with the action right there.
            let (state, _) = crate::parts::accounts::state_words(mail, a, accounts);
            let needs = matches!(a.sync, inbox_api::SyncState::SignInNeeded | inbox_api::SyncState::Retry { cause: inbox_api::Fault::AuthRequired | inbox_api::Fault::Credentials | inbox_api::Fault::Certificate, .. });
            // Paused for the network: the line over the foot says it whole.
            let quiet = !needs && (state == "Up to date" || state.starts_with("Up to date at") || state.starts_with("Last synced") || (a.inventory.paused.is_some() && state.starts_with("Paused")));
            // The header repair, only when it's long and at work now (never its count).
            let repairing = quiet && crate::mail::dir::repairing(a, &dir.progress(&a.info.id), crate::compose::now_ms());
            let quiet = quiet && !repairing;
            // Can't sync, by itself or when asked: the engine waits longer each time (minutes, not
            // "a moment"), so the line says what's true, since when, with Try again (2N3).
            let trying = accounts.busy.contains(&a.info.id);
            let stuck = !needs && !trying && (state.starts_with("Couldn't sync") || state.starts_with("Offline") || matches!(a.sync, inbox_api::SyncState::Retry { cause, .. } if !matches!(cause, inbox_api::Fault::RateLimited(_))));
            let since = a.last_synced_ms.or(dir.progress(&a.info.id).synced_ms).map(|ms| {
                let c = mail.clock();
                if c.start_of_day(ms) == c.start_of_day(crate::compose::now_ms()) { c.time(ms) } else { c.full_date(ms) }
            });
            // One line in the room the foot has (the account's glyphs beside it), the longest
            // words that fit; the whole state stays in the line's tooltip. A download's count
            // alone may take two lines.
            // Two glyphs beside it either way: Try again or Add account, and Settings.
            let room = width - 20.0 - 16.0 - 18.0 - 10.0 - 2.0 * SMALL + if stuck { 0.0 } else { 4.0 };
            let fit = |words: &[String]| -> String {
                words.iter().find(|w| rune::text::measure(w, &[], ty::META, None).0 <= room).or(words.last()).cloned().unwrap_or_default()
            };
            let short = if needs {
                fit(&[state.clone(), "Sign-in needed".to_owned()])
            } else if repairing {
                fit(&["Updating older mail".to_owned(), "Updating…".to_owned()])
            } else if trying && (state.starts_with("Couldn't sync") || state.starts_with("Offline") || matches!(a.sync, inbox_api::SyncState::Retry { .. })) {
                "Trying…".to_owned()
            } else if stuck {
                // Offline only when the Mac's network is gone; a server that refuses or doesn't
                // answer is "Can't reach Gmail" (the engine's serverUnreachable, round 6).
                let unreachable = a.trouble.is_some_and(|t| t.reason == Some("serverUnreachable"));
                let server = crate::words::server_of(a);
                let what = if unreachable {
                    crate::words::fill("Can't reach {server}", &[("server", server)])
                } else if state.starts_with("Offline") || a.trouble.is_some_and(|t| t.kind == inbox_api::TroubleKind::Offline) {
                    "Offline".to_owned()
                } else {
                    "Not syncing".to_owned()
                };
                // The engine's trouble in the one set of words (words::trouble), the longest
                // that fits, then shorter.
                let mut words: Vec<String> = a.trouble.iter().map(|t| crate::words::trouble(t, mail.clock(), server)).collect();
                words.extend(since.iter().map(|when| crate::words::fill("{what} since {when}", &[("what", &what), ("when", when)])));
                words.push(what.clone());
                // Two lines where it needs them (as a download's count has).
                let two = |w: &String| rune::text::measure(w, &[], ty::META, None).0 <= room * 1.8;
                words.iter().find(|w| two(w)).cloned().unwrap_or_else(|| what.clone())
            } else if state.starts_with("Syncing") {
                "Syncing…".to_owned()
            } else if state.contains("downloading older mail") {
                fit(&["Downloading older mail".to_owned(), "Downloading…".to_owned()])
            } else if let Some(eta) = crate::mail::dir::eta_secs(a, &dir.progress(&a.info.id), crate::compose::now_ms()) {
                // Older mail on its way, by time left rather than counts (Settings has those).
                // Two lines at most where it needs them, as the counts had.
                let whole = crate::words::older_mail(a, Some(eta), None);
                let bare = whole.trim_start_matches("Older mail · ").to_owned();
                fit(&[whole, bare])
            } else if state.contains(" downloaded") {
                // How much is here, while it's on its way: the longest form that fits on its line
                // ("Older mail · 43 of about 48 downloaded", then "… · 43 of about 48", then
                // "43 of about 48"), never cut mid-word.
                let whole = state.trim_start_matches("Up to date · ").trim_start_matches("Syncing · ").to_owned();
                let counts = whole.replace(" downloaded so far", " so far").replace(" downloaded", "");
                let bare = counts.trim_start_matches("Older mail · ").to_owned();
                fit(&[whole, counts, bare])
            } else if state.starts_with("Paused") {
                fit(&[state.clone(), "Paused by the server".to_owned(), "Paused".to_owned()])
            } else {
                state.clone()
            };
            let problem = needs;
            let who = row()
                .key("nav-account")
                // The line's end gives up the room Add account and Settings take to stand apart.
                .pr(4.0)
                .role("button")
                .label(format!("{}{}, settings", a.info.name, if read_only { ", read-only" } else { "" }))
                .help("Accounts and settings")
                .focusable(true)
                .focus_ring(2.0, 0.0, i.accent)
                .min_h(ROW)
                .py(5.0)
                .pl(10.0)
                .gap(10.0)
                .grow(1.0)
                .min_w(0.0)
                .center_y()
                .radius(8.0)
                .hover(i.hover)
                .press(i.pressed)
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(a.info.name.clone()).font(ty::NAV).color(i.text).truncate().a11y_hidden())
                        .children((!quiet).then(|| {
                            let line = text(short.clone()).font(ty::META).color(if problem { k.c.danger.fg } else { i.muted }).help(state.clone()).a11y_hidden();
                            // Two lines when even the shortest form doesn't fit one (a narrow
                            // sidebar, big counts): never cut mid-number.
                            if stuck || accounts.through.contains_key(&a.info.id) || rune::text::measure(&short, &[], ty::META, None).0 > room { line.wrap().max_lines(2) } else { line.truncate() }
                        })),
                );
            let _ = read_only;
            let gear = row()
                .key("nav-settings")
                .role("button")
                .label("Settings")
                .help("Settings")
                .shortcut_hint(settings_keys)
                .focusable(true)
                .focus_ring(2.0, 0.0, i.accent)
                .size(theme::frame::target(), theme::frame::target())
                .center()
                .radius(8.0)
                .hover(i.hover)
                .press(i.pressed)
                .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT).cursor(rune::Cursor::Pointer)
                .child(icon(&icons::SLIDERS, 16.0).color(i.muted).a11y_hidden())
                .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::OpenSettings, tx));
            foot = foot.child(who.on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::OpenSettings, tx)));
            // Can't sync: Try again, quietly, beside Settings (one line, not a row of its own).
            if stuck {
                let id = a.info.id.clone();
                let retry = row()
                    .key("nav-try-again")
                    .role("button")
                    .label("Try again")
                    .help("Try again")
                    .focusable(true)
                    .focus_ring(2.0, 0.0, i.accent)
                    .size(SMALL, ROW)
                    .center()
                    .radius(8.0)
                    .hover(i.hover)
                    .press(i.pressed)
                    .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                    .cursor(rune::Cursor::Pointer)
                    .child(icon(&icons::RETRY, 16.0).color(i.muted).a11y_hidden())
                    .on_press_tx(move |s: &mut S, tx: &mut Tx| s.account(crate::accounts::Action::Sync(id.clone()), tx));
                foot = foot.child(retry);
            }
            // Beside Try again the two glyphs sit closer, so the line keeps its words at the
            // narrowest sidebar.
            // Another account, from here as from Settings: a quiet + where there's room.
            if !stuck {
                let add = row()
                    .key("nav-add-account")
                    .role("button")
                    .label("Add account")
                    .help("Add account")
                    .focusable(true)
                    .focus_ring(2.0, 0.0, i.accent)
                    .size(SMALL, ROW)
                    .center()
                    .radius(8.0)
                    .hover(i.hover)
                    .press(i.pressed)
                    .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                    .cursor(rune::Cursor::Pointer)
                    .child(icon(&icons::PLUS, 16.0).color(i.muted).a11y_hidden())
                    .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::AddAccount, tx));
                // 2 pt from Settings, so the two targets don't touch.
                foot = foot.child(add.mr(2.0)).gap(0.0);
            }
            foot = foot.child(if theme::frame::phone() { gear } else { gear.w(SMALL) });
            if stuck {
                foot = foot.gap(0.0);
            }
            // What needs the person, with its action right there.
            if needs && a.info.kind == "google" {
                let name = a.info.name.clone();
                let act = row()
                    .key("nav-sign-in")
                    .role("button")
                    .label("Sign in again")
                    .focusable(true)
                    .focus_ring(2.0, 1.0, i.accent)
                    .h(30.0)
                    .px(12.0)
                    .center_y()
                    .radius(8.0)
                    .craft_key(k.dark)
                    .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                    .cursor(rune::Cursor::Pointer)
                    .child(text("Sign in again").font(weight(ty::UI, 560.0)).color(i.text).a11y_hidden())
                    .on_press_tx(move |s: &mut S, tx: &mut Tx| s.account(crate::accounts::Action::SignInAgain(name.clone()), tx));
                return col().key("nav-foot-all").w_full().child(foot).child(row().w_full().px(20.0).pb(12.0).child(k.interactive(act)));
            }
        }
        _ => {
            let settings = nav_row(k, "nav-settings".into(), icon(&icons::SLIDERS, 16.0).color(i.muted), "Settings", false, crate::keybindings::primary("settings").map(|key| keycap::words_for(k, &key)))
                .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::OpenSettings, tx));
            // Another account, from the sidebar as from Settings (not for the demo, which has
            // its own Add account above).
            // Nor while the store can't be read: the accounts are there, only unread (6B1).
            let foot_col = if dir.demo() || dir.unreadable {
                col()
            } else {
                col().w_full().child(
                    nav_row(k, "nav-add-account".into(), icon(&icons::PLUS, 16.0).color(i.muted), "Add account", false, None).on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::AddAccount, tx)),
                )
            };
            foot = foot.child(foot_col.w_full().child(settings));
            // With several accounts, each that needs something says so on a line of its own,
            // with its action: Sign in again, or Try again (3W4).
            let mut lines = col().key("nav-foot-accounts").w_full().px(10.0).gap(2.0);
            let mut any = false;
            for a in dir.accounts.iter().filter(|_| !dir.demo()) {
                use crate::mail::dir::Reach;
                let reach = dir.reach(&a.info.id);
                let (short, problem) = match reach {
                    Reach::Ok => continue,
                    Reach::SignIn => ("Needs to be signed in again", true),
                    Reach::Offline => ("Offline", false),
                    Reach::Paused => ("Paused", false),
                    Reach::CantSync => ("Not syncing", false),
                };
                // The engine's trouble in its one wording, with its time (111), else the short word.
                let words_owned = a.trouble.as_ref().map(|t| crate::words::trouble(t, mail.clock(), crate::words::server_of(a))).unwrap_or_else(|| short.to_owned());
                let words = words_owned.as_str();
                any = true;
                let id = a.info.id.clone();
                let name = a.info.name.clone();
                let action: El = match reach {
                    Reach::SignIn if a.info.kind == "google" => row()
                        .key(format!("nav-sign-in-{id}"))
                        .role("button")
                        .label(format!("Sign in to {name} again"))
                        .focusable(true)
                        .focus_ring(2.0, 1.0, i.accent)
                        .h(26.0)
                        .px(10.0)
                        .center_y()
                        .radius(7.0)
                        .craft_key(k.dark)
                        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                        .cursor(rune::Cursor::Pointer)
                        .child(text("Sign in again").font(weight(ty::META, 560.0)).color(i.text).a11y_hidden())
                        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.account(crate::accounts::Action::SignInAgain(id.clone()), tx)),
                    Reach::SignIn => row()
                        .key(format!("nav-sign-in-{id}"))
                        .role("button")
                        .label(format!("{name} needs its password again, in Settings"))
                        .focusable(true)
                        .focus_ring(2.0, 1.0, i.accent)
                        .h(26.0)
                        .px(10.0)
                        .center_y()
                        .radius(7.0)
                        .craft_key(k.dark)
                        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                        .cursor(rune::Cursor::Pointer)
                        .child(text("Settings").font(weight(ty::META, 560.0)).color(i.text).a11y_hidden())
                        .on_press_tx(|s: &mut S, tx: &mut Tx| s.send(Event::OpenSettings, tx)),
                    _ => row()
                        .key(format!("nav-retry-{id}"))
                        .role("button")
                        .label(format!("Try {name} again"))
                        .help("Try again")
                        .focusable(true)
                        .focus_ring(2.0, 0.0, i.accent)
                        .size(SMALL, 26.0)
                        .center()
                        .radius(7.0)
                        .hover(i.hover)
                        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
                        .cursor(rune::Cursor::Pointer)
                        .child(icon(&icons::RETRY, 14.0).color(i.muted).a11y_hidden())
                        .on_press_tx(move |s: &mut S, tx: &mut Tx| s.account(crate::accounts::Action::Sync(id.clone()), tx)),
                };
                lines = lines.child(
                    row()
                        .key(format!("nav-state-{}", a.info.id))
                        .w_full()
                        .min_h(30.0)
                        .px(10.0)
                        .gap(8.0)
                        .center_y()
                        // The button says what to do; the line names whose it is (and how it
                        // stands, where the action is a glyph).
                        .child(text(if problem { a.info.name.clone() } else { format!("{} · {words}", a.info.name) }).font(ty::META).color(if problem { k.c.danger.fg } else { i.muted }).help(format!("{} · {words}", a.info.name)).truncate().grow(1.0).shrink().min_w(0.0))
                        .child(k.interactive(action)),
                );
            }
            if any {
                return col().key("nav-foot-all").w_full().child(lines).child(foot);
            }
        }
    }
    match demo {
        Some(d) => col().key("nav-foot-all").w_full().child(d).child(foot),
        None => col().key("nav-foot-all").w_full().child(foot),
    }
}

/// The dock occupies its own strip of canvas, one gutter from the tray.
pub const DOCKED_WIDTH: f32 = 236.0;
const DOCKED_FROM: f32 = 880.0;
const DOCKED_ROW: f32 = 28.0;
const DOCKED_NEST: f32 = 14.0;

/// Whether the window is wide enough to dock the left sidebar without squeezing the mail tray.
pub fn fits(width: f32) -> bool {
    width >= DOCKED_FROM
}

/// The key stays in place when it moves between the band and the sidebar.
pub fn show_button(s: &App, k: &Kit) -> Option<El> {
    (!s.mail.left_sidebar_on() && fits(s.window_width.get()) && !theme::frame::touch() && !s.mail.directory().none()).then(|| toggle_button(k, false))
}

fn toggle_button(k: &Kit, open: bool) -> El {
    let words = if open { crate::words::HIDE_SIDEBAR } else { crate::words::SHOW_SIDEBAR };
    let sc = crate::keybindings::primary("sidebar").as_ref().map(keys::label);
    crate::shell::places::glyph_button(k, "sidebar-toggle", &icons::SIDEBAR_LEFT, words, sc, open, Event::ToggleLeftSidebar).focus_selected(open)
}

/// A destination leaves the reader and search. Filters instead combine in the current
/// search, or start a fresh search in the underlying mailbox from a saved split.
fn navigate<S: Host>(s: &mut S, event: Event, tx: &mut Tx) {
    if *s.mail().reply() != crate::mail::Reply::Closed {
        s.send(Event::Back, tx);
    }
    if crate::shell::zen::reading(s.mail()) || s.mail().sender_overlay() {
        s.send(Event::Back, tx);
    }
    if s.mail().finder().is_some() && (!matches!(event, Event::Filter(_)) || s.mail().split_shown().is_some()) {
        s.send(Event::FindClose, tx);
    }
    if let Event::SetScope(scope) = &event
        && *scope == s.mail().route().scope && s.mail().browse_place().is_none() && s.mail().route().stack.is_none()
    {
        tx.scroll_to_instant(crate::parts::list::KEY, 0.0, 0.0);
    } else {
        s.send(event, tx);
    }
}

/// Section heading inside the docked left sidebar: quiet sentence-case label.
fn docked_heading(k: &Kit, key: &str, title: &str) -> El {
    let i = theme::ink(k.dark);
    row()
        .key(key.to_owned())
        .role("heading")
        .label(title.to_owned())
        .w_full()
        .h(24.0)
        .pl(10.0)
        .pr(8.0)
        .items_end()
        .pb(4.0)
        .child(text(title.to_owned()).font(weight(ty::META, 520.0)).color(i.faint).truncate())
}

/// One clickable destination row inside the docked left sidebar (Tier 0 canvas).
fn docked_row(k: &Kit, key: String, lead: El, label: &str, active: bool, trailing: Option<El>) -> El {
    let i = theme::ink(k.dark);
    let mut r = row()
        .key(key)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, i.accent)
        .w_full()
        .h(DOCKED_ROW)
        .pl(10.0)
        .pr(8.0)
        .gap(9.0)
        .center_y()
        .radius(theme::craft::KEY)
        .hover_group()
        .hover(i.hover)
        .press(i.pressed)
        .hover_motion(theme::motion::HOVER_IN, theme::motion::HOVER_OUT)
        .cursor(rune::Cursor::Pointer)
        .child(row().key("lead").size(16.0, 16.0).center().child(lead).a11y_hidden())
        .child(
            text(label.to_owned())
                .key("label")
                .font(if active { weight(ty::UI, 600.0) } else { ty::UI })
                .color(if active { i.text } else { i.muted })
                .group_color(i.text)
                .truncate()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .a11y_hidden(),
        )
        .children(trailing);
    if active {
        r = theme::craft::lift(r, k.dark, i.selected).checked(true);
    }
    r
}

fn docked_count(k: &Kit, n: usize, strong: bool, active: bool) -> El {
    let i = theme::ink(k.dark);
    let color = if active || strong { i.muted } else { i.faint };
    let font = if strong { weight(ty::META, 560.0) } else { ty::META };
    text(crate::mail::dir::grouped(n)).key("count").font(font).color(color).a11y_hidden()
}

/// Compact docked footer: surfaces lasting status (disk full, sync trouble, update ready) plus
/// Settings and Add account (for demo/multi-account).
fn docked_foot(k: &Kit, mail: &Mail, accounts: &crate::accounts::Accounts, update: bool) -> El {
    let i = theme::ink(k.dark);
    let dir = mail.directory();
    let mut c = col().key("left-foot").w_full().px(6.0).pt(6.0).pb(2.0).gap(2.0);

    if dir.disk_full {
        c = c.child(
            row()
                .key("left-disk-full")
                .role("status")
                .w_full()
                .px(10.0)
                .py(4.0)
                .child(text(DISK_FULL).font(ty::META).color(i.muted).wrap().w_full()),
        );
    }
    if update {
        c = c.child(crate::parts::bar::update_line::<App>(k, "left-update", 10.0, 9.0));
    }

    // Account problems also have their actions in the folders drawer.
    if !dir.demo() {
        for a in &dir.accounts {
            let reach = dir.reach(&a.info.id);
            if reach == crate::mail::dir::Reach::Ok {
                continue;
            }
            let problem = reach == crate::mail::dir::Reach::SignIn;
            let words = a
                .trouble
                .as_ref()
                .map(|t| crate::words::trouble(t, mail.clock(), crate::words::server_of(a)))
                .unwrap_or_else(|| crate::parts::accounts::state_words(mail, a, accounts).0);
            c = c.child(
                row()
                    .key(format!("left-trouble-{}", a.info.id))
                    .role("button")
                    .label(format!("{} · {words}", a.info.name))
                    .focusable(true)
                    .focus_ring(2.0, 0.0, i.accent)
                    .w_full()
                    .px(10.0)
                    .py(4.0)
                    .radius(theme::craft::KEY)
                    .hover(i.hover)
                    .cursor(rune::Cursor::Pointer)
                    .child(
                        text(format!("{} · {words}", a.info.name))
                            .font(ty::META)
                            .color(if problem { k.c.danger.fg } else { i.muted })
                            .truncate()
                            .w_full(),
                    )
                    .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::OpenSettings, tx)),
            );
        }
    }

    if dir.ready && dir.demo() {
        c = c.child(
            docked_row(k, "left-add-account".into(), icon(&icons::PLUS, 14.0).color(i.muted), "Add account", false, None)
                .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::AddAccount, tx)),
        );
    }
    let settings_open = *mail.overlay() == crate::mail::Overlay::Settings;
    let sc = crate::keybindings::primary("settings").filter(|_| !theme::frame::touch()).map(|key| keycap::words_for(k, &key));
    c = c.child(
        docked_row(k, "left-settings".into(), icon(&icons::SLIDERS, 14.0).color(if settings_open { i.text } else { i.muted }), "Settings", settings_open, sc)
            .on_press_tx(|s: &mut App, tx: &mut Tx| s.send(Event::OpenSettings, tx)),
    );
    c
}

/// The optional collapsible left sidebar (Tier 0 canvas, beside the Tier 1 mail tray):
/// mailboxes, splits, filters, accounts (when multiple), labels/folders, and quiet footer.
pub fn docked(s: &App, k: &Kit, chrome: crate::shell::Chrome, update: bool) -> El {
    let mail = &s.mail;
    let i = theme::ink(k.dark);
    shown_this_frame();

    // Header: same height and horizontal origin as the band so `sidebar-toggle` stays put.
    let (h, top) = crate::shell::zen::head(chrome.height);
    let lead = if top < 20.0 { crate::shell::zen::lights_lead(chrome) } else { 0.0 };
    let x = 14.0_f32.max(lead);
    let compose = can_compose(mail).then(|| {
        crate::shell::places::glyph_button(
            k,
            "sidebar-compose",
            &icons::COMPOSE,
            "New message",
            Some("C".into()),
            mail.composing_new(),
            Event::Compose(crate::compose::Mode::New),
        )
    });
    let header = row()
        .key("left-sidebar-head")
        .w_full()
        .h(h)
        .pt(top)
        .pl(x)
        .pr(6.0)
        .center_y()
        .window_drag()
        .child(toggle_button(k, true))
        .child(el().grow(1.0).min_w(0.0).a11y_hidden())
        .children(compose);

    let entries = mail.docked_entries();
    let dir = mail.directory();
    let many = dir.accounts.len() > 1;
    let mut seen = std::collections::HashSet::new();
    let section = |key: &str| col().key(key.to_owned()).w_full().gap(1.0);
    let mut mailboxes = section("left-mailboxes");
    let mut accounts = section("left-accounts");
    let mut labels = section("left-labels");
    let mut has_labels = false;
    let mut folders = true;
    for item in shown(mail, &entries, true) {
        match item {
            Shown::Entry(n, open) => {
                let e = &entries[n];
                seen.insert(n);
                let r = entry_row::<App>(k, mail, n, e, open, None, true);
                if e.role == Some(crate::mail::dir::Role::Other) {
                    has_labels = true;
                    folders &= e.glyph == Glyph::Folder;
                    labels = labels.child(r);
                } else if e.glyph == Glyph::Account || e.depth > 0 {
                    accounts = accounts.child(r);
                } else {
                    mailboxes = mailboxes.child(r);
                }
            }
            Shown::More { hidden, all, folders } => {
                let words = crate::words::more_mailboxes(folders, hidden, all);
                labels = labels.child(docked_row(k, "left-labels-more".into(), el(), &words, false, None)
                    .expanded(all)
                    .on_press_tx(|s: &mut App, tx| s.send(Event::ToggleAllLabels, tx)));
            }
        }
    }
    NAV_RECTS.with_borrow_mut(|m| m.retain(|n, _| seen.contains(n)));

    if dir.ready {
        let agenda = mail.in_agenda();
        let lead = icon(&icons::CALENDAR, 14.0).color(if agenda { i.text } else { i.muted });
        mailboxes = mailboxes.child(docked_row(k, "left-agenda".into(), lead, "Agenda", agenda, None)
            .on_press_tx(|s: &mut App, tx| navigate(s, Event::Files(crate::mail::browse::Act::Agenda), tx)));
        let active = mail.browse_place().is_some() && !agenda;
        let lead = icon(&glyphs::FILE, 14.0).color(if active { i.text } else { i.muted });
        mailboxes = mailboxes.child(docked_row(k, "left-files".into(), lead, "Files", active, None)
            .on_press_tx(|s: &mut App, tx| navigate(s, Event::Files(crate::mail::browse::Act::All), tx)));
    }
    let mut body = col().key("left-sidebar-body").w_full().px(6.0).pt(2.0).pb(12.0).gap(1.0).child(mailboxes);
    // Outside the inbox, the same rows take the person back to their splits. Pinned
    // labels already have their own rows below. Bundles replace the inbox's splits.
    if dir.ready && !mail.bundles() {
        use crate::mail::strip::Tabbed;
        let tabs = if mail.splits_here() {
            mail.live_tabs()
        } else {
            let mut tabs: Vec<_> = inbox_core::PresetId::Splits.spec().sections.iter().map(|sec| Tabbed {
                key: format!("split-{}", sec.id), name: sec.name.to_owned(), event: Event::SetTab(sec.id), active: false, unread: 0,
            }).collect();
            tabs.extend(mail.own_splits().iter().map(|saved| Tabbed {
                key: format!("own-{}", saved.id), name: saved.name.clone(), event: Event::Split(crate::mail::splits::Act::Open(saved.id.clone())), active: false, unread: 0,
            }));
            tabs
        };
        let mut splits = section("left-splits");
        let mut any = false;
        for t in tabs.into_iter().filter(|t| !t.key.starts_with("pin-")) {
            any = true;
            let active = t.active && (mail.finder().is_none() || mail.split_shown().is_some()) && !mail.browsing();
            let symbol = match t.key.as_str() {
                "split-important" => &icons::TRAY,
                "split-feed" => &icons::DRAFT,
                "split-other" => &icons::ARCHIVE,
                _ => &icons::TAG,
            };
            let lead = icon(symbol, 14.0).color(if active { i.text } else { i.faint });
            let count = (t.unread > 0).then(|| docked_count(k, t.unread, true, active));
            let r = docked_row(k, format!("left-{}", t.key), lead, &t.name, active, count)
                .on_press_tx(move |s: &mut App, tx| navigate(s, t.event.clone(), tx));
            splits = splits.child(r);
        }
        if any {
            body = body.child(el().h(6.0)).child(docked_heading(k, "left-splits-head", "Splits")).child(splits);
        }
    }
    if dir.ready {
        let query = mail.finder().filter(|f| f.split.is_none()).map_or("", |f| f.query.as_str());
        let mut filters = section("left-filters");
        for (key, name, symbol, term) in [
            ("left-filter-unread", "Unread", &icons::ENVELOPE, crate::mail::find::UNREAD),
            ("left-filter-direct", "Just me", &icons::PERSON, crate::mail::find::DIRECT),
            ("left-filter-attachment", "Has attachment", &icons::PAPERCLIP, "has:attachment"),
        ] {
            let active = crate::mail::find::has(query, term);
            let lead = icon(symbol, 14.0).color(if active { i.text } else { i.muted });
            filters = filters.child(docked_row(k, key.into(), lead, name, active, None)
                .on_press_tx(move |s: &mut App, tx| navigate(s, Event::Filter(term), tx)));
        }
        body = body.child(el().h(6.0)).child(docked_heading(k, "left-filters-head", "Filters")).child(filters);
    }
    if many {
        accounts = accounts.child(docked_row(k, "left-new-space".into(), icon(&icons::PLUS, 14.0).color(i.muted), "New space…", false, None)
            .on_press_tx(|s: &mut App, tx| s.send(Event::Space(crate::mail::spaces::Act::New), tx)));
        body = body.child(el().h(6.0)).child(docked_heading(k, "left-accounts-head", "Accounts")).child(accounts);
    }
    if has_labels {
        let account = mail.docked_account().filter(|_| many).and_then(|id| dir.account(id)).map(|a| a.info.name.as_str());
        let title = crate::words::mailboxes_group(folders, account);
        body = body.child(el().h(6.0)).child(docked_heading(k, "left-labels-head", &title)).child(labels);
    }

    let scroll = col()
        .key("left-sidebar-scroll")
        .role("navigation")
        .label("Mailboxes and filters")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .scroll_edge_fade(12.0)
        .scroll_margin(16.0)
        .on_layout_tx(|_: &mut App, rect, tx| {
            DOCK_CLIP.set(Some(rect));
            tx.live_only();
        })
        .child(body);

    col()
        .key("left-sidebar")
        .w(DOCKED_WIDTH)
        .h_full()
        .min_h(0.0)
        .transition(rune::Transition::none())
        .instant_changes()
        .child(header)
        .child(k.scroll_bar(scroll))
        .child(docked_foot(k, mail, &s.accounts, update))
}
