//! "Remind me if no reply" (follow-ups): the commands, and the part of the later tick that brings
//! a conversation back to the inbox when no one has replied by its time. A follow-up is kept on
//! this Mac's store, as a snooze is, and that tick is what acts on it.
use super::*;
use inbox_api::followup::FollowTarget;

impl Worker {
    /// Remind me if no reply: back to the inbox at `until_ms` unless someone else writes first.
    pub(super) fn follow_up(&mut self, target: FollowTarget, until_ms: i64) -> Result<Answer> {
        let now = submission::now();
        if until_ms <= now + 60_000 {
            return Err(Fault::Invalid);
        }
        let a = match &target {
            FollowTarget::Conversation(key) => key.account.clone(),
            FollowTarget::Draft { account, .. } => account.clone(),
        };
        // Gmail accounts only for now.
        if self.google_config(&a)?.is_none() {
            return Err(Fault::Invalid);
        }
        self.require_mail_writes(&a)?;
        let keys = match target {
            FollowTarget::Conversation(key) => {
                if self.store.scoped_targets("@live", &a, &key.id)?.is_empty() {
                    return Err(Fault::Stale);
                }
                self.store.followup_on(&a, &key.id, until_ms, now)?;
                vec![key]
            }
            FollowTarget::Draft { id, .. } => {
                self.store.followup_on_draft(&a, &id, until_ms, now)?;
                vec![]
            }
        };
        self.meta.read_flags.has_followups.store(true, std::sync::atomic::Ordering::Release);
        self.changed(vec![a], keys, false, false, true, false)?;
        Ok(Answer::Configured)
    }
    /// Not anymore: the follow-up (waiting or returned) is forgotten. Forgetting needs no rights.
    pub(super) fn unfollow(&mut self, target: FollowTarget) -> Result<Answer> {
        let a = match &target {
            FollowTarget::Conversation(key) => key.account.clone(),
            FollowTarget::Draft { account, .. } => account.clone(),
        };
        let keys = match target {
            FollowTarget::Conversation(key) => {
                self.store.followup_end(&a, &key.id)?;
                vec![key]
            }
            FollowTarget::Draft { id, .. } => {
                self.store.followup_end_draft(&a, &id)?;
                vec![]
            }
        };
        let any = self.store.has_followups().unwrap_or(true);
        self.meta.read_flags.has_followups.store(any, std::sync::atomic::Ordering::Release);
        self.changed(vec![a], keys, false, false, true, false)?;
        Ok(Answer::Configured)
    }
    /// Follow-ups waiting and returned (one account, or all), after the settle.
    pub(super) fn follow_ups(&mut self, account: Option<String>) -> Result<Answer> {
        self.store.followups_settle(submission::now())?;
        Ok(Answer::FollowUps(self.store.followups(account.as_deref())?))
    }
    /// The next time a follow-up is due. One already due at the last look (its account can't be
    /// written now, its message hasn't gone yet) is looked at again a minute after that look, at
    /// a fixed time however often the loop turns, and never later than one that comes due in the
    /// meantime; one that came due since is looked at now (as at start).
    pub(super) fn next_followup(&self) -> Option<i64> {
        let looked = LOOKED.load(std::sync::atomic::Ordering::Relaxed);
        let soonest = self.store.next_followup().ok().flatten()?;
        if soonest > looked {
            return Some(soonest);
        }
        let retry = looked + 60_000;
        Some(self.store.next_followup_after(looked).ok().flatten().map_or(retry, |t| t.min(retry)))
    }
    /// What came back now that no one replied by a follow-up's time: the conversation in the
    /// inbox, unread and at the top (what can't be written now waits for its next tick).
    pub(super) fn followup_tick(&mut self, now: i64) -> Result<usize> {
        LOOKED.store(now, std::sync::atomic::Ordering::Relaxed);
        let mut keys: Vec<Key> = self.store.followups_settle(now)?.into_iter().map(|(a, c)| Key::new(&a, &c)).collect();
        let mut n = 0;
        for f in self.store.followups_due(now)? {
            // The account can't be written now: its next tick tries again.
            if self.require_mail_writes(&f.a).is_err() {
                continue;
            }
            let Some(conversation) = f.conversation else {
                continue;
            };
            let inbox = self.store.catalog()?.boxes.into_iter().find(|b| b.account == f.a && b.role == "inbox").map(|b| b.id);
            let ids = self.store.scoped_targets("@live", &f.a, &conversation)?;
            // Everything of it is in Trash or Spam now: nothing to bring back.
            if ids.is_empty() {
                self.store.followup_end(&f.a, &conversation)?;
                continue;
            }
            let Some(inbox) = inbox else {
                continue;
            };
            self.store.queue_mail(&f.a, &conversation, &ids, &MailAction::Label { collection: inbox, apply: true }, now)?;
            // Unread is its newest message alone: nothing in it is new.
            if let Some(newest) = self.store.message_page_tail(&f.a, &conversation, None, 1)?.2.pop().map(|h| h.id).filter(|id| ids.contains(id)) {
                self.store.queue_mail(&f.a, &conversation, std::slice::from_ref(&newest), &MailAction::Read(false), now)?;
            }
            self.schedule_mail(&f.a)?;
            self.store.followup_returned(&f.a, &conversation, now)?;
            n += 1;
            keys.push(Key::new(&f.a, &conversation));
        }
        let any = self.store.has_followups().unwrap_or(true);
        self.meta.read_flags.has_followups.store(any, std::sync::atomic::Ordering::Release);
        if !keys.is_empty() {
            let accounts = keys.iter().map(|k| k.account.clone()).collect::<BTreeSet<_>>().into_iter().collect();
            self.changed(accounts, keys, false, true, true, false)?;
        }
        Ok(n)
    }
}
/// When the tick last looked at what was due (ms).
static LOOKED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
