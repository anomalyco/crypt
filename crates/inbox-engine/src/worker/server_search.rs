//! Round 13: search run by the providers themselves (IMAP SEARCH) for the IMAP and Microsoft
//! accounts of a scope: mail not downloaded or indexed here yet is found, fetched (headers, as a
//! sync would) and answered as list rows marked server (docs/engine.md "Round 13").
use super::*;

/// Per account: the keys the server found and the changes read for those not here yet.
pub(super) type Results = Vec<(String, Result<(Vec<String>, Vec<s::Change>)>)>;
/// One account's part: its key, its source, the folders to search, the messages it has here.
type Plan = (String, google::Remote, Vec<String>, std::collections::HashSet<String>);

impl Worker {
    pub(super) fn search_server(&mut self, id: u64, text: &str, scope: &str, limit: usize) -> Result<()> {
        if text.trim().is_empty() || text.len() > 1024 {
            return Err(Fault::Invalid);
        }
        let clock = LocalClock::now();
        let p = inbox_store::search::parse(text, clock.now_ms, i64::from(clock.offset_s) * 1000);
        let cat = self.store.catalog()?;
        let imap: BTreeMap<String,String> = self.store.imap_accounts()?.into_iter().map(|c| (c.name,c.caps)).collect();
        let mut not_searched: Vec<(String, String)> = vec![];
        // Accounts of the scope: a mailbox's own account, else every visible account.
        let own = cat.boxes.iter().find(|b| b.id == scope).map(|b| b.account.clone());
        let accounts: Vec<String> = cat.accounts.iter().map(|a| a.id.clone()).filter(|a| own.as_ref().is_none_or(|o| o == a)).collect();
        let why = if p.order.iter().any(|o| o.2) {
            Some("orNotOnServer")
        } else if p.filters.attachment.is_some() || !p.filters.mailbox.is_empty() || p.filters.waiting.is_some() {
            Some("filterNotOnServer")
        } else {
            None
        };
        let q = s::RemoteQuery {
            collection_scope: own.is_some(),
            text: p.terms.iter().map(|t| t.0.clone()).collect(),
            from: p.filters.from.clone(),
            to: p.filters.to.clone(),
            subject: p.filters.subject.clone(),
            before_ms: p.filters.before_ms,
            after_ms: p.filters.after_ms,
            unread: p.filters.unread,
            starred: p.filters.starred,
            collection: None,
            continuation: None,
            limit: limit.clamp(1, 200),
        };
        let mut plans: Vec<Plan> = vec![];
        for a in accounts {
            let Some(caps) = imap.get(&a) else {
                not_searched.push((a, "notImap".into()));
                continue;
            };
            if let Some(w) = why {
                not_searched.push((a, w.into()));
                continue;
            }
            let all_mail = caps.split_whitespace().any(|c| c.eq_ignore_ascii_case("X-GM-EXT-1"))
                && cat.boxes.iter().any(|b| b.account == a && b.role == "archive" && !b.assigned);
            let role_of = |b: &inbox_store::projection::BoxInfo| b.role.clone();
            let folders: Vec<String> = cat
                .boxes
                .iter()
                .filter(|b| b.account == a)
                .filter(|b| match scope {
                    _ if own.is_some() => b.id == scope,
                    "@everywhere" if all_mail => matches!(b.role.as_str(), "archive" | "junk" | "trash"),
                    "@live" if all_mail => b.role == "archive",
                    "@everywhere" => true,
                    "@inboxes" | "@inbox" => role_of(b) == "inbox",
                    "@sent" => role_of(b) == "sent",
                    "@drafts" => role_of(b) == "drafts",
                    "@trash" => role_of(b) == "trash",
                    "@spam" | "@junk" => role_of(b) == "junk",
                    _ => !matches!(role_of(b).as_str(), "trash" | "junk"),
                })
                .map(|b| b.id.clone())
                .take(64)
                .collect();
            let remote = match self.remote(&a) {
                Ok(r) => r,
                Err(f) => {
                    not_searched.push((a, format!("{f:?}")));
                    continue;
                }
            };
            let known = self.store.entry_ids(&a)?;
            plans.push((a, remote, folders, known));
        }
        let dir = self.dir.clone();
        let scope = scope.to_owned();
        self.server_searches += 1;
        self.jobs.spawn(async move {
            let mut results = vec![];
            for (a, remote, folders, known) in plans {
                let r = Lane::new(Priority::Interactive)
                    .run(async {
                        let (src, _, _) = remote.open_source(&dir, false).await?;
                        let mut keys: Vec<String> = vec![];
                        for f in folders {
                            let mut one = q.clone();
                            one.collection = Some(f);
                            match src.search(one).await {
                                Ok(page) => keys.extend(page.entries),
                                // A folder the server won't search (or a word it can't take): the rest go on.
                                Err(s::SourceError::Unsupported | s::SourceError::Gone) => {}
                                Err(e) => return Err(Fault::from(e)),
                            }
                        }
                        let mut unique = std::collections::HashSet::new();
                        keys.retain(|key| unique.insert(key.clone()));
                        // Not downloaded yet: read now, as a sync would (headers).
                        let mut changes = vec![];
                        for k in keys.iter().filter(|k| !known.contains(*k)).take(200) {
                            match src.reread(k).await {
                                Ok(c) => changes.extend(c),
                                Err(s::SourceError::Gone) => {}
                                Err(e) => return Err(Fault::from(e)),
                            }
                        }
                        Ok::<_, Fault>((keys, changes))
                    })
                    .await;
                results.push((a, r));
            }
            Done::ServerSearch { id, scope, results, not_searched }
        });
        Ok(())
    }
    pub(super) fn finish_server_search(&mut self, id: u64, scope: String, results: Results, mut not_searched: Vec<(String, String)>) {
        self.server_searches = self.server_searches.saturating_sub(1);
        let r = (|| -> Result<Answer> {
            let mut searched = vec![];
            let mut convs: Vec<Key> = vec![];
            let mut touched = vec![];
            for (a, r) in results {
                match r {
                    Ok((keys, changes)) => {
                        if !changes.is_empty() {
                            self.store.ingest_target(&a, changes)?;
                            touched.push(a.clone());
                        }
                        for k in keys {
                            if let Some(c) = self.store.entry_conversation(&a, &k)? {
                                let key = Key::new(&a, &c);
                                if !convs.contains(&key) {
                                    convs.push(key);
                                }
                            }
                        }
                        searched.push(a);
                    }
                    Err(f) => not_searched.push((a, format!("{f:?}"))),
                }
            }
            if !touched.is_empty() {
                self.changed(touched, vec![], true, true, true, false)?;
            }
            let mut rows = crate::list::summaries(&self.store, &scope, &convs)?;
            rows.sort_by_key(|x| std::cmp::Reverse(x.facts.date));
            Ok(Answer::ServerSearch(ServerSearch { hits: rows.into_iter().map(|row| SearchHit { row, matches: Matches::default(), server: true }).collect(), searched, not_searched }))
        })();
        self.reply(id, r);
    }
}
