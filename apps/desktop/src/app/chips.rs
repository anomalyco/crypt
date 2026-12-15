//! Reply chips' requests (mail/chips.rs): the open conversation's newest message asked about
//! once, and a picked reply put in a new reply's words. A child of app.rs, as app/write.rs is.

use inbox_api::{Answer, Command, Fault};

use super::App;
use crate::backend::Pending;
use crate::compose::Field as ComposeField;

impl App {
    /// After the engine's answers are in: ask about the open conversation's newest message, once.
    pub(super) fn chips_tick(&mut self) {
        let Some(key) = self.mail.chips_to_ask() else { return };
        let id = self.submit(Command::SuggestReplies { account: key.account, conversation: key.id }, Pending::Chips);
        self.mail.chips_asked(id);
    }

    /// The engine's answer (Pending::Chips).
    pub(super) fn chips_answer(&mut self, id: u64, result: Result<Answer, Fault>) {
        let (message, replies) = match result {
            Ok(Answer::Suggested(s)) => (s.message, s.replies),
            _ => (String::new(), Vec::new()),
        };
        self.mail.chips_answer(id, &message, replies);
    }

    /// A picked reply, in the reply just opened: its words, above an untouched signature, as one
    /// step of the message's undo, the caret after them. Never sent from here.
    pub(super) fn chip_into_draft(&mut self, words: &str) {
        let c = &mut self.composer;
        if c.draft.is_none() {
            return;
        }
        let end = c.words_end();
        c.body.undo_group(|e| {
            e.set_selection(0, end);
            e.insert(words);
        });
        c.body.set_caret(words.len());
        c.focus(ComposeField::Body);
        c.edited(ComposeField::Body);
    }
}
