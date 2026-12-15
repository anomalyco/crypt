//! "Remind me if no reply" between the app and the engine: chosen while writing, it goes with the
//! message's Send (counted from when it goes); on a conversation, it's asked at once and confirmed
//! once the engine keeps it. The engine's list is asked again whenever the mail changes, for the
//! reader's line.
use super::*;
use inbox_api::followup::FollowTarget;

impl App {
    /// Remind me if no reply at this time, or not anymore: the message being written's, else the
    /// cursor's conversation (the menu's, which the mail model put the cursor on).
    pub(super) fn followup_event(&mut self, at: Option<i64>) {
        let writing = self.mail.composing_new() || matches!(self.mail.reply(), crate::mail::Reply::Open { .. });
        if writing && let Some(d) = self.composer.draft.as_ref() {
            self.composer.followup = at.map(|at| (d.id.clone(), at));
            self.composer.revision += 1;
            return;
        }
        let Some(crate::mail::Item::Thread(key)) = self.mail.cursor() else { return };
        let subject = self.mail.summary(&key).map(|s| s.facts.subject.clone());
        let target = FollowTarget::Conversation(key);
        let command = match at {
            Some(until_ms) => Command::FollowUp { target, until_ms },
            None => Command::Unfollow(target),
        };
        if self.submit(command, Pending::FollowUp).is_none() {
            return;
        }
        let words = match at {
            Some(at) => crate::words::followup_waiting(&self.mail.clock().when(at)),
            None => crate::words::FOLLOWUP_OFF.to_owned(),
        };
        // Shown once the engine answers: never confirm what it didn't keep.
        self.followup_notice = Some((words, subject));
    }

    /// A message went with a reminder chosen for it: the engine waits for it to be sent, then
    /// for a reply. Sent later, the reminder moves on by as much.
    pub(super) fn send_followup(&mut self, draft: &crate::compose::Draft, later: Option<i64>) {
        let Some((id, at)) = self.composer.followup.take() else { return };
        if id != draft.id {
            return;
        }
        let now = crate::compose::now_ms();
        let until_ms = at + later.map_or(0, |l| (l - now).max(0));
        let target = FollowTarget::Draft { account: draft.account.clone(), id };
        let _asked = self.submit(Command::FollowUp { target, until_ms }, Pending::FollowUp);
    }

    /// The engine's follow-ups, for the reader's line (one ask at a time).
    pub(super) fn ask_followups(&mut self) {
        if self.pending.values().any(|p| matches!(p, Pending::FollowUps)) {
            return;
        }
        let _asked = self.submit(Command::FollowUps(None), Pending::FollowUps);
    }

    pub(super) fn followup_answer(&mut self, p: Pending, result: Result<Answer, Fault>) {
        match (p, result) {
            (Pending::FollowUps, Ok(Answer::FollowUps(all))) => self.mail.set_followups(all),
            (Pending::FollowUp, Ok(_)) => {
                if let Some((words, subject)) = self.followup_notice.take() {
                    let now = self.mail.last_now();
                    let fx = self.mail.compose_notice(NoticeKind::Info, words, subject, UndoRef::None, crate::mail::NOTICE_SECS, now);
                    self.run(fx, None);
                }
                self.ask_followups();
            }
            (Pending::FollowUp, Err(_)) => {
                self.followup_notice = None;
                let now = self.mail.last_now();
                let fx = self.mail.compose_notice(NoticeKind::Failed, crate::words::FOLLOWUP_FAILED.to_owned(), None, UndoRef::None, crate::mail::NOTICE_SECS, now);
                self.run(fx, None);
                self.ask_followups();
            }
            _ => {}
        }
    }
}
