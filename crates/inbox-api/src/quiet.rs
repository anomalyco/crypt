//! Mute and block: a muted conversation's later replies stay out of the inbox unless they're to
//! the person alone; a blocked sender's mail goes to Trash. Kept in this profile's store; the
//! engine applies them to new mail it sees, as changes to the mail like any other.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quiet {
    /// Newest first.
    pub muted: Vec<Muted>,
    /// Newest first.
    pub blocked: Vec<Blocked>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Muted {
    pub a: String,
    pub conversation: String,
    pub at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocked {
    /// Lowercase.
    pub address: String,
    /// As the sender's mail named them when blocked ("" when it gave none).
    pub name: String,
    pub at_ms: i64,
}
