//! Mute and block between the app and the engine: each change asked of it, and its lists asked
//! again whenever the mail changes, for the menu, the reader and Settings.
use super::*;
use crate::mail::quiet::QuietAct;

impl App {
    pub(super) fn quiet_act(&mut self, act: QuietAct) {
        let command = match act {
            QuietAct::Mute { key, on } => Command::Mute { key, on },
            QuietAct::Block { address, name, on, from } => Command::Block { address, name, on, from },
        };
        if self.submit(command, Pending::Quiet).is_none() {
            self.ask_quiet();
        }
    }

    /// The engine's lists (one ask at a time).
    pub(super) fn ask_quiet(&mut self) {
        if self.pending.values().any(|p| matches!(p, Pending::QuietList)) {
            return;
        }
        let _asked = self.submit(Command::Quiet, Pending::QuietList);
    }

    pub(super) fn quiet_answer(&mut self, p: Pending, result: Result<Answer, Fault>) {
        match (p, result) {
            (Pending::QuietList, Ok(Answer::Quiet(quiet))) => self.mail.set_quiet(quiet),
            (Pending::Quiet, Ok(_)) => {
                self.mail.refresh_mark_search(inbox_api::ThreadMark::Muted);
                self.ask_quiet();
            }
            (Pending::Quiet, Err(_)) => {
                let now = self.mail.last_now();
                let fx = self.mail.compose_notice(NoticeKind::Failed, crate::words::QUIET_FAILED.to_owned(), None, UndoRef::None, crate::mail::NOTICE_SECS, now);
                self.run(fx, None);
                self.ask_quiet();
            }
            _ => {}
        }
    }
}
