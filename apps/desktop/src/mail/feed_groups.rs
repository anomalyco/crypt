//! Optional sender groups over the loaded Feed. The virtual list and keyboard use the same
//! rows. Headers expand and collapse; only actual conversations can be picked or edited.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use inbox_api::{Key, Row, Summary};

use super::{Effect, Effects, Item, List, Mail, Selection, item_key, key_str};
use crate::parts::rows::who;

// Group a few pages at once. A full screen of senders can represent hundreds
// of source rows, so scrolling alone can't request the next page.
const CHUNK: usize = 4 * super::PAGE;
pub(crate) const NEWER: &str = "feed-newer";
pub(super) const OLDER: &str = "feed-older";

pub(crate) fn more_label(id: &str) -> &'static str {
    if id == NEWER { "Load newer conversations" } else { "Load older conversations" }
}

/// One repeated sender in Feed (2 or more loaded conversations).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SenderGroup {
    /// Stable normalized key for this sender (lowercase address, fallback lowercase name).
    pub id: String,
    /// Clean display name for the sender.
    pub name: String,
    /// Sender address for hover tooltip.
    pub address: Option<String>,
    /// Newest message timestamp in this group.
    pub newest_ms: i64,
    /// Total loaded conversations in this group.
    pub total: usize,
    /// Unread loaded conversations in this group.
    pub unread: usize,
    /// Subject of the newest conversation.
    pub latest_subject: String,
    /// Up to 4 distinct remaining subjects for skimming while collapsed.
    pub other_subjects: Vec<String>,
    /// The conversation to land on when switching back to the flat list.
    pub newest_key: Key,
    /// A sender can deliver to more than one account in All Inboxes.
    pub mixed_accounts: bool,
    /// Whether this group is currently expanded to show its conversations.
    pub expanded: bool,
}

/// One row of the grouped Feed projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedRow {
    /// Quiet top heading summarizing the grouped Feed (and transparent if limited to loaded rows).
    Summary { label: String },
    More(&'static str),
    /// Collapsible header row for a repeated sender (2+ loaded conversations).
    Group(SenderGroup),
    /// An actual conversation nested under an expanded sender group.
    Member { group_id: String, key: Key },
    /// A single loaded conversation from a non-repeating sender.
    Single(Key),
}

impl FeedRow {
    pub fn vkey(&self) -> String {
        match self {
            FeedRow::Summary { .. } => "fg-summary".to_owned(),
            FeedRow::More(id) => item_key(&Item::More(id)),
            FeedRow::Group(g) => format!("fg-group:{}", g.id),
            FeedRow::Member { key, .. } => key_str(key),
            FeedRow::Single(key) => key_str(key),
        }
    }

    pub fn item(&self) -> Option<Item> {
        match self {
            FeedRow::Summary { .. } => None,
            FeedRow::More(id) => Some(Item::More(id)),
            FeedRow::Group(g) => Some(Item::FeedGroup(g.id.clone())),
            FeedRow::Member { key, .. } => Some(Item::Thread(key.clone())),
            FeedRow::Single(key) => Some(Item::Thread(key.clone())),
        }
    }
}

/// Cached projection of loaded Feed rows into sender groups.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedProjection {
    pub rows: Vec<FeedRow>,
    /// A hidden conversation points at its header, not an actionable thread.
    positions: HashMap<Item, usize>,
}

impl FeedProjection {
    pub fn items(&self) -> Vec<Item> {
        self.rows.iter().filter_map(FeedRow::item).collect()
    }

    pub fn group(&self, id: &str) -> Option<&SenderGroup> {
        self.rows.iter().find_map(|r| match r {
            FeedRow::Group(g) if g.id == id => Some(g),
            _ => None,
        })
    }

    pub(super) fn position(&self, item: &Item) -> Option<usize> {
        self.positions.get(item).copied()
    }

    pub(super) fn cursor(&self, item: &Item) -> Option<Item> {
        self.rows.get(self.position(item)?)?.item()
    }
}

type CacheStamp = (u64, u64, u64, u64);
type CachedProjection = Option<(CacheStamp, Arc<FeedProjection>)>;

/// Only the grouping preference persists. Open groups are local to this view.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub enabled: bool,
    pub expanded: HashSet<String>,
    pub rev: u64,
    pub visible: std::ops::Range<usize>,
    pub requested: std::ops::Range<usize>,
    cache: RefCell<CachedProjection>,
}

/// Normalized sender identity for grouping repeated newsletters/senders.
fn sender_identity(s: &Summary) -> (String, String, Option<String>) {
    let (name, addr_from_who) = who(s);
    let addr = s
        .facts
        .sender_address
        .as_deref()
        .or(addr_from_who.as_deref())
        .map(str::trim)
        .filter(|a| !a.is_empty());
    let key = match addr {
        Some(a) => a.to_ascii_lowercase(),
        None => name.trim().to_ascii_lowercase(),
    };
    let display = if name.trim().is_empty() {
        addr.unwrap_or("Unknown sender").to_owned()
    } else {
        name
    };
    (key, display, addr.map(str::to_owned))
}

fn summary_label(senders: usize, loaded: usize, total: usize, partial: bool) -> String {
    let s_word = if senders == 1 { "sender" } else { "senders" };
    let c_word = if loaded == 1 { "conversation" } else { "conversations" };
    if partial {
        let total = total.max(loaded);
        format!("{senders} {s_word} · {loaded} of {total} loaded")
    } else {
        format!("{senders} {s_word} · {loaded} {c_word}")
    }
}

/// Builds the sender-grouped Feed projection from the currently loaded `List` rows.
pub fn build(list: &List, expanded: &HashSet<String>) -> FeedProjection {
    struct Bucket<'a> {
        id: String,
        name: String,
        address: Option<String>,
        threads: Vec<&'a Summary>,
    }

    let mut order: Vec<Bucket<'_>> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let mut loaded_threads = 0usize;

    for row in list.held() {
        let (Row::Thread(s) | Row::Member { row: s, .. }) = row else {
            continue;
        };
        loaded_threads += 1;
        let (id, name, address) = sender_identity(s);
        if !id.is_empty() && let Some(&idx) = by_id.get(&id) {
            order[idx].threads.push(s);
        } else {
            let idx = order.len();
            by_id.insert(id.clone(), idx);
            order.push(Bucket { id, name, address, threads: vec![s] });
        }
    }

    if loaded_threads == 0 {
        return FeedProjection::default();
    }

    let total_threads = list.count.total.max(loaded_threads);
    let partial = list.lo() > 0 || list.end() < list.total() || total_threads > loaded_threads;
    let sender_count = order.len();
    let mut positions = HashMap::with_capacity(loaded_threads + sender_count);
    let mut rows = Vec::with_capacity(sender_count + 1);
    rows.push(FeedRow::Summary { label: summary_label(sender_count, loaded_threads, total_threads, partial) });
    if list.lo() > 0 {
        positions.insert(Item::More(NEWER), rows.len());
        rows.push(FeedRow::More(NEWER));
    }

    for mut bucket in order {
        if bucket.threads.len() == 1 {
            positions.insert(Item::Thread(bucket.threads[0].key.clone()), rows.len());
            rows.push(FeedRow::Single(bucket.threads[0].key.clone()));
            continue;
        }
        // A pinned issue can precede newer mail in the source list.
        bucket.threads.sort_by_key(|s| std::cmp::Reverse(s.facts.date));
        let first = bucket.threads[0];
        let latest_subject = crate::words::subject(&first.facts.subject);
        let mut other_subjects = Vec::new();
        for t in bucket.threads.iter().skip(1) {
            let subj = crate::words::subject(&t.facts.subject);
            if !subj.is_empty() && subj != latest_subject && !other_subjects.contains(&subj) {
                other_subjects.push(subj);
                if other_subjects.len() >= 4 {
                    break;
                }
            }
        }
        let unread = bucket.threads.iter().filter(|t| t.facts.unread).count();
        let is_open = expanded.contains(&bucket.id);
        let group_id = bucket.id.clone();
        let header = rows.len();
        positions.insert(Item::FeedGroup(group_id.clone()), header);
        rows.push(FeedRow::Group(SenderGroup {
            id: bucket.id,
            name: bucket.name,
            address: bucket.address,
            newest_ms: first.facts.date,
            total: bucket.threads.len(),
            unread,
            latest_subject,
            other_subjects,
            newest_key: first.key.clone(),
            mixed_accounts: bucket.threads.iter().any(|t| t.key.account != first.key.account),
            expanded: is_open,
        }));
        for t in bucket.threads {
            positions.insert(Item::Thread(t.key.clone()), if is_open { rows.len() } else { header });
            if is_open {
                rows.push(FeedRow::Member { group_id: group_id.clone(), key: t.key.clone() });
            }
        }
    }

    if list.end() < list.total() {
        positions.insert(Item::More(OLDER), rows.len());
        rows.push(FeedRow::More(OLDER));
    }
    FeedProjection { rows, positions }
}

impl Mail {
    pub fn group_feed(&self) -> bool {
        self.feed_groups.enabled
    }

    pub fn restore_feed_groups(&mut self, enabled: bool) {
        self.feed_groups.enabled = enabled;
    }

    pub(super) fn feed_window(&self) -> std::ops::Range<usize> {
        let range = &self.feed_groups.requested;
        let start = range.start.min(self.list.total().saturating_sub(1));
        start..range.end.max(start + CHUNK)
    }

    pub(super) fn feed_more(&mut self, id: &str) {
        let mut window = self.feed_window();
        if id == NEWER {
            window.start = self.list.lo().saturating_sub(CHUNK);
        } else {
            window.end = self.list.end() + CHUNK;
        }
        self.feed_groups.requested = window;
        self.want_more = true;
    }

    /// True when viewing the Feed split's own list (not searching, browsing files, or overlays).
    pub fn on_feed_list(&self) -> bool {
        self.splits_here()
            && self.list.active_tab == Some("feed")
            && self.finder.is_none()
            && self.browse.place.is_none()
            && !self.sender_overlay()
            && self.split_shown().is_none()
            && !self.dir.none()
    }

    /// True when opt-in Feed sender grouping is active for the currently shown list.
    pub fn feed_grouped(&self) -> bool {
        self.feed_groups.enabled && self.on_feed_list()
    }

    /// Revision bumped whenever Feed grouping or expansion changes.
    pub fn feed_groups_rev(&self) -> u64 {
        self.feed_groups.rev
    }

    /// Cached projection of the current loaded Feed rows into sender groups.
    pub fn feed_projection(&self) -> Arc<FeedProjection> {
        let stamp = (self.list.revision, self.list.version, self.revs.list, self.feed_groups.rev);
        if let Some((cached, proj)) = self.feed_groups.cache.borrow().as_ref()
            && *cached == stamp
        {
            return Arc::clone(proj);
        }
        let proj = Arc::new(build(&self.list, &self.feed_groups.expanded));
        *self.feed_groups.cache.borrow_mut() = Some((stamp, Arc::clone(&proj)));
        proj
    }

    /// Collapsing a group, or new mail turning a single into a group, must not leave hidden
    /// picks (including the previous range anchor) for a later bulk action.
    pub(super) fn retain_feed_picks(&mut self) {
        if self.picked.is_empty() || self.pick_all || !self.feed_grouped() {
            return;
        }
        let proj = self.feed_projection();
        let visible = |key: &Key| matches!(proj.cursor(&Item::Thread(key.clone())), Some(Item::Thread(_)));
        let before = self.picked.len();
        self.picked.retain(visible);
        self.pick_base.retain(visible);
        if self.pick_anchor.as_ref().is_some_and(|k| !visible(k)) {
            self.pick_anchor = None;
        }
        if self.picked.len() != before {
            self.picks_changed();
        }
    }

    pub(super) fn set_feed_groups(&mut self, on: bool, fx: &mut Effects) {
        if self.feed_groups.enabled == on {
            return;
        }
        fx.push(Effect::SavePanes);
        // A preference arriving during search, reading or composition must
        // not touch another list's cursor, selection or keyboard focus.
        if !self.on_feed_list() || !self.list_shown() {
            self.feed_groups.enabled = on;
            return;
        }
        let cursor = match self.cursor() {
            Some(Item::FeedGroup(id)) => self.feed_projection().group(&id).map(|g| Item::Thread(g.newest_key.clone())),
            item => item,
        };
        if on && self.pick_all {
            self.clear_picks();
        }
        self.feed_groups.enabled = on;
        if on {
            self.feed_groups.requested = self.list.lo()..self.list.end();
            self.want_more = true;
        }
        self.feed_groups.rev = self.feed_groups.rev.wrapping_add(1);
        self.revs.list += 1;

        self.retain_feed_picks();
        let cursor = if on { cursor.and_then(|c| self.feed_projection().cursor(&c)) } else { cursor };
        if let Some(item) = &cursor {
            fx.push(Effect::Reveal(item_key(item)));
        }
        self.set_selection(cursor.map_or(Selection::Empty, Selection::Cursor));
    }

    /// Expands or collapses one repeated sender group in Feed.
    pub(super) fn toggle_feed_group(&mut self, id: String, fx: &mut Effects) {
        if !self.feed_grouped() || self.feed_projection().group(&id).is_none() {
            return;
        }
        if !self.feed_groups.expanded.remove(&id) {
            self.feed_groups.expanded.insert(id.clone());
        }
        self.feed_groups.rev = self.feed_groups.rev.wrapping_add(1);
        self.revs.list += 1;
        self.retain_feed_picks();
        let item = Item::FeedGroup(id);
        self.set_selection(Selection::Cursor(item.clone()));
        fx.push(Effect::Reveal(item_key(&item)));
        fx.push(Effect::Focus(super::FocusTarget::List));
    }

    /// If the cursor is on or inside an expanded Feed sender group, returns its id.
    pub(super) fn expanded_feed_group_at_cursor(&self) -> Option<String> {
        if !self.feed_grouped() {
            return None;
        }
        let proj = self.feed_projection();
        match proj.rows.get(proj.position(&self.cursor()?)?)? {
            FeedRow::Group(g) if g.expanded => Some(g.id.clone()),
            FeedRow::Member { group_id, .. } => Some(group_id.clone()),
            _ => None,
        }
    }
}
