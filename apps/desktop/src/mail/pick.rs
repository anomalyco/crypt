//! Picking several conversations and acting on all of them at once. X picks the cursor's
//! conversation, Shift-J/K and Shift-click extend from where picking began, Cmd-click toggles
//! a row, Cmd-A picks every conversation in view (and offers the rest of the mailbox when more
//! than are loaded). E, #, S, Shift-U, L and V then act on all of them with one notice and one
//! undo; Escape lets them go. The list shows the change in the frame; the engine catches up.


use super::*;

/// What a bulk action does.
#[derive(Clone, Debug, PartialEq)]
pub enum Bulk {
    Archive,
    Delete,
    Star(bool),
    Read(bool),
    Label { collection: String, apply: bool },
    Move(String),
    Spam(bool),
    Remind(i64),
}

/// Toggles depend on the flags of the complete selection. An explicit
/// "mark read" or "mark unread" must never turn into its opposite.
#[derive(Clone, Debug)]
pub(super) enum Pending {
    Apply(Bulk),
    ToggleStar,
    ToggleRead,
    MarkAllRead,
}

impl Bulk {
    fn progress(&self, n: usize) -> String {
        let doing = match self {
            Bulk::Archive => "Marking done",
            Bulk::Delete => "Deleting",
            Bulk::Star(true) => "Starring",
            Bulk::Star(false) => "Unstarring",
            Bulk::Read(true) => "Marking read",
            Bulk::Read(false) => "Marking unread",
            Bulk::Label { apply: true, .. } => "Labeling",
            Bulk::Label { apply: false, .. } => "Removing the label from",
            Bulk::Move(_) => "Moving",
            Bulk::Spam(true) => "Marking as spam",
            Bulk::Spam(false) => "Moving to Inbox",
            Bulk::Remind(_) => "",
        };
        let sep = if doing.contains(' ') { ": " } else { " " };
        format!("{doing}{sep}{}…", dir::grouped(n))
    }
}

/// What a move on an account with labels (no folders) takes off.
enum Off {
    Inbox,
    Label(String),
    /// Trash or Spam, which the engine's own Move takes off with the rest.
    Held,
    Nothing,
}

impl Mail {
    /// The conversations picked, in the order they were picked.
    pub fn picked(&self) -> &[Key] {
        &self.picked
    }

    pub fn picking(&self) -> bool {
        !self.picked.is_empty() || self.pick_all
    }

    /// How many are picked: with everything picked, the mailbox's count less those let go.
    pub fn picked_count(&self) -> usize {
        if self.pick_all { self.list.count.total.saturating_sub(self.pick_except.len()) } else { self.picked.len() }
    }

    pub fn is_picked(&self, key: &Key) -> bool {
        if self.pick_all {
            return !self.pick_except.contains(key);
        }
        if self.picked.len() < 32 {
            return self.picked.contains(key);
        }
        // A set beside the list, made again when the picks change (pick_rev): with thousands
        // picked, every row asked this each frame (scale).
        let mut cache = self.picked_set.borrow_mut();
        if cache.as_ref().is_none_or(|(rev, n, _)| *rev != self.pick_rev || *n != self.picked.len()) {
            *cache = Some((self.pick_rev, self.picked.len(), self.picked.iter().cloned().collect()));
        }
        cache.as_ref().is_some_and(|(_, _, set)| set.contains(key))
    }

    /// The picked conversations are in more than one account: a label or folder is one
    /// account's, so none is offered for all of them (7W1).
    pub fn picks_span_accounts(&self) -> bool {
        if self.pick_all && self.dir.account_of(&self.route.scope).is_none() && self.dir.accounts.len() > 1 {
            return true;
        }
        let first = self.picked.first().map(|k| k.account.as_str());
        self.picked.iter().any(|k| Some(k.account.as_str()) != first)
    }

    /// Bumped whenever the picks change (for the rows' cache).
    pub fn pick_rev(&self) -> u64 {
        self.pick_rev
    }

    /// Every conversation in view is picked and the mailbox holds more than are loaded: how
    /// many it holds in all (for "Select all 3,214 in Inbox").
    pub fn more_to_pick(&self) -> Option<usize> {
        if self.pick_all || self.picked.is_empty() || self.feed_grouped() {
            return None;
        }
        // In search's results: every result loaded is picked and more are to come.
        if let Some(f) = self.finder.as_ref().filter(|f| !f.query.trim().is_empty()) {
            return (!self.selecting_matches() && self.picked.len() < f.total && f.next.is_some() && f.total > f.hits.len() && f.hits.iter().all(|h| self.is_picked(&h.row.key))).then_some(f.total);
        }
        // Conversations, not rows (rows count the day headings too: "Select all 405" of 401).
        let total = self.list.count.total;
        // The bar and its clearance are measured on each frame. Borrow the rows and
        // stop at the first unpicked one instead of cloning the whole list of keys.
        let mut loaded = 0;
        for row in &self.list.held {
            if let Row::Thread(s) | Row::Member { row: s, .. } = row {
                if !self.is_picked(&s.key) {
                    return None;
                }
                loaded += 1;
            }
        }
        (total > loaded).then_some(total)
    }

    /// What picking the rest is called, in the band and in ⌘K alike: search's results by
    /// their count, a mailbox by its name.
    pub fn more_to_pick_words(&self) -> Option<String> {
        let total = self.more_to_pick()?;
        Some(match self.finder.as_ref() {
            Some(f) if !f.query.trim().is_empty() && f.more => "Select all matching conversations".to_owned(),
            Some(f) if !f.query.trim().is_empty() => crate::words::plural_grouped(total, "Select all {n} results", "Select all {n} results"),
            _ => crate::words::fill("Select all {n} in {mailbox}", &[("n", &crate::mail::dir::grouped(total)), ("mailbox", &self.list_name())]),
        })
    }

    /// Every conversation in the mailbox is picked (less any let go), whether held or not.
    pub fn picking_everything(&self) -> bool {
        self.pick_all
    }

    /// Exceptions to the entire-mailbox selection, including rows no longer on screen.
    pub fn pick_exceptions(&self) -> &[Key] {
        &self.pick_except
    }

    /// The conversations the cursor moves over (search's results while searching).
    pub(super) fn thread_keys(&self) -> Vec<Key> {
        // Explicit split-wide commands (Mark Feed as read) also cover folded conversations.
        let items = if self.pick_all && self.feed_grouped() { self.list.items() } else { self.cursor_items() };
        items
            .into_iter()
            .filter_map(|i| match i {
                Item::Thread(k) => Some(k),
                _ => None,
            })
            .collect()
    }

    pub(super) fn picks_changed(&mut self) {
        self.pick_rev += 1;
        if self.picked.is_empty() {
            self.picked_set.get_mut().take();
        }
        self.revs.list += 1;
        self.revs.reader += 1;
    }

    /// X, or Cmd-click: this conversation in or out.
    pub(super) fn toggle_pick(&mut self, key: Key) {
        // Everything picked: X lets one go (or takes it back).
        if self.pick_all {
            if let Some(i) = self.pick_except.iter().position(|k| *k == key) {
                self.pick_except.remove(i);
            } else {
                self.pick_except.push(key.clone());
            }
            self.picked.retain(|k| !self.pick_except.contains(k));
            if self.picked_count() == 0 {
                self.clear_picks();
            } else {
                self.picks_changed();
            }
            return;
        }
        if let Some(i) = self.picked.iter().position(|k| *k == key) {
            self.picked.remove(i);
        } else {
            self.picked.push(key.clone());
        }
        self.pick_anchor = Some(key);
        // A range from here adds to these (Superhuman's and Finder's rule), never replaces them.
        self.pick_base = self.picked.clone();
        if self.picked.is_empty() {
            self.pick_all = false;
        }
        self.picks_changed();
    }

    /// Shift-J/K: the cursor moves and the picks run from where picking began to it, added to
    /// those picked one by one before (X, Cmd-click).
    pub(super) fn extend_pick(&mut self, delta: i32, fx: &mut Effects) {
        let Some(Item::Thread(from)) = self.cursor() else { return };
        if self.pick_anchor.is_none() || self.picked.is_empty() {
            self.pick_anchor = Some(from.clone());
            self.pick_base.clear();
        }
        // Sender headers take keyboard focus but are never part of a selection range.
        let delta = if self.feed_grouped() {
            let items = self.cursor_items();
            let Some(at) = items.iter().position(|i| i == &Item::Thread(from.clone())) else { return };
            let thread = |i: &usize| matches!(items[*i], Item::Thread(_));
            let next = if delta > 0 { (at + 1..items.len()).find(thread) } else { (0..at).rev().find(thread) };
            let Some(next) = next else { return };
            next as i32 - at as i32
        } else {
            delta
        };
        self.move_cursor(delta, fx);
        if let Some(Item::Thread(to)) = self.cursor() {
            self.pick_range(to);
        }
    }

    /// Shift-click: the picks run from where picking began (else the cursor) to this row,
    /// and the cursor goes there.
    pub(super) fn pick_to(&mut self, key: Key, fx: &mut Effects) {
        if self.pick_anchor.is_none() || self.picked.is_empty() {
            self.pick_anchor = match self.cursor() {
                Some(Item::Thread(k)) => Some(k),
                _ => Some(key.clone()),
            };
            self.pick_base.clear();
        }
        self.set_selection(Selection::Cursor(Item::Thread(key.clone())));
        fx.push(Effect::Reveal(item_key(&Item::Thread(key.clone()))));
        self.pick_range(key);
    }

    fn pick_range(&mut self, to: Key) {
        let keys = self.thread_keys();
        let Some(anchor) = self.pick_anchor.clone() else { return };
        let (Some(a), Some(b)) = (keys.iter().position(|k| *k == anchor), keys.iter().position(|k| *k == to)) else { return };
        let (lo, hi) = (a.min(b), a.max(b));
        let range = &keys[lo..=hi];
        let inside: std::collections::HashSet<&Key> = range.iter().collect();
        let mut picked: Vec<Key> = self.pick_base.iter().filter(|k| !inside.contains(k)).cloned().collect();
        picked.extend(range.iter().cloned());
        self.picked = picked;
        self.picks_changed();
    }

    /// Pick a whole search without walking its display pages. A pending action
    /// belongs to this selection only, not to later queries or a different scope.
    pub(super) fn pick_search(&mut self, now: f64, fx: &mut Effects) {
        let Some(f) = &self.finder else { return };
        if self.selecting_matches() {
            return;
        }
        let scope = self.find_scope();
        let text = find::engine_text(&f.query);
        if text != f.answered || scope != f.scope_answered || f.stale || f.indexing != 0 {
            self.selection_failed(Fault::Stale, now, fx);
            return;
        }
        if f.rejected || (f.more && f.next.is_none()) {
            self.selection_failed(Fault::Invalid, now, fx);
            return;
        }
        let after = f.next.clone().filter(|_| f.more || f.hits.len() < f.total);
        self.clear_picks();
        self.picked = self.thread_keys();
        self.picks_changed();
        if let Some(after) = after {
            self.find_selecting = Some(self.pick_rev);
            self.unsub_asks.push(Req::SearchSelection { text, scope, after, rev: self.pick_rev });
        }
    }

    pub fn selecting_matches(&self) -> bool {
        self.find_selecting.is_some()
    }

    fn selection_failed(&mut self, fault: Fault, now: f64, fx: &mut Effects) {
        self.clear_picks();
        let words = if fault == Fault::Stale {
            if let Some(f) = &mut self.finder {
                f.stale = true;
            }
            "Mail changed. Refresh the search to select all results."
        } else {
            "Couldn’t select every result. Narrow the search and try again."
        };
        self.show_notice_for(NoticeKind::Info, words.into(), None, UndoRef::None, 5.0, now, fx);
    }

    pub(super) fn search_picked(&mut self, rev: u64, text: &str, scope: &str, result: Result<Answer, Fault>, now: f64, fx: &mut Effects) {
        if self.find_selecting != Some(rev) {
            return;
        }
        self.find_selecting = None;
        if self.pick_rev != rev || scope != self.find_scope() || !self.finder.as_ref().is_some_and(|f| f.answered == text && find::engine_text(&f.query) == text) {
            self.bulk_when_held = None;
            return;
        }
        if self.finder.as_ref().is_some_and(|f| f.stale || !f.gone.is_empty() || !f.gone_unloaded.is_empty()) {
            self.selection_failed(Fault::Stale, now, fx);
            return;
        }
        let Ok(Answer::SearchSelection(rows)) = result else {
            self.selection_failed(result.err().unwrap_or(Fault::Invalid), now, fx);
            return;
        };
        let Some(f) = &mut self.finder else { return };
        let loaded: std::collections::HashSet<&Key> = f.hits.iter().map(|h| &h.row.key).collect();
        self.picked.clear();
        self.picked.reserve(rows.len());
        f.unloaded.reserve(rows.len().saturating_sub(loaded.len()));
        for (key, unread, starred) in rows {
            if !loaded.contains(&key) {
                f.unloaded.insert(key.clone(), (unread, starred));
            }
            self.picked.push(key);
        }
        f.total = self.picked.len();
        f.more = false;
        self.picks_changed();
        self.apply_pending(now, fx);
    }

    fn apply_pending(&mut self, now: f64, fx: &mut Effects) {
        let Some(pending) = self.bulk_when_held.take() else { return };
        let clear = matches!(pending, Pending::MarkAllRead);
        let action = match pending {
            Pending::Apply(what) => what,
            Pending::ToggleStar => self.bulk_toggle(true),
            Pending::ToggleRead => self.bulk_toggle(false),
            Pending::MarkAllRead => Bulk::Read(true),
        };
        self.bulk(action, now, fx);
        if clear {
            self.clear_picks();
        }
    }

    fn pick_flags(&self, key: &Key) -> Option<(bool, bool)> {
        self.finder.as_ref().and_then(|f| f.unloaded.get(key).copied())
            .or_else(|| self.summary(key).map(|s| (s.facts.unread, s.facts.starred)))
    }

    pub fn all_picked_marked(&self, star: bool) -> bool {
        // The tray asks on every frame. A uniform 100k selection would
        // otherwise scan every key twice even while the list is idle.
        let cache = &self.picked_marked[usize::from(star)];
        if let Some((rev, all)) = cache.get() && rev == self.revs.list {
            return all;
        }
        let all = self.picked.iter().all(|k| self.pick_flags(k).is_some_and(|(unread, starred)| if star { starred } else { !unread }));
        cache.set(Some((self.revs.list, all)));
        all
    }

    /// Cmd-A: every conversation in view.
    pub(super) fn pick_all_loaded(&mut self) {
        self.picked = self.thread_keys();
        self.pick_anchor = self.picked.first().cloned();
        self.pick_base = self.picked.clone();
        self.picks_changed();
    }

    /// Cmd-A, or "Select all 3,214 in Inbox": every conversation in the mailbox, held or not
    /// (the engine acts on them all at once: SubmitMailAll). Nothing more is loaded for it.
    pub(super) fn pick_everything(&mut self) {
        self.pick_all = true;
        self.pick_except.clear();
        self.pick_all_loaded();
        if self.missing().is_some() {
            self.want_more = true;
        }
    }

    /// A page arrived while everything is being picked: its conversations join, and the next
    /// page is asked for.
    pub(super) fn pick_page(&mut self) {
        if !self.pick_all {
            return;
        }
        // The held rows, less those let go (for what's shown; is_picked reads the except list).
        let keys: Vec<Key> = self.thread_keys().into_iter().filter(|k| !self.pick_except.contains(k)).collect();
        if keys != self.picked {
            self.picked = keys;
            self.picks_changed();
        }
    }

    /// `event` on `key` alone, as if nothing were picked; then the picks and the cursor are
    /// put back (less the conversation if it left the list). A Label… or Move to… opens the
    /// command menu for it (alone_target) and comes back here once a label is chosen.
    pub(super) fn alone(&mut self, key: Key, event: Event, now: f64) -> Effects {
        let saved = (std::mem::take(&mut self.picked), self.pick_all, std::mem::take(&mut self.pick_except), self.pick_anchor.take(), self.bulk_when_held.take());
        let before = self.selection.clone();
        self.pick_all = false;
        self.set_selection(Selection::Cursor(Item::Thread(key.clone())));
        let opens_menu = matches!(event, Event::CommandsWith(_));
        let fx = self.step_inner(event, now);
        if opens_menu && matches!(self.overlay, Overlay::Commands { .. }) {
            self.alone_target = Some(key.clone());
        }
        let (picked, all, except, anchor, held) = saved;
        let gone = self.list.position(&Item::Thread(key.clone())).is_none();
        self.picked = picked.into_iter().filter(|k| !(gone && *k == key)).collect();
        self.pick_all = all;
        self.pick_except = except;
        self.pick_anchor = anchor;
        self.bulk_when_held = held;
        self.picks_changed();
        // The cursor goes back where it was, if its row is still here.
        let back = match &before {
            Selection::Cursor(item) => self.list.position(item).is_some(),
            _ => true,
        };
        if back {
            self.set_selection(before);
        }
        fx
    }

    /// The demo's action on everything, or a picked subset's one action, once every row is held.
    pub(super) fn bulk_if_held(&mut self, now: f64, fx: &mut Effects) {
        if (self.pick_all || self.hold_all)
            && self.list.lo() == 0
            && self.list.end() >= self.list.total()
            && self.bulk_when_held.is_some()
        {
            self.hold_all = false;
            self.apply_pending(now, fx);
        }
    }

    /// Escape: nothing picked.
    pub(super) fn clear_picks(&mut self) {
        // What was waiting on a selection goes with it, even where nothing is picked now.
        self.find_selecting = None;
        if let Some(f) = &mut self.finder {
            f.unloaded.clear();
        }
        self.hold_all = false;
        self.bulk_when_held = None;
        if self.picked.is_empty() && !self.pick_all {
            return;
        }
        self.picked.clear();
        self.pick_except.clear();
        self.pick_anchor = None;
        self.pick_base.clear();
        self.pick_all = false;
        self.bulk_when_held = None;
        self.hold_all = false;
        self.picks_changed();
    }

    /// The bulk action an event means while conversations are picked.
    pub(super) fn bulk_of(event: &Event) -> Option<Bulk> {
        Some(match event {
            Event::Archive => Bulk::Archive,
            Event::Delete => Bulk::Delete,
            Event::MarkRead(read) => Bulk::Read(*read),
            Event::Label { collection, apply } => Bulk::Label { collection: collection.clone(), apply: *apply },
            Event::MoveTo(c) => Bulk::Move(c.clone()),
            Event::Spam(v) => Bulk::Spam(*v),
            _ => return None,
        })
    }

    /// Toggle on several: all starred unless all are, all read unless all are.
    pub(super) fn bulk_toggle(&self, star: bool) -> Bulk {
        let all = self.all_picked_marked(star);
        if star { Bulk::Star(!all) } else { Bulk::Read(!all) }
    }

    /// Acts on every picked conversation: each change shows at once, one notice says how many,
    /// and one Z takes them all back.
    pub(super) fn bulk(&mut self, what: Bulk, now: f64, fx: &mut Effects) {
        if std::env::var_os("INBOX_METRICS").is_some() {
            eprintln!("inbox: bulk {what:?}: picked {} pick_all {} one_action {} finder {} rows {}..{} of {} (held_when {:?})", self.picked.len(), self.pick_all, self.one_action(), self.finder.is_some(), self.list.lo(), self.list.end(), self.list.total(), self.bulk_when_held.as_ref());
        }
        // Everything picked in an account's mailbox: one engine action for all of it.
        // A reminder is set on each (the engine's Snooze), and Reminders' own are let go of one by
        // one. Trash and Spam say what isn't done there.
        let each = matches!(what, Bulk::Remind(_)) || (self.reminders_here() && matches!(what, Bulk::Archive | Bulk::Delete));
        if self.pick_all && self.finder.is_none() && self.one_action() && !each {
            if let Some(k) = self.thread_keys().first().cloned()
                && let Some(words) = self.held_here(&what, &k)
            {
                self.show_notice_for(NoticeKind::Info, words.to_owned(), None, UndoRef::None, 4.0, now, fx);
                return;
            }
            self.bulk_all(what, now, fx);
            return;
        }
        // Several hand-picked, or search results: one engine action on exactly those
        // (SubmitMailKeys, round 6) in bulk_keys, recorded whole and at once with one Undo.
        // The demo, everything picked: it goes once every row is held (missing() asks for them).
        if self.pick_all && self.finder.is_none() && (self.list.lo() > 0 || self.list.end() < self.list.total()) {
            self.bulk_when_held = Some(Pending::Apply(what));
            return;
        }
        // An action on a pending selection waits for all matching keys.
        if self.selecting_matches() {
            self.bulk_when_held = Some(Pending::Apply(what));
            return;
        }
        let keys = std::mem::take(&mut self.picked);
        self.pick_all = false;
        self.pick_except.clear();
        self.bulk_keys(what, keys, now, fx);
    }

    /// Mark All as Read on a mailbox from the sidebar: the one in view as Select All then Mark
    /// as Read would; another (an account's, not the demo's) as one engine action on it
    /// (SubmitMailAll), with its notice and Undo, without going there.
    pub(super) fn mark_all_read(&mut self, scope: MailScope, now: f64, fx: &mut Effects) {
        let unread = self.dir.unread(&scope);
        let here = scope == self.route.scope && self.finder.is_none();
        if here && !self.splits_here() && self.one_action() {
            // One engine action on the whole mailbox; nothing is picked after it.
            self.pick_all = true;
            self.pick_except.clear();
            self.bulk_all(Bulk::Read(true), now, fx);
            return;
        }
        if !self.one_action_in(&scope) {
            // Row by row (the demo, or an account that can't change mail): only the mailbox in
            // view, once every row of it is held. Nothing stays picked after it.
            if here {
                self.pick_everything();
                self.bulk_when_held = Some(Pending::MarkAllRead);
                self.bulk_if_held(now, fx);
            }
            return;
        }
        if unread == 0 {
            return;
        }
        let id_of = match &scope {
            MailScope::Inboxes => "@inboxes".to_owned(),
            MailScope::Starred => "@starred".to_owned(),
            MailScope::Mailbox(id) => id.as_str().to_owned(),
        };
        self.act_seq += 1;
        let id = self.act_seq;
        self.all_acts.push_back((id, id_of, MailAction::Read(true), Vec::new(), None));
        self.all_done.insert(id, format!("Marked read: {}", dir::grouped(unread)));
        self.all_words.insert(id, (String::new(), "mark"));
        self.show_notice(NoticeKind::Marked, format!("Marking read: {}…", dir::grouped(unread)), None, UndoRef::Pending(id), now, fx);
        if let Some(u) = self.history.last_mut() {
            u.again = None;
        }
    }

    /// Every conversation in the mailbox (less those let go) as one engine action
    /// (SubmitMailAll): shown done at once on the rows held, one notice, one Undo; the list is
    /// read again once the engine has answered.
    fn bulk_all(&mut self, what: Bulk, now: f64, fx: &mut Effects) {
        let action = match &what {
            Bulk::Archive => MailAction::Archive,
            Bulk::Delete => MailAction::Trash,
            Bulk::Star(v) => MailAction::Star(*v),
            Bulk::Read(v) => MailAction::Read(*v),
            Bulk::Label { collection, apply } => MailAction::Label { collection: collection.clone(), apply: *apply },
            Bulk::Move(c) => MailAction::Move { collection: c.clone() },
            Bulk::Spam(v) => MailAction::Spam(*v),
            Bulk::Remind(_) => return,
        };
        let scope = match &self.route.scope {
            MailScope::Inboxes => "@inboxes".to_owned(),
            MailScope::Starred => "@starred".to_owned(),
            MailScope::Mailbox(id) => id.as_str().to_owned(),
        };
        let except = std::mem::take(&mut self.pick_except);
        // Mark as read says how many it marks: the unread ones (review 7).
        let n = if matches!(what, Bulk::Read(true)) && except.is_empty() { self.dir.unread(&self.route.scope) } else { self.list.count.total.saturating_sub(except.len()) };
        let held: Vec<Key> = self.thread_keys().into_iter().filter(|k| !except.contains(k)).collect();
        // Done keeps every row in All mail, Starred, Sent, Drafts and on a label (a reminder's
        // leaves with it), so it leaves only where a held row actually goes (B19's rule).
        let leaving = match &what {
            Bulk::Archive => !held.iter().all(|k| self.archive_keeps_row(k)),
            Bulk::Delete | Bulk::Move(_) | Bulk::Spam(_) => true,
            Bulk::Label { collection, apply: false } => matches!(&self.route.scope, MailScope::Mailbox(id) if id.as_str() == collection),
            _ => false,
        };
        // A Done that keeps every row leaves the picks as they are, as the hand-picked one does
        // (B19); every other action here is done to the whole mailbox, with nothing picked after.
        let keep_picks = matches!(what, Bulk::Archive) && !leaving;
        self.list.begin_batch();
        for k in &held {
            match &what {
                _ if leaving => {
                    self.cache_drop_key(k);
                    self.list.remove(&Item::Thread(k.clone()));
                }
                Bulk::Star(v) => {
                    if let Some(s) = self.list.summary_mut(k) {
                        s.facts.starred = *v;
                    }
                }
                Bulk::Read(v) => {
                    if let Some(s) = self.list.summary_mut(k) {
                        s.facts.unread = !*v;
                    }
                }
                _ => {}
            }
        }
        self.list.end_batch();
        self.list.version = self.list.version.wrapping_add(1);
        self.revs.list += 1;
        if keep_picks {
            self.pick_except = except.clone();
        } else {
            self.picked.clear();
            self.pick_all = false;
            self.pick_anchor = None;
            self.pick_base.clear();
            self.picks_changed();
        }
        if leaving {
            self.set_selection(Selection::Empty);
        }
        self.act_seq += 1;
        let id = self.act_seq;
        self.all_acts.push_back((id, scope, action, except, None));
        let verb = match &what {
            Bulk::Archive => crate::words::MARKED_DONE,
            Bulk::Delete => "Deleted",
            Bulk::Star(true) => "Starred",
            Bulk::Star(false) => "Unstarred",
            Bulk::Read(true) => "Marked read",
            Bulk::Read(false) => "Marked unread",
            Bulk::Label { apply: true, .. } => "Labeled",
            Bulk::Label { apply: false, .. } => "Label removed from",
            Bulk::Move(_) => "Moved",
            Bulk::Spam(true) => crate::words::MARKED_SPAM,
            Bulk::Spam(false) => "Moved to Inbox",
            Bulk::Remind(_) => "",
        };
        let kind = match &what {
            Bulk::Delete => NoticeKind::Deleted,
            Bulk::Star(_) => NoticeKind::Starred,
            Bulk::Read(_) => NoticeKind::Marked,
            _ => NoticeKind::Archived,
        };
        // As the one-by-one runs say it: "Archived 2,218", "Marked read: 2,218". Until the engine
        // has it recorded (its answer), it says "Archiving 2,218…" (5B2: nothing claims it's done
        // before it's kept).
        let sep = if verb.contains(' ') { ": " } else { " " };
        let small = match &what { Bulk::Archive => "mark done", Bulk::Delete => "delete", Bulk::Star(_) => "star", Bulk::Read(_) => "mark", Bulk::Label { .. } => "label", Bulk::Move(_) | Bulk::Spam(false) => "move", Bulk::Spam(true) => "mark", Bulk::Remind(_) => "change" };
        self.all_done.insert(id, format!("{verb}{sep}{}", dir::grouped(n)));
        self.all_words.insert(id, (String::new(), small));
        self.show_notice(kind, what.progress(n), None, UndoRef::Pending(id), now, fx);
        if let Some(u) = self.history.last_mut() {
            u.again = None;
        }
    }

    /// Why an action isn't done to a conversation in Trash or Spam, where it isn't.
    fn held_here(&self, what: &Bulk, k: &Key) -> Option<&'static str> {
        let (trash, spam) = (self.in_trash(k), self.in_spam(k));
        let (r, there) = (self.rights(k), self.dir.rights(&k.account));
        let held = (trash || spam)
            && match what {
                Bulk::Archive => there.archive && !r.archive,
                Bulk::Delete => there.trash && !r.trash,
                Bulk::Remind(_) => true,
                _ => false,
            };
        held.then_some(if trash { crate::words::IN_TRASH } else { crate::words::IN_SPAM })
    }

    pub(super) fn bulk_keys(&mut self, what: Bulk, keys: Vec<Key>, now: f64, fx: &mut Effects) {
        let before = self.selection.clone();
        // What was picked stays picked after a star or a read, the ones it didn't change too.
        let asked = keys;
        let edit = match &what {
            Bulk::Archive => Some(Edit::Archive),
            Bulk::Remind(_) => Some(Edit::Archive),
            Bulk::Delete => Some(Edit::Trash),
            Bulk::Star(v) => Some(Edit::Star(*v)),
            Bulk::Read(v) => Some(Edit::Read(*v)),
            _ => None,
        };
        // What a place doesn't do is said, never nothing (they stay picked).
        let held = asked.first().and_then(|k| self.held_here(&what, k));
        // Deduplicate by borrowed keys and reuse the same set to place the
        // cursor. An exact large selection should not copy each ID twice.
        let mut set = std::collections::HashSet::with_capacity(asked.len());
        let keys: Vec<Key> = asked
            .iter()
            // Only what changes: a no-op first answer can otherwise dismiss
            // the whole run's notice.
            .filter(|k| match what {
                Bulk::Read(v) => self.pick_flags(k).is_none_or(|(unread, _)| unread == v),
                Bulk::Star(v) => self.pick_flags(k).is_none_or(|(_, starred)| starred != v),
                _ => true,
            })
            .filter(|k| match (&what, edit) {
                (Bulk::Remind(_), _) => self.can_remind(k),
                (_, Some(e)) => self.allowed(k, e),
                (Bulk::Label { .. }, None) => self.rights(k).label,
                (Bulk::Spam(v), None) => (self.in_spam(k) || (!*v && self.in_trash(k))) != *v && self.spam_action(k, *v).is_some(),
                (_, None) => self.rights(k).move_to || self.rights(k).label,
            })
            .filter(|k| set.insert(*k))
            .cloned()
            .collect();
        if keys.is_empty() {
            let words = match (&what, held) {
                (_, Some(words)) => Some(words),
                (Bulk::Remind(_), None) => Some(crate::words::REMIND_INBOX),
                _ => None,
            };
            if let Some(words) = words {
                let mut seen = std::collections::HashSet::new();
                self.picked = asked.into_iter().filter(|k| seen.insert(k.clone())).collect();
                self.show_notice_for(NoticeKind::Info, words.to_owned(), None, UndoRef::None, 4.0, now, fx);
            }
            self.picks_changed();
            return;
        }
        // What a move on labels takes off: the inbox, the label in view, or nothing (All mail,
        // Starred, Sent, a search everywhere).
        let gmail_off = {
            use dir::Role;
            let everywhere = self.finder.as_ref().is_some_and(|f| f.wide());
            match &self.route.scope {
                _ if everywhere => Off::Nothing,
                MailScope::Inboxes => Off::Inbox,
                MailScope::Mailbox(id) => match self.dir.mailbox(id).map(|b| Role::of(&b.role)) {
                    Some(Role::Inbox) => Off::Inbox,
                    Some(Role::Other) => Off::Label(id.as_str().to_owned()),
                    Some(Role::Trash | Role::Junk) => Off::Held,
                    _ => Off::Nothing,
                },
                MailScope::Starred => Off::Nothing,
            }
        };
        let leaves = |m: &Mail, w: &Bulk| match w {
            Bulk::Move(_) if matches!(gmail_off, Off::Nothing) && keys.iter().all(|k| !m.rights(k).move_to) => false,
            Bulk::Remind(_) => !m.reminders_here(),
            Bulk::Archive => !keys.iter().all(|k| m.archive_keeps_row(k)),
            Bulk::Delete | Bulk::Move(_) | Bulk::Spam(_) => true,
            Bulk::Label { collection, apply } => !apply && matches!(&m.route.scope, MailScope::Mailbox(id) if id.as_str() == collection),
            _ => false,
        };
        let leaving = leaves(self, &what);
        // Where the cursor goes when its row leaves: the next row that stays.
        let cursor = self.cursor();
        let next = match &cursor {
            Some(Item::Thread(c)) if leaving && set.contains(c) => {
                let items = self.cursor_items();
                let at = items.iter().position(|i| matches!(i, Item::Thread(k) if k == c)).unwrap_or(0);
                let stays = |i: &Item| !matches!(i, Item::Thread(k) if set.contains(k));
                items[at..].iter().find(|i| stays(i)).or_else(|| items[..at].iter().rev().find(|i| stays(i))).cloned()
            }
            _ => None,
        };
        // One conversation's notice names it (read before its row leaves).
        let subject = if keys.len() == 1 { self.summary(&keys[0]).map(|s| s.facts.subject.clone()) } else { None };
        let mut ids = Vec::new();
        // Which conversation each change is for (a move on labels is two): the tally is by
        // conversation.
        let mut owners: Vec<(u64, Key)> = Vec::new();
        // Several of an account's own (not the demo's): one engine action on exactly those
        // (SubmitMailKeys, round 6: batched to the server), each row's change shown at once. A
        // move on labels is two (the label added, the one in view taken off), under one Undo.
        // A move across folder and label accounts at once goes one by one, as before.
        let mixed_move = matches!(what, Bulk::Move(_)) && keys.iter().any(|k| self.rights(k).move_to) && keys.iter().any(|k| !self.rights(k).move_to);
        let each = matches!(what, Bulk::Remind(_)) || (matches!(what, Bulk::Archive | Bulk::Delete) && keys.iter().any(|k| self.in_reminders(k)));
        let subset = keys.len() > 1 && !mixed_move && !each && keys.iter().all(|k| self.dir.account(&k.account).is_some_and(|a| a.info.kind != "synthetic"));
        self.list.begin_batch();
        if subset {
            let actions: Vec<MailAction> = match (&what, edit) {
                (_, Some(e)) => vec![edit_action(e)],
                (Bulk::Label { collection, apply }, None) => vec![MailAction::Label { collection: collection.clone(), apply: *apply }],
                (Bulk::Move(c), None) if matches!(gmail_off, Off::Held) => vec![MailAction::Move { collection: c.clone() }],
                (Bulk::Move(c), None) if keys.iter().all(|k| !self.rights(k).move_to) => {
                    let mut v = vec![MailAction::Label { collection: c.clone(), apply: true }];
                    match &gmail_off {
                        Off::Inbox => v.push(MailAction::Archive),
                        Off::Label(id) => v.push(MailAction::Label { collection: id.clone(), apply: false }),
                        Off::Held | Off::Nothing => {}
                    }
                    v
                }
                (Bulk::Move(c), None) => vec![MailAction::Move { collection: c.clone() }],
                (Bulk::Spam(v), None) => vec![MailAction::Spam(*v)],
                _ => Vec::new(),
            };
            let scope = if self.finder.as_ref().is_some_and(|f| f.wide()) {
                "@live".to_owned()
            } else {
                match &self.route.scope {
                    MailScope::Inboxes => "@inboxes".to_owned(),
                    MailScope::Starred => "@starred".to_owned(),
                    MailScope::Mailbox(id) => id.as_str().to_owned(),
                }
            };
            // What shows at once: the edit itself, or, for a label or move that takes the row
            // out of what's on screen, its leaving.
            let shown = match (edit, leaving) {
                (Some(e), _) => Some(e),
                (None, true) if matches!(what, Bulk::Spam(true)) => Some(Edit::Trash),
                (None, true) => Some(Edit::Archive),
                _ => None,
            };
            for (n, action) in actions.into_iter().enumerate() {
                self.act_seq += 1;
                let id = self.act_seq;
                if n == 0
                    && let Some(e) = shown
                {
                    let hides = matches!(e, Edit::Trash) || (matches!(e, Edit::Archive) && leaving && self.finder.as_ref().is_some_and(|f| !f.wide()));
                    if hides && let Some(f) = &mut self.finder {
                        f.gone_unloaded.reserve(keys.len().min(f.unloaded.len()));
                    }
                    for k in &keys {
                        // The engine owns every target. Only held rows need a
                        // local edit, otherwise a large search builds thousands
                        // of invisible row patches and scans for each one.
                        if let Some(f) = &mut self.finder && let Some(flags) = f.unloaded.get_mut(k) {
                            match e {
                                Edit::Read(v) => flags.0 = !v,
                                Edit::Star(v) => flags.1 = v,
                                _ if hides => {
                                    if let Some((key, _)) = f.unloaded.remove_entry(k) {
                                        f.gone_unloaded.insert(key);
                                        f.total = f.total.saturating_sub(1);
                                    }
                                }
                                _ => {}
                            }
                            continue;
                        }
                        let target = Target::Thread(k.clone());
                        let stays = matches!(e, Edit::Archive) && self.archive_keeps_row(k);
                        if let Some(f) = &mut self.finder {
                            f.touched.insert(k.clone());
                        }
                        self.edit_found(&target, e);
                        let le = LocalEdit { act: id, target, edit: e, revision: self.list.revision, answered: false, answered_at: 0.0, op: None, stays };
                        self.list.apply(&le);
                        self.local.push(le);
                    }
                    self.revs.list += 1;
                    self.revs.reader += 1;
                }
                // Its failure line names what it did ("Couldn't archive"), not "change".
                self.all_words.insert(id, (String::new(), super::verb(&action)));
                self.all_acts.push_back((id, scope.clone(), action, Vec::new(), Some(keys.clone())));
                ids.push(id);
            }
        }
        for k in keys.iter().filter(|_| !subset) {
            let waiting = matches!(what, Bulk::Archive | Bulk::Delete | Bulk::Remind(_)) && self.in_reminders(k);
            if waiting {
                self.wake(k);
            }
            let id = match (&what, edit) {
                (Bulk::Remind(until), _) if waiting => {
                    self.snooze_act(k, *until);
                    self.act_seq
                }
                (_, Some(e)) => {
                    let id = self.edit(Target::Thread(k.clone()), e);
                    if let Some(a) = self.acts.back_mut() {
                        if let Bulk::Remind(until) = what {
                            a.until = Some(until);
                        }
                        if waiting && let Some((scope, _)) = a.mail.as_mut() {
                            *scope = "@inboxes".to_owned();
                        }
                    }
                    id
                }
                (Bulk::Label { collection, apply }, None) => {
                    let action = MailAction::Label { collection: collection.clone(), apply: *apply };
                    self.server_act(k, action, leaving)
                }
                (Bulk::Move(c), None) if matches!(gmail_off, Off::Held) => self.server_act(k, MailAction::Move { collection: c.clone() }, true),
                (Bulk::Move(c), None) if !self.rights(k).move_to => {
                    // Labels, no folders: the label added, and the one in view taken off (the
                    // inbox by archiving); where nothing in view is a label, it only adds.
                    let add = self.server_act(k, MailAction::Label { collection: c.clone(), apply: true }, false);
                    let off = match &gmail_off {
                        Off::Inbox => self.edit(Target::Thread(k.clone()), Edit::Archive),
                        Off::Label(id) => self.server_act(k, MailAction::Label { collection: id.clone(), apply: false }, true),
                        Off::Held | Off::Nothing => 0,
                    };
                    if off != 0 {
                        ids.push(off);
                        owners.push((off, k.clone()));
                    }
                    add
                }
                (Bulk::Move(c), None) => self.server_act(k, MailAction::Move { collection: c.clone() }, true),
                (Bulk::Spam(v), None) => self.server_act(k, MailAction::Spam(*v), true),
                _ => continue,
            };
            if id != 0 {
                ids.push(id);
                owners.push((id, k.clone()));
            }
        }
        self.list.end_batch();
        if ids.is_empty() {
            self.picks_changed();
            return;
        }
        if leaving {
            self.picked.clear();
            self.pick_anchor = None;
            self.pick_base.clear();
            if let Some(n) = next {
                fx.push(Effect::Reveal(item_key(&n)));
                self.set_selection(Selection::Cursor(n));
                fx.push(Effect::Focus(FocusTarget::List));
            } else if matches!(cursor, Some(Item::Thread(ref c)) if set.contains(c)) {
                self.set_selection(Selection::Empty);
            }
        } else {
            // A star or a read keeps them picked, for the next action.
            self.picked = if set.len() == asked.len() {
                asked
            } else {
                let mut seen = std::collections::HashSet::new();
                asked.into_iter().filter(|k| seen.insert(k.clone())).collect()
            };
        }
        let n = if subset { keys.len() } else { ids.len() };
        let name = |m: &Mail, id: &str| m.dir.boxes.iter().find(|b| b.id == id).map_or_else(|| "label".to_owned(), |b| b.leaf.clone());
        // One conversation reads as it always has ("Archived", "Moved to Work"); several say how
        // many. A move that takes nothing off says where it stays.
        let n = keys.len().min(n);
        let many = |s: String, sep: &str| if n == 1 { s } else { format!("{s}{sep}{}", dir::grouped(n)) };
        let stays = matches!(&what, Bulk::Move(_)) && !leaving;
        let (kind, text) = match &what {
            Bulk::Archive => (NoticeKind::Archived, many(crate::words::MARKED_DONE.into(), ": ")),
            Bulk::Delete => (NoticeKind::Deleted, many("Deleted".into(), " ")),
            Bulk::Star(true) => (NoticeKind::Starred, many("Starred".into(), " ")),
            Bulk::Star(false) => (NoticeKind::Starred, many("Unstarred".into(), " ")),
            Bulk::Read(true) => (NoticeKind::Marked, many("Marked read".into(), ": ")),
            Bulk::Read(false) => (NoticeKind::Marked, many("Marked unread".into(), ": ")),
            Bulk::Label { collection, apply: true } => (NoticeKind::Labeled, many(format!("Labeled {}", name(self, collection)), ": ")),
            Bulk::Label { collection, apply: false } => (NoticeKind::Labeled, many(format!("Removed {}", name(self, collection)), ": ")),
            Bulk::Move(c) if stays => (NoticeKind::Labeled, many(format!("Labeled {}", name(self, c)), ": ") + &format!(" · it stays in {}", if self.finder.as_ref().is_some_and(|f| f.wide()) { "All mail".to_owned() } else { self.title() })),
            Bulk::Move(c) => (NoticeKind::Moved, many(format!("Moved to {}", name(self, c)), ": ")),
            Bulk::Spam(true) => (NoticeKind::Archived, many(crate::words::MARKED_SPAM.into(), ": ")),
            Bulk::Spam(false) => (NoticeKind::Archived, many("Moved to Inbox".into(), ": ")),
            // "3 reminders set for 8:00 AM tomorrow", not a count after the time.
            Bulk::Remind(until) => (NoticeKind::Reminded, if n == 1 { crate::words::reminder_set(&self.clock.when(*until)) } else { crate::words::fill("{n} reminders set for {when}", &[("n", &n.to_string()), ("when", &self.clock.when(*until))]) }),
        };
        // One by one: each answer's tally (one engine action answers whole).
        if keys.len() > 1 && !subset {
            let said = if matches!(what, Bulk::Remind(_)) { Some("Reminders") } else if text.starts_with("Marked") { text.split(':').next() } else { text.split([' ', ':']).next() }.unwrap_or("Changed").to_owned();
            self.bulk_run.push((said, keys.len(), owners, Vec::new(), None, ids[0]));
        }
        // An exact selection can be as large as the mailbox. Show progress
        // until the engine has recorded it, just as for a whole mailbox.
        let text = if subset {
            self.all_done.insert(ids[0], text);
            what.progress(n)
        } else {
            text
        };
        self.show_notice(kind, text, subject, UndoRef::Pending(ids[0]), now, fx);
        if let Some(u) = self.history.last_mut() {
            u.group = ids[1..].iter().map(|id| UndoRef::Pending(*id)).collect();
            u.bulk = Some((what, keys));
            u.again = None;
        }
        if let Notice::Shown { selection, .. } = &mut self.notice {
            *selection = before.clone();
        }
        if let Some(u) = self.history.last_mut() {
            u.selection = before;
        }
        self.picks_changed();
    }

    /// A label or move for one conversation, as part of a bulk action: the row leaves at once
    /// when it leaves the view; the server makes the change. The act's ID, 0 if none.
    fn server_act(&mut self, key: &Key, action: MailAction, leaves: bool) -> u64 {
        let shown = if matches!(action, MailAction::Spam(true)) { Edit::Trash } else { Edit::Archive };
        let Some(mail) = self.mail_action(&Target::Thread(key.clone()), action, None) else { return 0 };
        if leaves {
            let id = self.edit(Target::Thread(key.clone()), shown);
            if let Some(a) = self.acts.iter_mut().find(|a| a.id == id) {
                a.mail = Some(mail);
            }
            id
        } else {
            self.act_seq += 1;
            let id = self.act_seq;
            let subject = self.summary(key).map(|s| s.facts.subject.clone());
            self.acts.push_back(Act { id, target: Target::Thread(key.clone()), edit: Edit::Star(false), mail: Some(mail), until: None, subject, retried: 0 });
            id
        }
    }
}
