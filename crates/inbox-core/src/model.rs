//! Provider-neutral mail model. Adapters for Gmail, Outlook, iCloud, IMAP and Nightmail map into
//! these shapes; nothing above the core branches on the provider.

use std::fmt;
use std::sync::Arc;

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
        pub struct $name(String);

        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id!(
    /// An account, such as "work".
    AccountId
);
id!(
    /// A mailbox (folder or label) within an account: "work:inbox".
    MailboxId
);
id!(
    /// A conversation: "t042".
    ThreadId
);
id!(
    /// One message in a conversation: "t042-m1".
    MessageId
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    Gmail,
    Outlook,
    Icloud,
    Imap,
    Nightmail,
}

/// How an account files mail: one folder per conversation, or any number of labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filing {
    Folders,
    Labels,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub id: AccountId,
    /// The name the person gave the account, shown on its mark and in the navigator.
    pub name: String,
    pub address: String,
    pub owner_name: String,
    pub provider: Provider,
    pub filing: Filing,
    /// The hue (OKLCH degrees) of the account's mark. The mark describes the account, never
    /// the provider.
    pub mark_hue: f32,
}

impl Account {
    /// The letter on the account's mark.
    pub fn initial(&self) -> char {
        self.name.chars().next().map_or('?', |c| c.to_ascii_uppercase())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MailboxRole {
    Inbox,
    Archive,
    Trash,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mailbox {
    pub id: MailboxId,
    pub account: AccountId,
    pub name: String,
    pub role: MailboxRole,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Address {
    pub name: String,
    pub email: String,
}

impl Address {
    pub fn first_name(&self) -> &str {
        self.name.split(' ').next().unwrap_or(&self.name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invite {
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub location: String,
}

/// What the sender sent. HTML is kept as sent; the reader shows [`Message::text`] for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Plain(String),
    Html(String),
}

/// Earlier text quoted under a message, folded by default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quoted {
    pub attribution: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub from: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub date_ms: i64,
    pub body: Body,
    /// The body as readable plain text: the plain body, or the text derived from the HTML.
    pub text: String,
    pub quoted: Option<Quoted>,
    pub attachments: Vec<Attachment>,
    pub invite: Option<Invite>,
    /// One line of plain text for list rows, computed once.
    pub preview: String,
    /// Marked Auto-Submitted by the software that sent it on someone's behalf (a help desk's
    /// replies are): the demo's source says so in its headers.
    pub auto: bool,
}

/// What kind of mail a conversation is. The core classifies it; views only query it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    People,
    Receipts,
    Deliveries,
    Newsletters,
    Notifications,
    Promotions,
    Social,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    pub id: ThreadId,
    pub account: AccountId,
    pub subject: String,
    /// Shared, so undo snapshots and list rebuilds don't copy message bodies.
    pub messages: Arc<[Message]>,
    /// A folder account's conversation is in exactly one mailbox; a label account's in any number.
    pub mailboxes: Vec<MailboxId>,
    pub category: Category,
    /// A colleague at the account's own organisation wrote in it.
    pub team: bool,
    pub unread: bool,
    /// When it's unread, how many of its newest messages are (one, unless a demo script says
    /// more: a "New" over two replies).
    pub unread_tail: usize,
    pub starred: bool,
    pub last_ms: i64,
    pub has_attachments: bool,
    pub has_invite: bool,
    /// Bumped on every change, so a view can reuse what it built for an unchanged conversation.
    pub rev: u32,
}

impl Thread {
    pub fn last(&self) -> Option<&Message> {
        self.messages.last()
    }
}

#[derive(Clone, Debug)]
pub struct MailData {
    pub accounts: Vec<Account>,
    pub mailboxes: Vec<Mailbox>,
    /// Newest first.
    pub threads: Vec<Thread>,
    pub owner: String,
}
