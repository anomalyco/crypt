//! Passive inbox reads. Built-ins page the desktop's own view plan without headings or
//! navigation; saved tabs use the same bounded inbox search as the desktop's finder.
use super::*;
use inbox_core::search_text;
use inbox_store::search::{self, Hit};
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

struct SavedMatches<'a> {
    tab: &'a SavedSplit,
    text: String,
    matches: Matches,
}

#[derive(Default, Clone)]
struct Matches {
    hits: Vec<Hit>,
    more: bool,
}

fn search_keys(st: &Store, scope: &str, text: &str, clock: LocalClock, complete: bool) -> Result<Matches, Fault> {
    if !search_text::readable(text) {
        return Ok(Matches::default());
    }
    let parsed = search::parse(text, clock.now_ms, i64::from(clock.offset_s) * 1000);
    let page = st.search_all(&parsed, scope, clock.now_ms)?;
    // Only badges can stop at 1,000+. A saved tab's filter and page
    // boundary must operate on its entire recent inbox membership.
    if complete && page.capped {
        return Ok(Matches { hits: st.inbox_search_keys(&parsed, scope, clock.now_ms)?, more: false });
    }
    Ok(Matches { hits: page.hits, more: page.capped })
}

impl SavedMatches<'_> {
    fn unread(&self, st: &Store, scope: &str, clock: LocalClock, complete: bool) -> Result<Matches, Fault> {
        match search_text::unread_split_text(&self.tab.query, &self.text) {
            Some(text) => search_keys(st, scope, &text, clock, complete),
            None => Ok(Matches::default()),
        }
    }
}

fn membership(
    st: &Store,
    scope: p::ListScope<'_>,
    keys: &[Key],
    saved: &[SavedMatches<'_>],
    clock: LocalClock,
) -> Result<Vec<SplitMember>, Fault> {
    let keys = keys
        .iter()
        .map(|k| (k.account.clone(), k.id.clone()))
        .collect::<Vec<_>>();
    let mut members = BTreeMap::new();
    for (key, facet, _) in st.inbox_facets(scope, &keys)? {
        let split = builtin(&facet)?;
        members.insert(
            (key.account.clone(), key.id.clone()),
            SplitMember {
                key,
                split: split.into(),
                saved: vec![],
            },
        );
    }
    // A row beyond the badge's cap still belongs to that tab. Expand
    // other tabs one at a time rather than retaining every full key list.
    let inbox = format!("{SPLIT_SCOPE}{}", scope.id);
    for s in saved {
        let full;
        let hits = if s.matches.more && !members.is_empty() {
            let parsed = search::parse(&s.text, clock.now_ms, i64::from(clock.offset_s) * 1000);
            full = st.inbox_search_keys(&parsed, &inbox, clock.now_ms)?;
            &full
        } else {
            &s.matches.hits
        };
        for hit in hits {
            if let Some(m) = members.get_mut(&(hit.account.clone(), hit.conversation.clone())) {
                m.saved.push(s.tab.id.clone());
            }
        }
    }
    Ok(members.into_values().collect())
}

fn builtin(facet: &Facet) -> Result<&'static str, Fault> {
    section(PresetId::Splits, facet)
        .map(|i| PresetId::Splits.spec().sections[i].id)
        .ok_or(Fault::Invalid)
}

#[allow(clippy::too_many_arguments, reason = "internal engine read helper with snapshot/freshness state")]
pub(crate) fn inspect(
    st: &Store,
    mailbox: &str,
    tabs: &[SavedSplit],
    read: SplitRead,
    clock: LocalClock,
    revision: u64,
    fresh_epoch: u64,
    ignore_fresh: bool,
) -> Result<Answer, Fault> {
    let mut sc = st.list_scope(mailbox, clock.now_ms)?;
    sc.ignore_fresh = ignore_fresh;
    if !sc.is_inbox() || tabs.len() > 256 {
        return Err(Fault::Invalid);
    }
    let scope = format!("{SPLIT_SCOPE}{mailbox}");
    let mut saved = Vec::with_capacity(tabs.len());
    if !tabs.is_empty() {
        let addresses = owners(st, &st.shown_accounts()?)?
            .into_values()
            .flatten()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        for tab in tabs {
            let text = search_text::engine_text(&tab.query, &addresses);
            let selected = matches!(&read, SplitRead::Page { split, .. } if split == &tab.id);
            let hits = search_keys(st, &scope, &text, clock, selected)?;
            saved.push(SavedMatches {
                tab,
                text,
                matches: hits,
            });
        }
    }
    let mut q = ViewQuery::new(PresetId::Splits);
    q.route.scope = if mailbox == p::INBOXES {
        MailScope::Inboxes
    } else {
        MailScope::Mailbox(MailboxId::new(mailbox))
    };
    match read {
        SplitRead::Members(keys) => Ok(Answer::SplitMembers(membership(st, sc, &keys, &saved, clock)?)),
        SplitRead::Counts => {
            let mut counts: Vec<_> = groups(st, &q, sc)?
                .groups
                .into_iter()
                .map(|g| SplitCount {
                    id: g.spec.id.into(),
                    name: g.spec.name.into(),
                    total: g.count.total,
                    unread: g.count.unread,
                    more: false,
                    unread_more: false,
                })
                .collect();
            for s in &saved {
                let unread = s.unread(st, &scope, clock, false)?;
                counts.push(SplitCount {
                    id: s.tab.id.clone(),
                    name: s.tab.name.clone(),
                    total: s.matches.hits.len(),
                    more: s.matches.more,
                    unread: unread.hits.len(),
                    unread_more: unread.more,
                });
            }
            Ok(Answer::SplitCounts(counts))
        }
        SplitRead::Page {
            split,
            text,
            unread_only,
            limit,
            after,
        } => {
            let mut hash = DefaultHasher::new();
            (
                revision,
                fresh_epoch,
                mailbox,
                tabs,
                &split,
                &text,
                unread_only,
            )
                .hash(&mut hash);
            q.epoch = hash.finish();
            q.unread_only = unread_only;
            q.limit = limit.clamp(1, 200);
            let prefix = format!("page:{revision}:{}:", q.epoch);
            let offset = match after.as_deref() {
                Some(k) => k
                    .strip_prefix(&prefix)
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or(Fault::Stale)?,
                None => 0,
            };
            q.after = after;
            q.route.tab = PresetId::Splits
                .spec()
                .sections
                .iter()
                .find(|s| s.id == split)
                .map(|s| s.id);
            let (rows, total, more, next) = if q.route.tab.is_some() && text.is_empty() {
                let page = view_page(st, &q, clock, revision, true, ignore_fresh)?;
                let rows = page
                    .rows
                    .into_iter()
                    .filter_map(|r| match r {
                        Row::Thread(row) => Some(row),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                (rows, page.rows_total, false, page.next)
            } else {
                let (mut matches, order) = if text.is_empty() {
                    (vec![], None)
                } else {
                    if !search_text::readable(&text) {
                        return Err(Fault::Invalid);
                    }
                    let p = search::parse(&text, clock.now_ms, i64::from(clock.offset_s) * 1000);
                    (st.inbox_search_keys(&p, &scope, clock.now_ms)?, p.filters.sort)
                };
                let found = if let Some(tab) = saved.iter().find(|s| s.tab.id == split) {
                    let mut found = if unread_only {
                        tab.unread(st, &scope, clock, true)?
                    } else {
                        tab.matches.clone()
                    };
                    if !text.is_empty() {
                        // Retain the saved tab's order unless the new query
                        // explicitly orders its own matches.
                        if order.is_some() {
                            std::mem::swap(&mut matches, &mut found.hits);
                        }
                        let keys: HashSet<_> = matches.into_iter().collect();
                        found.hits.retain(|h| keys.contains(h));
                    }
                    found
                } else if q.route.tab.is_some() {
                    let pairs: Vec<_> = matches.iter().map(|h| (h.account.clone(), h.conversation.clone())).collect();
                    let mut keep = HashSet::new();
                    for (key, facet, unread) in st.inbox_facets(sc, &pairs)? {
                        if builtin(&facet)? == split && (!unread_only || unread) {
                            keep.insert(Hit { account: key.account, conversation: key.id });
                        }
                    }
                    // Facets come back in inbox order; the search owns the order here.
                    matches.retain(|h| keep.contains(h));
                    Matches { hits: matches, more: false }
                } else {
                    return Err(Fault::Invalid);
                };
                let total = found.hits.len();
                if offset > total {
                    return Err(Fault::Stale);
                }
                let end = offset.saturating_add(q.limit).min(total);
                (
                    hit_rows(st, &found.hits[offset..end])?,
                    total,
                    found.more,
                    (end < total).then(|| format!("{prefix}{end}")),
                )
            };
            let keys = rows.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
            let members = membership(st, sc, &keys, &saved, clock)?;
            Ok(Answer::SplitPage {
                rows,
                members,
                total,
                more,
                next,
            })
        }
    }
}

/// Conversation keys in one tab, before applying the message-level search.
pub(crate) fn message_scope(
    st: &Store,
    mailbox: &str,
    split: &str,
    tabs: &[SavedSplit],
    clock: LocalClock,
    ignore_fresh: bool,
) -> Result<Vec<Key>, Fault> {
    let mut sc = st.list_scope(mailbox, clock.now_ms)?;
    sc.ignore_fresh = ignore_fresh;
    if !sc.is_inbox() {
        return Err(Fault::Invalid);
    }
    let scope = format!("{SPLIT_SCOPE}{mailbox}");
    if let Some(tab) = tabs.iter().find(|t| t.id == split) {
        let addresses = owners(st, &st.shown_accounts()?)?
            .into_values()
            .flatten()
            .collect::<Vec<_>>();
        let text = search_text::engine_text(&tab.query, &addresses);
        return Ok(search_keys(st, &scope, &text, clock, true)?
            .hits
            .into_iter()
            .map(|h| Key::new(h.account, h.conversation))
            .collect());
    }
    if !PresetId::Splits
        .spec()
        .sections
        .iter()
        .any(|s| s.id == split)
    {
        return Err(Fault::Invalid);
    }
    let hits = st.inbox_search_keys(&search::Parsed::default(), &scope, clock.now_ms)?;
    let pairs = hits
        .into_iter()
        .map(|h| (h.account, h.conversation))
        .collect::<Vec<_>>();
    let mut keys = Vec::new();
    for (key, facet, _) in st.inbox_facets(sc, &pairs)? {
        if builtin(&facet)? == split {
            keys.push(key);
        }
    }
    Ok(keys)
}
