//! Every file in some mail, for the attachment browser: `Command::Files` and its page.
use crate::Key;
use serde::{Deserialize, Serialize};

/// Files counted in a page's `total`, at most; past it `capped` says there are more.
pub const FILES_TOTAL_CAP: usize = 5000;

/// One file as the attachment browser lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHit {
    /// The conversation it's in.
    pub key: Key,
    /// The message it came with: what `Attachment` takes as `message`.
    pub message: String,
    /// The part: `FileInfo.id`, what `Attachment` takes as `part`.
    pub part: String,
    /// A safe file name, as `FileInfo.name` has it.
    pub name: String,
    /// The sender's own file name, when the safe one differs from it.
    pub original_name: Option<String>,
    pub mime: String,
    /// The type its bytes say, once fetched on this server, when the declared type was generic
    /// or wrong.
    pub detected: Option<String>,
    /// Decoded bytes: the fetched file's own size once it's here, else the part's.
    pub size: u64,
    /// `size` is estimated from the encoded size (IMAP, not fetched yet): say "about".
    pub size_estimated: bool,
    /// Already fetched on this server: opens and saves offline.
    pub cached: bool,
    /// The message's date.
    pub date_ms: i64,
    /// Who sent the message: the name it gives, and the address.
    pub from: String,
    pub address: Option<String>,
    /// Sent from one of the person's own addresses.
    pub from_me: bool,
    /// The conversation's subject.
    pub subject: String,
}

/// A page of `Command::Files`, newest first unless the search requests oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePage {
    pub files: Vec<FileHit>,
    /// Continue with `Files { after: next, .. }` (the same text, scope and conversation); None at
    /// the end. Not tied to a server: any server with the mail reads it.
    pub next: Option<String>,
    /// The files there are in all, counted up to `FILES_TOTAL_CAP` (the first page only; 0 on
    /// later pages).
    pub total: usize,
    /// More than `FILES_TOTAL_CAP` files: say "5,000+".
    pub capped: bool,
    /// Messages here known to carry files that aren't listed, because their content isn't
    /// downloaded on this server yet (Gmail's has:attachment says so before it is): (conversation,
    /// message), in search order, up to 50, the first page only. Hydrate them and ask again to list
    /// their files.
    #[serde(default)]
    pub unlisted: Vec<(Key, String)>,
}
