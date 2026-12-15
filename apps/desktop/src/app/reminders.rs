//! Reminders between the app and the engine: when each conversation waiting in Reminders comes
//! back, asked again whenever the mail changes, so its row can say it.
use super::*;

impl App {
    /// The engine's waiting reminders (one ask at a time).
    pub(super) fn ask_snoozes(&mut self) {
        if self.pending.values().any(|p| matches!(p, Pending::Snoozes)) {
            return;
        }
        let _asked = self.submit(Command::Snoozes(None), Pending::Snoozes);
    }

    pub(super) fn snoozes_answer(&mut self, result: Result<Answer, Fault>) {
        if let Ok(Answer::Snoozes(all)) = result {
            self.mail.set_snoozes(all);
        }
    }
}
