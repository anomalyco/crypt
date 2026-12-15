//! Reply chips (OpenCode): two or three short replies offered under a conversation's newest
//! message when it plainly asks the person something. Asked once per newest message, and only
//! about someone else's message that isn't from a program and asks something; the engine answers
//! nothing unless Settings › OpenCode is connected and the model is sure. Picking one (1, 2, 3,
//! or a press) opens the reply with it written; nothing is ever sent by itself.

use inbox_api::{Header, Key};

use super::{Mail, Reply};

/// What the app asked and what came back, for the open conversation's newest message.
#[derive(Default)]
pub struct Chips {
    /// The message asked about (its conversation and id): each is asked once.
    asked: Option<(Key, String)>,
    /// The request on its way.
    request: Option<u64>,
    /// The replies offered for that message.
    shown: Option<(Key, String, Vec<String>)>,
}

/// Whether a message is worth asking about: someone else's, not sent by a program or a list,
/// and asking something.
fn worth_asking(h: &Header, mine: bool) -> bool {
    if mine || h.automated.is_some() || h.unsubscribe.is_some() {
        return false;
    }
    let text = h.text.as_deref().unwrap_or(&h.preview);
    text.contains('?')
}

impl Mail {
    /// The open conversation's newest message, when it's one to ask about and hasn't been asked
    /// about yet: (conversation, message). Marks it asked.
    pub fn chips_to_ask(&mut self) -> Option<Key> {
        let key = self.open_key()?.clone();
        let page = self.reader().page.as_ref().filter(|p| p.key == key)?;
        let m = page.messages.last()?;
        let id = m.header.id.clone();
        if self.chips.asked.as_ref().is_some_and(|(k, i)| *k == key && *i == id) {
            return None;
        }
        let mine = m.header.from.address.as_deref().is_some_and(|a| self.is_mine(a));
        let worth = worth_asking(&m.header, mine);
        self.chips.asked = Some((key.clone(), id));
        worth.then_some(key)
    }
    /// The request for the message last marked asked went as engine request `id`.
    pub fn chips_asked(&mut self, id: Option<u64>) {
        self.chips.request = id;
    }
    /// The engine's answer to request `id`: the replies for `message` (none: nothing to offer).
    pub fn chips_answer(&mut self, id: u64, message: &str, replies: Vec<String>) {
        if self.chips.request != Some(id) {
            return;
        }
        self.chips.request = None;
        let Some((key, asked)) = self.chips.asked.clone() else { return };
        if asked != message || replies.is_empty() {
            return;
        }
        self.chips.shown = Some((key, asked, replies));
        self.revs.reader += 1;
    }
    /// The replies offered under the open conversation, while its reply is closed and its newest
    /// message is still the one they answer.
    pub fn chips(&self) -> &[String] {
        let Some((key, message, replies)) = &self.chips.shown else { return &[] };
        if self.open_key() != Some(key) || self.reply != Reply::Closed {
            return &[];
        }
        let newest = self.reader().page.as_ref().filter(|p| p.key == *key).and_then(|p| p.messages.last()).map(|m| m.header.id.as_str());
        if newest != Some(message.as_str()) {
            return &[];
        }
        replies
    }
}
