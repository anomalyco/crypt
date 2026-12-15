//! "Remind me if no reply": a conversation the person wrote in comes back to the inbox at a time
//! unless someone else writes in it first. Kept in this profile's store, as snoozes are; set on a
//! conversation, or on a draft before it goes (it then waits for that message to be sent).
use crate::Key;
use serde::{Deserialize, Serialize};

/// What a follow-up is set on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FollowTarget {
    /// A conversation: a reply is someone else's message after the person's newest one in it.
    Conversation(Key),
    /// A draft about to be sent (or scheduled): the follow-up waits for its message to go, and a
    /// reply is someone else's message after that.
    Draft { account: String, id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUp {
    pub a: String,
    /// None while the message it waits on hasn't gone yet (set on a draft).
    pub conversation: Option<String>,
    /// The draft it was set on, if it was.
    pub draft: Option<String>,
    /// A reply is a message from someone else dated after this.
    pub after_ms: i64,
    /// When it comes back to the inbox if there's no reply.
    pub until_ms: i64,
    /// When it was set.
    pub at_ms: i64,
    /// "waiting"; "returned" (back in the inbox, no reply yet: kept for the reader's line until a
    /// reply comes or the person sets or ends another).
    pub state: String,
    pub returned_ms: Option<i64>,
}
