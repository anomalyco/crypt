//! Mute and block: a muted conversation's later replies stay out of the inbox unless they're to
//! the person alone; a blocked sender's mail goes to Trash. Both are kept on this Mac's store, and
//! the later tick applies them to new mail, as changes to the mail like any other, which on a
//! server that isn't the account's fetching one go to the one that is.
use super::*;

impl Worker {
    /// Mute a conversation (on), or not anymore: its later replies stay out of the inbox. It isn't
    /// moved by this (the app marks it done with its own action).
    pub(super) fn mute(&mut self, key: Key, on: bool) -> Result<Answer> {
        if self.store.mute_set(&key.account, &key.id, on, submission::now())? {
            self.changed(vec![key.account.clone()], vec![key], false, true, true, false)?;
        }
        Ok(Answer::Configured)
    }
    /// Block a sender's address (on), or not anymore: their new mail goes to Trash, on every
    /// account.
    pub(super) fn block(&mut self, address: String, name: String, on: bool, from: Option<Key>) -> Result<Answer> {
        let address = address.trim();
        if !address.contains('@') {
            return Err(Fault::Invalid);
        }
        self.store.block_set(address, &name, on, from.as_ref().map(|k| (k.account.as_str(), k.id.as_str())), submission::now())?;
        let (accounts, keys) = match from {
            Some(key) => (vec![key.account.clone()], vec![key]),
            None => (vec![], vec![]),
        };
        self.changed(accounts, keys, false, false, true, false)?;
        Ok(Answer::Configured)
    }
    /// Muted conversations and blocked senders.
    pub(super) fn quiet_list(&self) -> Result<Answer> {
        Ok(Answer::Quiet(self.store.quiet()?))
    }
    /// The next time new mail a mute or a block takes is looked at: now, while there is any it
    /// hasn't looked at yet.
    pub(super) fn next_quiet(&self) -> Option<i64> {
        self.store.quiet_pending().unwrap_or(false).then(submission::now)
    }
    /// New mail a mute or a block takes: a muted conversation's reply out of the inbox, a blocked
    /// sender's to Trash. An account that can't be written now is skipped (the scan has passed it).
    pub(super) fn quiet_tick(&mut self, now: i64) -> Result<usize> {
        let mut n = 0;
        let mut accounts = BTreeSet::new();
        let mut keys: Vec<Key> = vec![];
        for hit in self.store.quiet_scan()? {
            if self.require_mail_writes(&hit.a).is_err() {
                continue;
            }
            let action = if hit.block { MailAction::Trash } else { MailAction::Archive };
            self.store.queue_mail(&hit.a, &hit.conversation, &hit.entries, &action, now)?;
            n += 1;
            accounts.insert(hit.a.clone());
            keys.push(Key::new(&hit.a, &hit.conversation));
        }
        for a in &accounts {
            self.schedule_mail(a)?;
        }
        if !keys.is_empty() {
            self.changed(accounts.into_iter().collect(), keys, false, true, true, false)?;
        }
        Ok(n)
    }
    /// A mute or a block made together with that mail action goes with it. Never stops the undo.
    pub(super) fn quiet_undone(&mut self, op: i64) {
        let undone = crate::log::ok_or_note("store: quiet_undone failed", self.store.quiet_undone(op));
        if undone == Some(true) {
            crate::log::ok_or_note("change not announced", self.changed(vec![], vec![], false, false, true, false));
        }
    }
}
