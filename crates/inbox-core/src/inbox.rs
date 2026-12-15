//! The inbox's one source of state, and the transition that changes it.
//!
//! Every change goes through [`Inbox::step`], which returns what the caller should do (save the
//! settings, wake at a time, move focus, scroll a row into view) instead of doing it. The modes
//! are explicit machines: [`Selection`] (the cursor, an open conversation and where keys go),
//! [`Overlay`] (the command menu and settings), [`Notice`] (the undo notice and its timer) and
//! [`Reply`] (the inline reply box). Views read the state and the [`Revisions`] counters, which
//! tell them what changed.

use std::collections::HashMap;

use crate::commands::{self, Command};
use crate::list::{self, BuiltList, Item, ListItem, Route};
use crate::mailbox::{Directory, MailScope};
use crate::model::{AccountId, MailData, MailboxId, MailboxRole, MessageId, Thread, ThreadId};
use crate::settings::{Accent, Appearance, Settings, TextSize, ThemeId};
use crate::time::LocalClock;
use crate::views::{Density, Presentation, PresetId, ReaderPosition, SectionKind, View};

/// Seconds the undo notice stays.
pub const NOTICE_SECS: f64 = 5.0;

/// Where keyboard commands go while a conversation is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Focus {
    List,
    Reader,
}

/// The list's cursor and the open conversation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Selection {
    Empty,
    /// The cursor rests on a row; nothing is open.
    Cursor(Item),
    /// A conversation is open in the reader, and the cursor is on its row.
    Reading { thread: ThreadId, focus: Focus },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overlay {
    None,
    Commands { query: String, active: usize },
    Settings,
    /// The mailbox switcher, its highlighted row an index of [`Inbox::switcher_entries`].
    Switcher { active: usize },
}

/// A row of the mailbox switcher: every inbox and starred, each account's inbox, then the
/// other mailboxes of the account in view.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchEntry {
    pub scope: MailScope,
    pub label: String,
    /// The account the row belongs to; None for every inbox and starred.
    pub account: Option<AccountId>,
    /// The mailbox's role; None for every inbox and starred.
    pub role: Option<MailboxRole>,
    /// Unread conversations, where the row counts them (inboxes and custom folders).
    pub unread: usize,
    /// The first row of a new group.
    pub group_start: bool,
}

/// What an undo puts back: the conversations as they were and where the cursor was.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    pub threads: Vec<Thread>,
    pub selection: Selection,
}

/// What the notice reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeKind {
    Archived,
    Deleted,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    None,
    Shown { id: u64, kind: NoticeKind, text: String, undo: Option<Undo>, due: f64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Reply {
    Closed,
    Open { thread: ThreadId },
}

/// Bumped when the part of the state they name changes, for views to version what they build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Revisions {
    pub threads: u64,
    pub list: u64,
    pub selection: u64,
    pub settings: u64,
    pub overlay: u64,
    pub notice: u64,
    pub reply: u64,
    pub reader: u64,
}

/// Where keyboard focus should go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusTarget {
    List,
    Reader,
    Reply,
    Commands,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Persist [`Inbox::settings`].
    Save,
    /// Step [`Event::Tick`] at this time (the caller's clock, in seconds).
    WakeAt(f64),
    /// Scroll the list row with this key into view.
    Reveal(String),
    Focus(FocusTarget),
    /// Empty the reply box's text.
    ClearReply,
    /// Empty the command menu's search text.
    ClearQuery,
}

pub type Effects = Vec<Effect>;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The cursor moves this many rows (J and K).
    Move(i32),
    /// A row was pressed: a stack opens in place of the list, a conversation in the reader.
    Activate(Item),
    /// Return on the cursor's row.
    OpenCursor,
    /// Back one level: the reply box, the reader, a stack or the All view.
    Back,
    Archive,
    /// Archives a row the pointer is on, leaving the cursor where it is.
    ArchiveItem(Item),
    Delete,
    ToggleStar,
    ToggleRead,
    Undo,
    DismissNotice,
    /// The clock reached a time [`Effect::WakeAt`] asked for.
    Tick,
    SetPreset(PresetId),
    SetDensity(Density),
    SetReader(ReaderPosition),
    SetNavigator(bool),
    SetAppearance(Appearance),
    /// A theme, and the accent it comes with.
    SetTheme(ThemeId, Accent),
    SetAccent(Accent),
    SetTextSize(TextSize),
    /// Mode, theme, accent, text size and the layout's density back to how they come.
    ResetAppearance,
    ResetPreset,
    SetTab(&'static str),
    StepTab(i32),
    SetAll(bool),
    SetScope(MailScope),
    ToggleCommands,
    OpenSettings,
    CloseOverlay,
    CommandQuery(String),
    CommandMove(i32),
    /// Runs the command menu's highlighted command.
    CommandRun,
    /// Runs the command menu's command at this index of [`Inbox::filtered_commands`].
    CommandPick(usize),
    OpenReply,
    CloseReply,
    ToggleMessage(MessageId),
    ToggleQuoted(MessageId),
    FocusReader,
    FocusList,
    /// The cursor moves to this row without opening it (a row's own action button). With a
    /// reader beside the list the reader follows, as it does for J and K.
    Point(Item),
    /// Opens the mailbox switcher on the current scope's row, or closes it.
    ToggleSwitcher,
    SwitcherMove(i32),
    /// Goes to the switcher's highlighted row.
    SwitcherRun,
    /// Goes to the switcher's row at this index of [`Inbox::switcher_entries`].
    SwitcherPick(usize),
    /// Opens or closes a bundle in place (Shelf).
    ToggleStack(&'static str),
    /// A row's own star and read buttons: they act on that row, wherever the cursor is.
    ToggleStarOf(ThreadId),
    ToggleReadOf(ThreadId),
}

pub struct Inbox {
    clock: LocalClock,
    dir: Directory,
    threads: Vec<Thread>,
    by_id: HashMap<ThreadId, usize>,
    settings: Settings,
    view: View,
    route: Route,
    list: BuiltList,
    selection: Selection,
    overlay: Overlay,
    notice: Notice,
    reply: Reply,
    expanded: Vec<MessageId>,
    quoted: Vec<MessageId>,
    seq: u64,
    revs: Revisions,
    /// Which conversations were unread when the list was last refreshed (by index), so a
    /// conversation read in place stays where it was until the person changes view.
    fresh: Vec<bool>,
}

impl Inbox {
    pub fn new(data: MailData, settings: Settings, clock: LocalClock) -> Self {
        let dir = Directory::new(&data);
        let by_id = data.threads.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let view = settings.view();
        let mut inbox = Inbox {
            clock,
            dir,
            threads: data.threads,
            by_id,
            settings,
            view,
            route: Route::default(),
            list: BuiltList::default(),
            selection: Selection::Empty,
            overlay: Overlay::None,
            notice: Notice::None,
            reply: Reply::Closed,
            expanded: Vec::new(),
            quoted: Vec::new(),
            seq: 0,
            revs: Revisions::default(),
            fresh: Vec::new(),
        };
        inbox.refresh();
        inbox.rebuild();
        inbox
    }

    // Reading the state.

    pub fn clock(&self) -> &LocalClock {
        &self.clock
    }
    pub fn directory(&self) -> &Directory {
        &self.dir
    }
    pub fn threads(&self) -> &[Thread] {
        &self.threads
    }
    pub fn thread(&self, id: &ThreadId) -> Option<&Thread> {
        self.by_id.get(id).map(|&i| &self.threads[i])
    }
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn view(&self) -> &View {
        &self.view
    }
    pub fn route(&self) -> &Route {
        &self.route
    }
    pub fn list(&self) -> &BuiltList {
        &self.list
    }
    pub fn selection(&self) -> &Selection {
        &self.selection
    }
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }
    pub fn notice(&self) -> &Notice {
        &self.notice
    }
    pub fn reply(&self) -> &Reply {
        &self.reply
    }
    pub fn revisions(&self) -> Revisions {
        self.revs
    }

    /// The conversation open in the reader.
    pub fn open_thread(&self) -> Option<&Thread> {
        match &self.selection {
            Selection::Reading { thread, .. } => self.thread(thread),
            _ => None,
        }
    }

    /// The item under the cursor.
    pub fn cursor(&self) -> Option<Item> {
        match &self.selection {
            Selection::Empty => None,
            Selection::Cursor(item) => Some(item.clone()),
            Selection::Reading { thread, .. } => Some(Item::Thread(thread.clone())),
        }
    }

    /// The list is on screen: not replaced by the reader.
    pub fn list_shown(&self) -> bool {
        self.view.reader.beside() || !matches!(self.selection, Selection::Reading { .. })
    }

    /// Keys act on the list's cursor (its row shows the keyboard focus).
    pub fn list_focused(&self) -> bool {
        match &self.selection {
            Selection::Reading { focus, .. } => *focus == Focus::List && self.view.reader.beside(),
            _ => true,
        }
    }

    /// An earlier message the person opened, or whose quoted text they unfolded.
    pub fn is_expanded(&self, id: &MessageId) -> bool {
        self.expanded.contains(id)
    }
    pub fn is_quoted_open(&self, id: &MessageId) -> bool {
        self.quoted.contains(id)
    }

    /// The command menu's commands for the current state, in menu order.
    pub fn commands(&self) -> Vec<Command> {
        commands::build(self)
    }

    /// The commands matching the command menu's search.
    pub fn filtered_commands(&self) -> Vec<Command> {
        let query = self.command_query();
        let mut out = commands::filter(self.commands(), query);
        out.extend(commands::mail_matches(self, query));
        out
    }

    /// What the command menu's search holds, or nothing while it's closed.
    pub fn command_query(&self) -> &str {
        match &self.overlay {
            Overlay::Commands { query, .. } => query.as_str(),
            _ => "",
        }
    }

    /// Can step back a level (the reader in place of the list, a stack, the All view).
    pub fn can_go_back(&self) -> bool {
        matches!(self.selection, Selection::Reading { focus: Focus::Reader, .. })
            || (matches!(self.selection, Selection::Reading { .. }) && !self.view.reader.beside())
            || self.route.stack.is_some()
            || self.route.all
            || (self.shelved()
                && match self.cursor() {
                    Some(Item::Thread(t)) => self.bundle_of(&t).is_some(),
                    Some(Item::Stack(s)) => self.route.open.contains(&s),
                    _ => false,
                })
    }

    /// The mailbox switcher's rows, in order.
    pub fn switcher_entries(&self) -> Vec<SwitchEntry> {
        let dir = &self.dir;
        let unread_in = |scope: &MailScope| self.threads.iter().filter(|t| t.unread && dir.in_scope(t, scope)).count();
        let mut out = vec![
            SwitchEntry {
                scope: MailScope::Inboxes,
                label: "All inboxes".into(),
                account: None,
                role: None,
                unread: unread_in(&MailScope::Inboxes),
                group_start: false,
            },
            SwitchEntry { scope: MailScope::Starred, label: "Starred".into(), account: None, role: None, unread: 0, group_start: false },
        ];
        for (i, a) in dir.accounts().iter().enumerate() {
            let Some(inbox) = dir.mailboxes_of(&a.id).find(|m| m.role == MailboxRole::Inbox) else { continue };
            let scope = MailScope::Mailbox(inbox.id.clone());
            let unread = unread_in(&scope);
            out.push(SwitchEntry { scope, label: a.name.clone(), account: Some(a.id.clone()), role: Some(MailboxRole::Inbox), unread, group_start: i == 0 });
        }
        let current = match &self.route.scope {
            MailScope::Mailbox(id) => dir.mailbox(id).map(|m| m.account.clone()),
            _ => None,
        };
        if let Some(account) = current {
            let mut first = true;
            for m in dir.mailboxes_of(&account).filter(|m| m.role != MailboxRole::Inbox) {
                let scope = MailScope::Mailbox(m.id.clone());
                let unread = if m.role == MailboxRole::Custom { unread_in(&scope) } else { 0 };
                out.push(SwitchEntry { scope, label: m.name.clone(), account: Some(account.clone()), role: Some(m.role), unread, group_start: first });
                first = false;
            }
        }
        out
    }

    /// Whether the conversation counted as new when the list was last refreshed.
    pub fn is_fresh(&self, id: &ThreadId) -> bool {
        self.by_id.get(id).and_then(|&i| self.fresh.get(i).copied()).unwrap_or(false)
    }

    // Changing the state.

    pub fn step(&mut self, event: Event, now: f64) -> Effects {
        let mut fx = Effects::new();
        match event {
            Event::Move(delta) => self.move_cursor(delta, &mut fx),
            Event::Activate(item) => self.activate(item, Focus::List, &mut fx),
            Event::OpenCursor => {
                if let Some(item) = self.cursor() {
                    self.activate(item, Focus::Reader, &mut fx);
                }
            }
            Event::Back => self.back(&mut fx),
            Event::Archive => self.archive(now, &mut fx),
            Event::ArchiveItem(item) => {
                if self.cursor().as_ref() == Some(&item) {
                    self.archive(now, &mut fx);
                } else {
                    match item {
                        Item::Thread(id) => self.move_threads(vec![id], Verb::Archive, now, &mut fx),
                        Item::Stack(id) => self.archive_stack(id, now, &mut fx),
                        Item::More(_) => {}
                    }
                }
            }
            Event::Delete => {
                if let Some(Item::Thread(id)) = self.target() {
                    self.move_threads(vec![id], Verb::Delete, now, &mut fx);
                }
            }
            Event::ToggleStar => {
                if let Some(Item::Thread(id)) = self.target() {
                    self.edit_thread(&id, |t| t.starred = !t.starred);
                    self.rebuild();
                }
            }
            Event::ToggleRead => self.toggle_read(&mut fx),
            Event::Undo => self.undo(&mut fx),
            Event::DismissNotice => self.set_notice(Notice::None),
            Event::Tick => {
                if let Notice::Shown { due, .. } = self.notice
                    && now >= due
                {
                    self.set_notice(Notice::None);
                }
            }
            Event::SetPreset(id) => {
                if self.settings.preset != id {
                    self.settings.preset = id;
                    self.route = Route { scope: self.route.scope.clone(), ..Route::default() };
                    self.refresh();
                    self.settings_changed(&mut fx);
                    self.carry_selection(&mut fx);
                }
            }
            Event::SetDensity(d) => {
                self.settings.set_density(d);
                self.settings_changed(&mut fx);
            }
            Event::SetReader(r) => {
                self.settings.set_reader(r);
                self.settings_changed(&mut fx);
            }
            Event::SetNavigator(on) => {
                self.settings.set_navigator(on);
                self.settings_changed(&mut fx);
            }
            Event::SetAppearance(a) => {
                self.settings.appearance = a;
                self.look_changed(&mut fx);
            }
            Event::SetTheme(t, accent) => {
                self.settings.set_theme(t, accent);
                self.look_changed(&mut fx);
            }
            Event::SetAccent(a) => {
                self.settings.accent = a;
                self.look_changed(&mut fx);
            }
            Event::SetTextSize(t) => {
                self.settings.text_size = t;
                self.look_changed(&mut fx);
            }
            Event::ResetAppearance => {
                self.settings.reset_appearance();
                self.settings_changed(&mut fx);
            }
            Event::ResetPreset => {
                self.settings.reset_preset();
                self.settings_changed(&mut fx);
            }
            Event::SetTab(tab) => self.set_route(Route { tab: Some(tab), ..self.route.clone() }, &mut fx),
            Event::StepTab(delta) => {
                let tabs = &self.list.tabs;
                if !tabs.is_empty() {
                    let at = tabs.iter().position(|t| Some(t.id) == self.list.active_tab).unwrap_or(0) as i32;
                    let next = tabs[(at + delta).rem_euclid(tabs.len() as i32) as usize].id;
                    self.set_route(Route { tab: Some(next), ..self.route.clone() }, &mut fx);
                }
            }
            Event::SetAll(all) => self.set_route(Route { all, stack: None, ..self.route.clone() }, &mut fx),
            Event::SetScope(scope) => self.set_route(Route { scope, stack: None, all: false, ..self.route.clone() }, &mut fx),
            Event::ToggleCommands => match self.overlay {
                Overlay::Commands { .. } => self.set_overlay(Overlay::None),
                _ => {
                    self.set_overlay(Overlay::Commands { query: String::new(), active: 0 });
                    fx.push(Effect::ClearQuery);
                    fx.push(Effect::Focus(FocusTarget::Commands));
                }
            },
            Event::OpenSettings => self.set_overlay(Overlay::Settings),
            Event::CloseOverlay => self.set_overlay(Overlay::None),
            Event::CommandQuery(text) => {
                if let Overlay::Commands { query, .. } = &self.overlay
                    && *query != text
                {
                    self.set_overlay(Overlay::Commands { query: text, active: 0 });
                }
            }
            Event::CommandMove(delta) => {
                let n = self.filtered_commands().len();
                if let Overlay::Commands { query, active } = &self.overlay
                    && n > 0
                {
                    let next = (*active as i32 + delta).rem_euclid(n as i32) as usize;
                    self.set_overlay(Overlay::Commands { query: query.clone(), active: next });
                }
            }
            Event::CommandRun => {
                if let Overlay::Commands { active, .. } = self.overlay {
                    fx.extend(self.step(Event::CommandPick(active), now));
                }
            }
            Event::CommandPick(index) => {
                if let Some(command) = self.filtered_commands().into_iter().nth(index) {
                    self.set_overlay(Overlay::None);
                    fx.extend(self.step(command.event, now));
                }
            }
            Event::OpenReply => self.open_reply(&mut fx),
            Event::CloseReply => {
                if self.reply != Reply::Closed {
                    self.set_reply(Reply::Closed);
                    fx.push(Effect::Focus(FocusTarget::Reader));
                }
            }
            Event::ToggleMessage(id) => {
                toggle(&mut self.expanded, id);
                self.revs.reader += 1;
            }
            Event::ToggleQuoted(id) => {
                toggle(&mut self.quoted, id);
                self.revs.reader += 1;
            }
            Event::FocusReader => self.set_focus(Focus::Reader),
            Event::FocusList => self.set_focus(Focus::List),
            Event::Point(item) => self.point(item),
            Event::ToggleSwitcher => match self.overlay {
                Overlay::Switcher { .. } => self.set_overlay(Overlay::None),
                _ => {
                    let active = self.switcher_entries().iter().position(|e| e.scope == self.route.scope).unwrap_or(0);
                    self.set_overlay(Overlay::Switcher { active });
                }
            },
            Event::SwitcherMove(delta) => {
                let n = self.switcher_entries().len();
                if let Overlay::Switcher { active } = self.overlay
                    && n > 0
                {
                    let next = (active as i32 + delta).rem_euclid(n as i32) as usize;
                    self.set_overlay(Overlay::Switcher { active: next });
                }
            }
            Event::SwitcherRun => {
                if let Overlay::Switcher { active } = self.overlay {
                    fx.extend(self.step(Event::SwitcherPick(active), now));
                }
            }
            Event::SwitcherPick(index) => {
                if let Some(entry) = self.switcher_entries().into_iter().nth(index) {
                    self.set_overlay(Overlay::None);
                    fx.extend(self.step(Event::SetScope(entry.scope), now));
                    fx.push(Effect::Focus(FocusTarget::List));
                }
            }
            Event::ToggleStack(id) => self.toggle_stack(id, &mut fx),
            Event::ToggleStarOf(id) => {
                self.edit_thread(&id, |t| t.starred = !t.starred);
                self.rebuild();
            }
            Event::ToggleReadOf(id) => {
                self.edit_thread(&id, |t| t.unread = !t.unread);
                self.rebuild();
            }
        }
        fx
    }

    /// Bundles open in place rather than in place of the list (Shelf).
    fn shelved(&self) -> bool {
        self.view.spec.presentation == Presentation::Shelf
    }

    /// The open bundle a conversation shows under, if any.
    pub fn bundle_of(&self, id: &ThreadId) -> Option<&'static str> {
        self.list.items.iter().find_map(|i| match i {
            ListItem::Member { index, stack, .. } if self.threads[*index].id == *id => Some(*stack),
            _ => None,
        })
    }

    fn toggle_stack(&mut self, id: &'static str, fx: &mut Effects) {
        let mut open = self.route.open.clone();
        match open.iter().position(|s| *s == id) {
            Some(at) => {
                open.remove(at);
            }
            None => open.push(id),
        }
        let inside = matches!(self.cursor(), Some(Item::Thread(t)) if self.bundle_of(&t) == Some(id));
        self.route.open = open;
        self.rebuild();
        // Opening scrolls the bundle's first few conversations into view.
        if self.route.open.contains(&id) {
            let shown = self.list.items.iter().filter_map(|i| match i {
                ListItem::Member { index, stack, .. } if *stack == id => Some(*index),
                _ => None,
            });
            if let Some(i) = shown.take(3).last() {
                fx.push(Effect::Reveal(self.threads[i].id.as_str().to_owned()));
            }
        }
        // Closing a bundle with the cursor inside leaves the cursor on the bundle.
        if inside && !self.route.open.contains(&id) {
            let item = Item::Stack(id);
            fx.push(Effect::Reveal(Self::item_key(&item)));
            self.set_selection(Selection::Cursor(item));
        }
    }

    fn point(&mut self, item: Item) {
        if self.list.position(&self.threads, &item).is_none() || self.cursor().as_ref() == Some(&item) {
            return;
        }
        match (&item, self.view.reader.beside()) {
            (Item::Thread(id), true) => {
                let id = id.clone();
                self.mark_read(&id);
                self.set_selection(Selection::Reading { thread: id, focus: Focus::List });
            }
            _ => self.set_selection(Selection::Cursor(item)),
        }
    }

    // Transitions.

    /// What a conversation command acts on: the open conversation, else the cursor's row.
    fn target(&self) -> Option<Item> {
        self.cursor()
    }

    /// Takes the current unread state as what counts as new.
    fn refresh(&mut self) {
        self.fresh = self.threads.iter().map(|t| t.unread).collect();
    }

    fn rebuild(&mut self) {
        self.view = self.settings.view();
        let next = list::build_fresh(&self.dir, &self.threads, &self.view, &self.route, &self.clock, Some(&self.fresh));
        if next != self.list {
            self.list = next;
            self.revs.list += 1;
        }
        self.revs.threads += 1;
    }

    fn set_selection(&mut self, next: Selection) {
        if next == self.selection {
            return;
        }
        let open = |s: &Selection| match s {
            Selection::Reading { thread, .. } => Some(thread.clone()),
            _ => None,
        };
        if open(&next) != open(&self.selection) {
            self.expanded.clear();
            self.quoted.clear();
            self.revs.reader += 1;
            if let (Reply::Open { thread }, Some(now_open)) = (&self.reply, open(&next))
                && *thread != now_open
            {
                self.set_reply(Reply::Closed);
            } else if open(&next).is_none() {
                self.set_reply(Reply::Closed);
            }
        }
        self.selection = next;
        self.revs.selection += 1;
    }

    fn set_overlay(&mut self, next: Overlay) {
        if next != self.overlay {
            self.overlay = next;
            self.revs.overlay += 1;
        }
    }

    fn set_notice(&mut self, next: Notice) {
        if next != self.notice {
            self.notice = next;
            self.revs.notice += 1;
        }
    }

    fn set_reply(&mut self, next: Reply) {
        if next != self.reply {
            self.reply = next;
            self.revs.reply += 1;
            self.revs.reader += 1;
        }
    }

    fn set_focus(&mut self, focus: Focus) {
        if let Selection::Reading { thread, .. } = &self.selection {
            let thread = thread.clone();
            self.set_selection(Selection::Reading { thread, focus });
        }
    }

    fn edit_thread(&mut self, id: &ThreadId, f: impl FnOnce(&mut Thread)) {
        if let Some(&i) = self.by_id.get(id) {
            let t = &mut self.threads[i];
            f(t);
            t.rev = t.rev.wrapping_add(1);
            self.revs.reader += 1;
        }
    }

    fn mark_read(&mut self, id: &ThreadId) {
        if self.thread(id).is_some_and(|t| t.unread) {
            self.edit_thread(id, |t| t.unread = false);
            self.rebuild();
        }
    }

    /// A change to how things look and nothing else: no list to rebuild.
    fn look_changed(&mut self, fx: &mut Effects) {
        self.revs.settings += 1;
        fx.push(Effect::Save);
    }

    fn settings_changed(&mut self, fx: &mut Effects) {
        self.rebuild();
        self.revs.settings += 1;
        // A cursor whose row the new list doesn't have rests nowhere.
        if let Selection::Cursor(item) = &self.selection
            && self.list.position(&self.threads, item).is_none()
        {
            self.set_selection(Selection::Empty);
        }
        fx.push(Effect::Save);
    }

    /// After a preset switch the cursor stays on its conversation where the new list has it:
    /// a reader beside the list opens it, a reader in place of the list leaves the list showing
    /// with the cursor on it.
    fn carry_selection(&mut self, fx: &mut Effects) {
        let (thread, reading) = match &self.selection {
            Selection::Cursor(Item::Thread(id)) => (id.clone(), None),
            Selection::Reading { thread: id, focus } => (id.clone(), Some(*focus)),
            _ => return,
        };
        let item = Item::Thread(thread.clone());
        if self.list.position(&self.threads, &item).is_none() {
            self.reveal_in_route(&thread);
        }
        if self.list.position(&self.threads, &item).is_none() {
            self.set_selection(Selection::Empty);
            return;
        }
        match reading {
            // A conversation being read stays open in the new layout.
            Some(focus) => self.set_selection(Selection::Reading { thread, focus }),
            None if self.view.reader.beside() => {
                self.mark_read(&thread);
                self.set_selection(Selection::Reading { thread, focus: Focus::List });
            }
            None => self.set_selection(Selection::Cursor(item.clone())),
        }
        fx.push(Effect::Reveal(Self::item_key(&item)));
    }

    /// Changes the route so the list shows a conversation it holds back: the split it sorts
    /// into, its stack (opened in place or in place of the list), or the rest of its section.
    fn reveal_in_route(&mut self, id: &ThreadId) {
        let Some(&at) = self.by_id.get(id) else { return };
        let t = &self.threads[at];
        let fresh = self.fresh.get(at).copied().unwrap_or(t.unread);
        let spec = self.view.spec;
        let Some(section) = spec.sections.iter().find(|s| s.query.matches_fresh(t, fresh)) else { return };
        match (spec.presentation, section.kind) {
            (Presentation::Tabs, _) => self.route.tab = Some(section.id),
            (Presentation::Shelf, SectionKind::Stack) => {
                if !self.route.open.contains(&section.id) {
                    self.route.open.push(section.id);
                }
            }
            (Presentation::Stacked, SectionKind::Stack) => self.route.stack = Some(section.id),
            _ => self.route.more = true,
        }
        self.rebuild();
    }

    fn set_route(&mut self, route: Route, fx: &mut Effects) {
        if route == self.route {
            return;
        }
        self.route = route;
        self.refresh();
        self.rebuild();
        let keep_open = matches!(self.selection, Selection::Reading { .. }) && !self.view.reader.beside();
        if !keep_open {
            self.set_selection(Selection::Empty);
        }
        fx.push(Effect::Focus(FocusTarget::List));
    }

    fn selectable(&self) -> Vec<Item> {
        self.list.items.iter().filter_map(|i| i.item(&self.threads)).collect()
    }

    fn item_key(item: &Item) -> String {
        match item {
            Item::Thread(id) => id.as_str().to_owned(),
            Item::Stack(id) => format!("stack:{id}"),
            Item::More(id) => format!("more:{id}"),
        }
    }

    fn move_cursor(&mut self, delta: i32, fx: &mut Effects) {
        let items = self.selectable();
        if items.is_empty() {
            return;
        }
        let at = self.cursor().and_then(|c| items.iter().position(|i| *i == c));
        let next = match at {
            None if delta > 0 => 0,
            None => items.len() - 1,
            Some(at) => (at as i64 + i64::from(delta)).clamp(0, items.len() as i64 - 1) as usize,
        };
        let item = items[next].clone();
        fx.push(Effect::Reveal(Self::item_key(&item)));
        // With a reader beside the list, or while reading, the reader follows the cursor.
        let reading = match &self.selection {
            Selection::Reading { focus, .. } => Some(*focus),
            _ => None,
        };
        match (&item, self.view.reader.beside(), reading) {
            (Item::Thread(id), true, focus) => {
                let id = id.clone();
                self.mark_read(&id);
                self.set_selection(Selection::Reading { thread: id, focus: focus.unwrap_or(Focus::List) });
            }
            (Item::Thread(id), false, Some(_)) => {
                let id = id.clone();
                self.mark_read(&id);
                self.set_selection(Selection::Reading { thread: id, focus: Focus::Reader });
            }
            _ => self.set_selection(Selection::Cursor(item)),
        }
    }

    fn activate(&mut self, item: Item, focus: Focus, fx: &mut Effects) {
        match item {
            Item::Stack(id) if self.shelved() => {
                self.toggle_stack(id, fx);
                self.set_selection(Selection::Cursor(Item::Stack(id)));
                fx.push(Effect::Focus(FocusTarget::List));
            }
            Item::More(id) => {
                // The cursor lands on the first conversation the row held back.
                let at = self.list.position(&self.threads, &Item::More(id));
                self.route.more = true;
                self.rebuild();
                let first = at.and_then(|i| self.list.items.get(i)).and_then(|e| e.item(&self.threads));
                match first {
                    Some(item) => {
                        fx.push(Effect::Reveal(Self::item_key(&item)));
                        self.set_selection(Selection::Cursor(item));
                    }
                    None => self.set_selection(Selection::Empty),
                }
                fx.push(Effect::Focus(FocusTarget::List));
            }
            Item::Stack(id) => {
                self.route.stack = Some(id);
                self.route.all = false;
                self.rebuild();
                match self.selectable().into_iter().next() {
                    Some(first) => {
                        fx.push(Effect::Reveal(Self::item_key(&first)));
                        self.set_selection(Selection::Cursor(first));
                    }
                    None => self.set_selection(Selection::Empty),
                }
                fx.push(Effect::Focus(FocusTarget::List));
            }
            Item::Thread(id) => {
                let focus = if self.view.reader.beside() { focus } else { Focus::Reader };
                self.mark_read(&id);
                self.set_selection(Selection::Reading { thread: id, focus });
                if focus == Focus::Reader {
                    fx.push(Effect::Focus(FocusTarget::Reader));
                }
            }
        }
    }

    fn back(&mut self, fx: &mut Effects) {
        if self.overlay != Overlay::None {
            self.set_overlay(Overlay::None);
            return;
        }
        if self.reply != Reply::Closed {
            self.set_reply(Reply::Closed);
            fx.push(Effect::Focus(FocusTarget::Reader));
            return;
        }
        match self.selection.clone() {
            Selection::Reading { thread, .. } if !self.view.reader.beside() => {
                let item = Item::Thread(thread);
                fx.push(Effect::Reveal(Self::item_key(&item)));
                self.set_selection(Selection::Cursor(item));
                fx.push(Effect::Focus(FocusTarget::List));
                return;
            }
            Selection::Reading { thread, focus: Focus::Reader } => {
                self.set_selection(Selection::Reading { thread, focus: Focus::List });
                fx.push(Effect::Focus(FocusTarget::List));
                return;
            }
            _ => {}
        }
        if self.shelved() {
            let open = match self.cursor() {
                Some(Item::Thread(t)) => self.bundle_of(&t),
                Some(Item::Stack(s)) if self.route.open.contains(&s) => Some(s),
                _ => None,
            };
            if let Some(id) = open {
                self.toggle_stack(id, fx);
                let item = Item::Stack(id);
                fx.push(Effect::Reveal(Self::item_key(&item)));
                self.set_selection(Selection::Cursor(item));
                fx.push(Effect::Focus(FocusTarget::List));
                return;
            }
        }
        if let Some(stack) = self.route.stack {
            self.route.stack = None;
            self.rebuild();
            let item = Item::Stack(stack);
            fx.push(Effect::Reveal(Self::item_key(&item)));
            self.set_selection(Selection::Cursor(item));
            fx.push(Effect::Focus(FocusTarget::List));
        } else if self.route.all {
            self.route.all = false;
            self.rebuild();
            self.set_selection(Selection::Empty);
            fx.push(Effect::Focus(FocusTarget::List));
        }
    }

    fn archive(&mut self, now: f64, fx: &mut Effects) {
        match self.target() {
            Some(Item::Thread(id)) => self.move_threads(vec![id], Verb::Archive, now, fx),
            Some(Item::Stack(id)) => self.archive_stack(id, now, fx),
            Some(Item::More(_)) | None => {}
        }
    }

    /// The next row after the cursor that isn't one of `removed`, else the one before.
    fn next_after(&self, removed: &[ThreadId]) -> Option<Item> {
        let items = self.selectable();
        let at = self.cursor().and_then(|c| items.iter().position(|i| *i == c))?;
        let keeps = |i: &Item| !matches!(i, Item::Thread(id) if removed.contains(id));
        items[at + 1..].iter().find(|i| keeps(i)).or_else(|| items[..at].iter().rev().find(|i| keeps(i))).cloned()
    }

    fn move_threads(&mut self, ids: Vec<ThreadId>, verb: Verb, now: f64, fx: &mut Effects) {
        let previous: Vec<Thread> = ids.iter().filter_map(|id| self.thread(id).cloned()).collect();
        if previous.is_empty() {
            return;
        }
        let before = self.selection.clone();
        let next = self.next_after(&ids);
        for t in &previous {
            let boxes: Vec<MailboxId> = match verb {
                Verb::Archive => self.dir.archived(t),
                Verb::Delete => self.dir.trashed(t),
            };
            self.edit_thread(&t.id, |t| t.mailboxes = boxes);
        }
        self.rebuild();
        let cursor_removed = self.cursor().is_some_and(|c| matches!(&c, Item::Thread(id) if ids.contains(id)));
        if cursor_removed {
            let after = match (&self.selection, next) {
                // Beside the list, the reader moves on to the next conversation.
                (Selection::Reading { focus, .. }, Some(Item::Thread(id))) if self.view.reader.beside() => {
                    let (id, focus) = (id, *focus);
                    self.mark_read(&id);
                    Selection::Reading { thread: id, focus }
                }
                (_, Some(item)) => Selection::Cursor(item),
                (_, None) => Selection::Empty,
            };
            if let Some(item) = match &after {
                Selection::Cursor(item) => Some(item.clone()),
                Selection::Reading { thread, .. } => Some(Item::Thread(thread.clone())),
                Selection::Empty => None,
            } {
                fx.push(Effect::Reveal(Self::item_key(&item)));
            }
            if matches!(after, Selection::Cursor(_) | Selection::Empty) {
                fx.push(Effect::Focus(FocusTarget::List));
            }
            self.set_selection(after);
        }
        let n = previous.len();
        let (what, kind) = match verb {
            Verb::Archive => ("Archived", NoticeKind::Archived),
            Verb::Delete => ("Deleted", NoticeKind::Deleted),
        };
        let text = if n == 1 { what.to_owned() } else { format!("{what} {n} conversations") };
        self.show_notice(kind, text, Some(Undo { threads: previous, selection: before }), now, fx);
    }

    fn archive_stack(&mut self, id: &'static str, now: f64, fx: &mut Effects) {
        let Some((members, name)) = self.list.items.iter().find_map(|i| match i {
            ListItem::Stack { section, threads, .. } if section.id == id => Some((threads.clone(), section.name)),
            _ => None,
        }) else {
            return;
        };
        let previous: Vec<Thread> = members.iter().map(|&i| self.threads[i].clone()).collect();
        let before = self.selection.clone();
        let ids: Vec<ThreadId> = previous.iter().map(|t| t.id.clone()).collect();
        // The cursor moves on when it was on the stack or one of its conversations; archiving
        // a stack from the pointer leaves it where it is.
        let moves = match self.cursor() {
            Some(Item::Stack(s)) => s == id,
            Some(Item::Thread(t)) => ids.contains(&t),
            _ => false,
        };
        let next = if moves { self.next_after(&ids).filter(|i| *i != Item::Stack(id)) } else { None };
        for t in &previous {
            let boxes = self.dir.archived(t);
            self.edit_thread(&t.id, |t| t.mailboxes = boxes);
        }
        self.route.open.retain(|s| *s != id);
        self.rebuild();
        if moves {
            if let Some(item) = &next {
                fx.push(Effect::Reveal(Self::item_key(item)));
            }
            self.set_selection(next.map_or(Selection::Empty, Selection::Cursor));
        }
        let text = format!("Archived {} from {name}", previous.len());
        self.show_notice(NoticeKind::Archived, text, Some(Undo { threads: previous, selection: before }), now, fx);
    }

    fn toggle_read(&mut self, fx: &mut Effects) {
        let Some(Item::Thread(id)) = self.target() else { return };
        let was_unread = self.thread(&id).is_some_and(|t| t.unread);
        self.edit_thread(&id, |t| t.unread = !t.unread);
        self.rebuild();
        // Marking the conversation in front of you unread puts it back and returns to the list.
        if !was_unread && !self.view.reader.beside() && matches!(self.selection, Selection::Reading { .. }) {
            let item = Item::Thread(id);
            fx.push(Effect::Reveal(Self::item_key(&item)));
            self.set_selection(Selection::Cursor(item));
            fx.push(Effect::Focus(FocusTarget::List));
        }
    }

    fn show_notice(&mut self, kind: NoticeKind, text: String, undo: Option<Undo>, now: f64, fx: &mut Effects) {
        self.seq += 1;
        let due = now + NOTICE_SECS;
        self.set_notice(Notice::Shown { id: self.seq, kind, text, undo, due });
        fx.push(Effect::WakeAt(due));
    }

    fn undo(&mut self, fx: &mut Effects) {
        let Notice::Shown { undo: Some(undo), .. } = self.notice.clone() else { return };
        for t in undo.threads {
            if let Some(&i) = self.by_id.get(&t.id) {
                let rev = self.threads[i].rev.wrapping_add(1);
                self.threads[i] = Thread { rev, ..t };
            }
        }
        self.revs.reader += 1;
        self.rebuild();
        if let Some(item) = match &undo.selection {
            Selection::Cursor(item) => Some(item.clone()),
            Selection::Reading { thread, .. } => Some(Item::Thread(thread.clone())),
            Selection::Empty => None,
        } {
            fx.push(Effect::Reveal(Self::item_key(&item)));
        }
        self.set_selection(undo.selection);
        self.set_notice(Notice::None);
    }

    fn open_reply(&mut self, fx: &mut Effects) {
        let Some(Item::Thread(id)) = self.target() else { return };
        if self.open_thread().map(|t| &t.id) != Some(&id) {
            self.activate(Item::Thread(id.clone()), Focus::Reader, fx);
        }
        self.set_focus(Focus::Reader);
        if self.reply != (Reply::Open { thread: id.clone() }) {
            self.set_reply(Reply::Open { thread: id });
            fx.push(Effect::ClearReply);
        }
        fx.push(Effect::Focus(FocusTarget::Reply));
    }

    /// The tabs' presentation is on (Triage).
    pub fn has_tabs(&self) -> bool {
        self.view.spec.presentation == Presentation::Tabs && !self.list.tabs.is_empty()
    }

    /// The list's scope is picked with the switcher: navigator-scoped, with no navigator shown.
    pub fn has_switcher(&self) -> bool {
        self.view.spec.scope == crate::views::Scope::Navigator && !self.view.navigator
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verb {
    Archive,
    Delete,
}

fn toggle(list: &mut Vec<MessageId>, id: MessageId) {
    match list.iter().position(|x| *x == id) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(id),
    }
}
