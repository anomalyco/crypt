//! "Remind me if no reply" as the engine has it, for the reader's line under the subject and the
//! command menu.
use super::Mail;
use inbox_api::Key;
use inbox_api::followup::FollowUp;

impl Mail {
    /// The engine's follow-ups (FollowUps), waiting and back.
    pub fn set_followups(&mut self, all: Vec<FollowUp>) {
        if self.followups != all {
            self.followups = all;
            self.revs.reader += 1;
        }
    }
    /// The conversation's follow-up, waiting or back.
    pub fn followup_of(&self, key: &Key) -> Option<&FollowUp> {
        self.followups.iter().find(|f| f.a == key.account && f.conversation.as_deref() == Some(key.id.as_str()))
    }
    /// The same eligibility for the command, its typed form and the composer's shortcut.
    pub fn followup_unavailable(&self) -> Option<&'static str> {
        const GMAIL: &str = "Follow-ups are available for messages you send from Gmail.";
        if *self.reply() != super::Reply::Closed {
            return (!self.followup_draft).then_some(GMAIL);
        }
        let one = self.alone_target().cloned().map(super::Item::Thread).or_else(|| self.cursor());
        let Some(super::Item::Thread(key)) = one.filter(|_| !self.picking() && !self.browsing() && !(self.in_drafts() && self.list_shown() && self.finder().is_none())) else {
            return Some("Choose one conversation you’ve replied to.");
        };
        if !self.directory().account(&key.account).is_some_and(|a| a.info.kind == "google") {
            return Some(GMAIL);
        }
        if self.in_spam(&key) || self.in_trash(&key) {
            return Some("Follow-ups aren’t available in Spam or Trash.");
        }
        let own = crate::compose::own_addresses_of(self.directory(), &key.account);
        let mine = self.summary(&key).and_then(|s| s.facts.sender_address.as_deref()).is_some_and(|e| own.iter().any(|o| o.eq_ignore_ascii_case(e.trim())));
        (!mine).then_some("You can set a follow-up after you reply.")
    }
}
