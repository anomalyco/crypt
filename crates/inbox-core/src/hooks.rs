//! Hooks' model: the mail events a hook can wait for, the filters it holds each one against, and
//! the facts an event carries. No I/O: the service reads hooks.json, watches the engine and runs
//! what a hook names (`inbox-server`'s agents::hooks); this file is what both it and the tests
//! mean by an event and a match.

use serde::{Deserialize, Serialize};

/// A mail event a hook can fire on, as hooks.json and the event's JSON name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EventKind {
    /// New unread mail came into an inbox (never the person's own).
    #[serde(rename = "mail.arrived")]
    Arrived,
    /// A conversation was opened in the reader.
    #[serde(rename = "mail.opened")]
    Opened,
    /// A conversation was marked done: out of the inbox.
    #[serde(rename = "mail.archived")]
    Archived,
    /// A conversation went to Trash.
    #[serde(rename = "mail.deleted")]
    Deleted,
    /// A reply was accepted by the account's server.
    #[serde(rename = "mail.replied")]
    Replied,
    /// Any message was accepted by the account's server (replies and forwards included).
    #[serde(rename = "mail.sent")]
    Sent,
    /// A conversation was starred.
    #[serde(rename = "mail.starred")]
    Starred,
    /// A label was put on a conversation, or it was moved to a label or folder.
    #[serde(rename = "mail.labeled")]
    Labeled,
    /// A conversation was snoozed until a time.
    #[serde(rename = "mail.snoozed")]
    Snoozed,
}

impl EventKind {
    /// Every event, in the order the tools list them.
    pub const ALL: [EventKind; 9] = [
        EventKind::Arrived,
        EventKind::Opened,
        EventKind::Archived,
        EventKind::Deleted,
        EventKind::Replied,
        EventKind::Sent,
        EventKind::Starred,
        EventKind::Labeled,
        EventKind::Snoozed,
    ];

    /// The event's wire name: "mail.archived".
    pub const fn name(self) -> &'static str {
        match self {
            EventKind::Arrived => "mail.arrived",
            EventKind::Opened => "mail.opened",
            EventKind::Archived => "mail.archived",
            EventKind::Deleted => "mail.deleted",
            EventKind::Replied => "mail.replied",
            EventKind::Sent => "mail.sent",
            EventKind::Starred => "mail.starred",
            EventKind::Labeled => "mail.labeled",
            EventKind::Snoozed => "mail.snoozed",
        }
    }

    /// The event a wire name is; None for one this build doesn't know.
    pub fn parse(name: &str) -> Option<EventKind> {
        EventKind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// The inbox's built-in splits, as a hook's `split` filter and an event's `split` name them.
pub const SPLITS: [&str; 3] = ["important", "feed", "other"];
/// The longest a filter's text may be.
pub const FILTER_LEN: usize = 200;

/// What a hook waits for. Every part given must match; none matches every event of its kinds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// Only this account's mail (an account id from list_mailboxes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Only mail of this inbox split: "important", "feed" or "other".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<String>,
    /// The sender's name or address contains this, case-insensitive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_contains: Option<String>,
    /// The subject contains this, case-insensitive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_contains: Option<String>,
    /// Only while the conversation has unread mail.
    #[serde(default, skip_serializing_if = "is_false")]
    pub unread_only: bool,
    /// An address, or "@domain" for any address there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A label or folder: its name, case-insensitive, or its mailbox id. New mail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The app's search words. New mail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    /// true: only mail the inbox puts under Important; false: only the rest. New mail only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub important: Option<bool>,
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
fn is_false(value: &bool) -> bool {
    !*value
}

/// What an event says about its mail, as a hook's filters read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts<'a> {
    pub account: &'a str,
    /// The inbox split the conversation is in (or was in when it left the inbox).
    pub split: Option<&'a str>,
    /// The sender's display name.
    pub from: &'a str,
    /// The sender's address, when they gave one.
    pub address: Option<&'a str>,
    pub subject: &'a str,
    pub unread: bool,
}

impl When {
    /// One sentence saying what is wrong with a filter, or Ok.
    pub fn check(&self) -> Result<(), String> {
        let texts = [
            ("account", &self.account),
            ("split", &self.split),
            ("from_contains", &self.from_contains),
            ("subject_contains", &self.subject_contains),
            ("from", &self.from),
            ("label", &self.label),
            ("search", &self.search),
        ];
        for (name, value) in texts {
            let Some(value) = value else { continue };
            if value.trim().is_empty() {
                return Err(format!(r#""{name}" can't be empty."#));
            }
            let most = if name == "search" { 500 } else { FILTER_LEN };
            if value.chars().count() > most {
                return Err(format!(r#""{name}" is at most {most} characters."#));
            }
        }
        if let Some(split) = &self.split
            && !SPLITS.contains(&split.as_str())
        {
            return Err(r#""split" is "important", "feed" or "other"."#.to_owned());
        }
        Ok(())
    }

    /// Whether the filters that need nothing but the event's own facts all match: account, split,
    /// from_contains, subject_contains, unread_only and from. `label`, `search` and `important`
    /// ask the engine, and are the service's to check.
    pub fn matches(&self, facts: &Facts<'_>) -> bool {
        if self.account.as_deref().is_some_and(|account| account != facts.account) {
            return false;
        }
        if let Some(split) = self.split.as_deref()
            && facts.split != Some(split)
        {
            return false;
        }
        if let Some(wanted) = self.from_contains.as_deref() {
            let wanted = wanted.trim().to_lowercase();
            let name = facts.from.to_lowercase();
            let address = facts.address.unwrap_or_default().to_lowercase();
            if !name.contains(&wanted) && !address.contains(&wanted) {
                return false;
            }
        }
        if let Some(wanted) = self.subject_contains.as_deref()
            && !facts.subject.to_lowercase().contains(&wanted.trim().to_lowercase())
        {
            return false;
        }
        if self.unread_only && !facts.unread {
            return false;
        }
        if let Some(from) = self.from.as_deref()
            && !facts.address.is_some_and(|address| sender_matches(from, address))
        {
            return false;
        }
        true
    }
}

/// Whether `wanted` covers an address: the same address, or any address at the domain it names
/// with "@" ("@example.com"), both case-insensitive.
pub fn sender_matches(wanted: &str, address: &str) -> bool {
    let wanted = wanted.trim().to_lowercase();
    let address = address.trim().to_lowercase();
    if wanted.is_empty() {
        return false;
    }
    match wanted.strip_prefix('@') {
        Some(domain) => address.rsplit_once('@').is_some_and(|(_, there)| there == domain || there.ends_with(&format!(".{domain}"))),
        None => address == wanted,
    }
}

/// The split a conversation belongs to by its bundle alone, for one that has left the inbox (the
/// engine's own membership is the answer while it is there): mail from people is Important,
/// newsletters are the Feed, everything else Other.
pub fn split_of(category: &str) -> &'static str {
    match category {
        "People" => "important",
        "Newsletters" => "feed",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts<'static> {
        Facts { account: "work", split: Some("feed"), from: "Ada Example", address: Some("ada@Example.com"), subject: "Weekly Digest #12", unread: true }
    }

    #[test]
    fn names_round_trip_and_are_what_json_writes() {
        for kind in EventKind::ALL {
            assert_eq!(EventKind::parse(kind.name()), Some(kind));
            assert!(kind.name().starts_with("mail."));
        }
        assert_eq!(EventKind::parse("mail.exploded"), None);
        assert_eq!(EventKind::ALL.len(), 9);
    }

    #[test]
    fn an_empty_when_matches_everything() {
        assert!(When::default().matches(&facts()));
        assert!(When::default().matches(&Facts::default()));
    }

    #[test]
    fn every_given_filter_must_match() {
        let when = When { account: Some("work".into()), split: Some("feed".into()), from_contains: Some("ADA EXAMPLE".into()), subject_contains: Some("digest".into()), unread_only: true, ..When::default() };
        assert!(when.matches(&facts()));
        assert!(!when.matches(&Facts { account: "home", ..facts() }));
        assert!(!when.matches(&Facts { split: Some("important"), ..facts() }));
        assert!(!when.matches(&Facts { split: None, ..facts() }));
        assert!(!when.matches(&Facts { from: "Grace", address: Some("grace@example.org"), ..facts() }));
        assert!(!when.matches(&Facts { subject: "Invoice", ..facts() }));
        assert!(!when.matches(&Facts { unread: false, ..facts() }));
    }

    #[test]
    fn from_contains_reads_the_address_too() {
        let when = When { from_contains: Some("@example.com".into()), ..When::default() };
        assert!(when.matches(&facts()));
        assert!(!when.matches(&Facts { address: None, ..facts() }));
    }

    #[test]
    fn from_is_an_address_or_a_domain() {
        assert!(sender_matches("ADA@example.com", "ada@Example.com"));
        assert!(sender_matches("@example.com", "ada@example.com"));
        assert!(sender_matches("@example.com", "ada@mail.example.com"));
        assert!(!sender_matches("@mail.test", "ada@notmail.test"));
        assert!(!sender_matches("ada@example.com", "grace@example.com"));
        assert!(!sender_matches("", "ada@example.com"));
        let when = When { from: Some("@example.com".into()), ..When::default() };
        assert!(when.matches(&facts()));
        assert!(!when.matches(&Facts { address: None, ..facts() }));
    }

    #[test]
    fn check_names_the_filter_that_is_wrong() {
        assert!(When::default().check().is_ok());
        assert!(When { split: Some("feed".into()), ..When::default() }.check().is_ok());
        let wrong = |when: When| when.check().err().unwrap_or_default();
        assert!(wrong(When { split: Some("promotions".into()), ..When::default() }).contains("split"));
        assert!(wrong(When { account: Some("  ".into()), ..When::default() }).contains("account"));
        assert!(wrong(When { subject_contains: Some("x".repeat(201)), ..When::default() }).contains("subject_contains"));
    }

    #[test]
    fn a_bundle_names_its_split() {
        assert_eq!(split_of("People"), "important");
        assert_eq!(split_of("Newsletters"), "feed");
        assert_eq!(split_of("Receipts"), "other");
    }
}