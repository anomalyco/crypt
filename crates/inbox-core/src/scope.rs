//! What of the mail one agent may see and change: the accounts, the inbox splits, and the senders
//! and searches kept from it. An agent's tier says what it may do (read, organize, send, manage);
//! its scope says to which mail. No I/O: the service keeps each client's scope and holds every
//! tool to it (`inbox-server`'s agents::scope); Settings › Agents edits it.

use serde::{Deserialize, Serialize};

use crate::hooks::sender_matches;

/// The most accounts, splits, senders or searches one scope names, and the longest one may be.
pub const ITEMS: usize = 64;
pub const ITEM_LEN: usize = 500;

/// One agent's data scope. Empty (the default) is all mail.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    /// Only these accounts' mail (account ids); None: every account's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_accounts: Option<Vec<String>>,
    /// Only conversations in these inbox splits ("important", "feed", "other", or a saved split's
    /// id); None: all mail. With splits named, mail outside the inbox (done, sent, older than the
    /// inbox's window) is kept from the agent too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_splits: Option<Vec<String>>,
    /// Conversations with a message from one of these are kept from the agent: an address, or
    /// "@domain" for every address there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_senders: Vec<String>,
    /// Conversations any of these searches finds are kept from the agent (the app's search
    /// syntax: "subject:payroll", "from:hr@example.com", "in:Finance").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude_queries: Vec<String>,
}

impl Scope {
    /// Whether nothing is kept from the agent.
    pub fn is_open(&self) -> bool {
        self.allowed_accounts.is_none() && self.allowed_splits.is_none() && self.blocked_senders.is_empty() && self.exclude_queries.is_empty()
    }

    /// The scope as it is kept: each item trimmed and listed once, an empty list of accounts or
    /// splits read as "all" (None). Err is one sentence saying what can't be kept.
    pub fn normalized(self) -> Result<Scope, String> {
        fn list(name: &str, items: Vec<String>, lower: bool) -> Result<Vec<String>, String> {
            let mut out: Vec<String> = Vec::new();
            for item in items {
                let item = if lower { item.trim().to_lowercase() } else { item.trim().to_owned() };
                if item.is_empty() {
                    return Err(format!("{name} can't hold an empty item."));
                }
                if item.chars().count() > ITEM_LEN || item.chars().any(char::is_control) {
                    return Err(format!("An item of {name} is at most {ITEM_LEN} characters, on one line."));
                }
                if !out.contains(&item) {
                    out.push(item);
                }
            }
            if out.len() > ITEMS {
                return Err(format!("{name} holds at most {ITEMS} items."));
            }
            Ok(out)
        }
        let some = |name: &str, items: Option<Vec<String>>| -> Result<Option<Vec<String>>, String> {
            Ok(match items {
                Some(items) => Some(list(name, items, false)?).filter(|items| !items.is_empty()),
                None => None,
            })
        };
        let blocked_senders = list("blocked_senders", self.blocked_senders, true)?;
        if let Some(bad) = blocked_senders.iter().find(|sender| !sender.contains('@') || sender.contains(char::is_whitespace)) {
            return Err(format!(r#"A blocked sender is an address or "@domain": {bad:?} is neither."#));
        }
        Ok(Scope {
            allowed_accounts: some("allowed_accounts", self.allowed_accounts)?,
            allowed_splits: some("allowed_splits", self.allowed_splits)?,
            blocked_senders,
            exclude_queries: list("exclude_queries", self.exclude_queries, false)?,
        })
    }

    /// Whether an account's mail is the agent's to see.
    pub fn allows_account(&self, account: &str) -> bool {
        self.allowed_accounts.as_ref().is_none_or(|allowed| allowed.iter().any(|id| id == account))
    }

    /// Whether a conversation in this built-in split (None: outside the inbox) and these saved
    /// splits is the agent's to see.
    pub fn allows_split(&self, split: Option<&str>, saved: &[String]) -> bool {
        let Some(allowed) = &self.allowed_splits else { return true };
        allowed.iter().any(|id| Some(id.as_str()) == split || saved.contains(id))
    }

    /// Whether mail from this address is kept from the agent.
    pub fn blocks_sender(&self, address: &str) -> bool {
        self.blocked_senders.iter().any(|blocked| sender_matches(blocked, address))
    }

    /// Whether this scope shows nothing `than` doesn't: every account and split it allows is
    /// allowed there, and everything kept from the agent there is kept here. An agent may narrow
    /// a scope; only the person widens one.
    pub fn narrows(&self, than: &Scope) -> bool {
        fn within(new: Option<&Vec<String>>, old: Option<&Vec<String>>) -> bool {
            match (new, old) {
                (_, None) => true,
                (None, Some(_)) => false,
                (Some(new), Some(old)) => new.iter().all(|item| old.contains(item)),
            }
        }
        within(self.allowed_accounts.as_ref(), than.allowed_accounts.as_ref())
            && within(self.allowed_splits.as_ref(), than.allowed_splits.as_ref())
            && than.blocked_senders.iter().all(|sender| self.blocked_senders.contains(sender))
            && than.exclude_queries.iter().all(|query| self.exclude_queries.contains(query))
    }

    /// A list of allowed accounts or splits after one of them is checked or unchecked in
    /// Settings, where `all` are the ones there are: None when the last one would go (one always
    /// stays), Some(None) when every one is checked again (all mail, ones added later included).
    #[allow(clippy::option_option, reason = "None: nothing changes; Some(None): no limit")]
    pub fn toggled(allowed: Option<&Vec<String>>, all: &[String], id: &str) -> Option<Option<Vec<String>>> {
        let mut now: Vec<String> = allowed.cloned().unwrap_or_else(|| all.to_vec());
        match now.iter().position(|had| had == id) {
            Some(at) => {
                now.remove(at);
            }
            None => now.push(id.to_owned()),
        }
        if now.is_empty() {
            return None;
        }
        if all.iter().all(|one| now.contains(one)) {
            return Some(None);
        }
        // In the order Settings lists them, then any it doesn't list (a saved split).
        now.sort_by_key(|one| all.iter().position(|known| known == one).unwrap_or(usize::MAX));
        Some(Some(now))
    }

    /// The scope in a few words, for a row in Settings: "2 accounts · Feed · 1 sender hidden".
    /// "All mail" when nothing is kept from the agent.
    pub fn summary(&self) -> String {
        if self.is_open() {
            return "All mail".to_owned();
        }
        let count = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        let mut parts = Vec::new();
        if let Some(accounts) = &self.allowed_accounts {
            parts.push(count(accounts.len(), "account", "accounts"));
        }
        if let Some(splits) = &self.allowed_splits {
            let names = splits
                .iter()
                .map(|split| match split.as_str() {
                    "important" => "Important".to_owned(),
                    "feed" => "Feed".to_owned(),
                    "other" => "Other".to_owned(),
                    saved => saved.to_owned(),
                })
                .collect::<Vec<_>>();
            parts.push(format!("{} only", names.join(", ")));
        }
        if !self.blocked_senders.is_empty() {
            parts.push(format!("{} hidden", count(self.blocked_senders.len(), "sender", "senders")));
        }
        if !self.exclude_queries.is_empty() {
            parts.push(format!("{} hidden", count(self.exclude_queries.len(), "search", "searches")));
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(items: &[&str]) -> Option<Vec<String>> {
        Some(items.iter().map(|item| (*item).to_owned()).collect())
    }

    #[test]
    fn the_default_is_all_mail() {
        let scope = Scope::default();
        assert!(scope.is_open());
        assert!(scope.allows_account("anything"));
        assert!(scope.allows_split(None, &[]));
        assert!(!scope.blocks_sender("bank@example.com"));
        assert_eq!(scope.summary(), "All mail");
    }

    #[test]
    fn an_empty_list_is_all() {
        let scope = Scope { allowed_accounts: some(&[]), allowed_splits: some(&[]), ..Scope::default() }.normalized();
        assert_eq!(scope, Ok(Scope::default()));
    }

    #[test]
    fn normalizing_trims_and_lists_each_once() {
        let scope = Scope { allowed_accounts: some(&[" work ", "work"]), blocked_senders: vec!["Bank@Example.com".into(), "bank@example.com ".into()], ..Scope::default() }.normalized();
        assert_eq!(scope, Ok(Scope { allowed_accounts: some(&["work"]), blocked_senders: vec!["bank@example.com".to_owned()], ..Scope::default() }));
        assert!(Scope { blocked_senders: vec!["the bank".into()], ..Scope::default() }.normalized().is_err());
        assert!(Scope { exclude_queries: vec![" ".into()], ..Scope::default() }.normalized().is_err());
    }

    #[test]
    fn accounts_and_splits_are_held_to_their_lists() {
        let scope = Scope { allowed_accounts: some(&["acct-a"]), allowed_splits: some(&["feed", "s7"]), ..Scope::default() };
        assert!(scope.allows_account("acct-a"));
        assert!(!scope.allows_account("acct-b"));
        assert!(scope.allows_split(Some("feed"), &[]));
        assert!(!scope.allows_split(Some("important"), &[]));
        assert!(scope.allows_split(Some("important"), &["s7".to_owned()]));
        // Outside the inbox there is no split to allow.
        assert!(!scope.allows_split(None, &[]));
    }

    #[test]
    fn a_blocked_sender_is_an_address_or_a_domain() {
        let scope = Scope { blocked_senders: vec!["hr@example.com".into(), "@bank.example".into()], ..Scope::default() };
        assert!(scope.blocks_sender("HR@example.com"));
        assert!(scope.blocks_sender("alerts@bank.example"));
        assert!(!scope.blocks_sender("ada@example.com"));
    }

    #[test]
    fn narrowing_never_shows_more() {
        let open = Scope::default();
        let work = Scope { allowed_accounts: some(&["work"]), ..Scope::default() };
        let both = Scope { allowed_accounts: some(&["work", "home"]), ..Scope::default() };
        let hidden = Scope { blocked_senders: vec!["hr@example.com".into()], ..work.clone() };
        assert!(work.narrows(&open));
        assert!(work.narrows(&both));
        assert!(hidden.narrows(&work));
        assert!(!open.narrows(&work));
        assert!(!both.narrows(&work));
        // Taking a hidden sender away shows more.
        assert!(!work.narrows(&hidden));
        assert!(open.narrows(&open));
    }

    #[test]
    fn a_checkbox_narrows_and_the_last_one_stays() {
        let all = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        // All checked: unchecking b leaves a and c.
        assert_eq!(Scope::toggled(None, &all, "b"), Some(some(&["a", "c"])));
        // Checking b again is all mail, not a list of three.
        assert_eq!(Scope::toggled(some(&["a", "c"]).as_ref(), &all, "b"), Some(None));
        // The last one can't be unchecked.
        assert_eq!(Scope::toggled(some(&["a"]).as_ref(), &all, "a"), None);
        // Kept in Settings' order, whatever order they were checked in.
        assert_eq!(Scope::toggled(some(&["c"]).as_ref(), &all, "a"), Some(some(&["a", "c"])));
    }

    #[test]
    fn the_summary_says_what_is_kept() {
        let scope = Scope { allowed_accounts: some(&["a", "b"]), allowed_splits: some(&["feed"]), blocked_senders: vec!["x@y.z".into()], exclude_queries: vec![] };
        assert_eq!(scope.summary(), "2 accounts · Feed only · 1 sender hidden");
    }

    #[test]
    fn it_is_written_without_what_it_leaves_open() {
        let scope = Scope { allowed_accounts: some(&["work"]), ..Scope::default() };
        assert!(scope.narrows(&Scope::default()));
        assert!(scope.blocked_senders.is_empty() && scope.exclude_queries.is_empty());
    }
}