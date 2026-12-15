//! Invitations (round 12; docs/engine.md "Round 12: invitations"): a message's calendar parts
//! read from its original bytes (nothing marked read), parsed by inbox_mail::invite, and the
//! person's answer sent to the organiser as an iMIP REPLY through the normal send. Round 13: the
//! answer is kept (what, when, the sequence it answered: InvitationFacts.answer), the REPLY is
//! threaded with the invitation, and a new answer replaces one still held.
use super::*;
use inbox_mail::invite;

/// An invitation message read: its invitations, and its Message-ID and References.
pub(super) type Read = (Vec<invite::Invitation>, (Option<String>, Vec<String>));
/// The REPLY's PRODID.
const PRODID: &str = "-//Anomaly//Inbox//EN";

/// One invitation, with its start and end in the person's local time, and the person's answer
/// to it as kept (round 13).
fn facts(i: invite::Invitation, kept: Option<inbox_store::identity::InviteAnswer>) -> InvitationFacts {
    let local = |w: &invite::When| invite::local(w, inbox_core::LocalClock::system(w.utc_ms).offset_s);
    let answer = kept.map(|k| {
        // A later version of the invitation (a higher SEQUENCE): the answer stands when only
        // its words changed; a new time or place wants a new answer.
        let mut changed = vec![];
        if i.sequence > k.sequence {
            if i.start.as_ref().map(|w| w.utc_ms) != k.start_ms || i.end.as_ref().map(|w| w.utc_ms) != k.end_ms {
                changed.push("time");
            }
            if i.location.trim() != k.location.trim() {
                changed.push("place");
            }
        }
        KeptAnswer { stands: changed.is_empty(), changed, answer: partstat(&k.answer), at_ms: k.at_ms, sequence: k.sequence, held: k.held }
    });
    InvitationFacts { local_start: i.start.as_ref().map(local), local_end: i.end.as_ref().map(local), invitation: i, answer }
}
fn partstat(v: &str) -> invite::Partstat {
    match v {
        "ACCEPTED" => invite::Partstat::Accepted,
        "TENTATIVE" => invite::Partstat::Tentative,
        "DECLINED" => invite::Partstat::Declined,
        other => invite::Partstat::Other(other.into()),
    }
}
/// The key an answer is kept under: the event's UID, and the instance (RECURRENCE-ID) or "".
fn instance(i: &invite::Invitation) -> String {
    i.recurrence_id.as_ref().map(|w| w.utc_ms.to_string()).unwrap_or_default()
}
/// The invitation message's own Message-ID and References, from its original bytes (an
/// invitation's headers often aren't kept), for the REPLY's threading.
fn thread_ids(raw: &[u8]) -> (Option<String>, Vec<String>) {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").or_else(|| raw.windows(2).position(|w| w == b"\n\n")).unwrap_or(raw.len().min(64 * 1024));
    let head = String::from_utf8_lossy(&raw[..end]).replace("\r\n", "\n").replace("\n ", " ").replace("\n\t", " ");
    let field = |name: &str| head.lines().find(|l| l.len() > name.len() && l.is_char_boundary(name.len()) && l[..name.len()].eq_ignore_ascii_case(name) && l[name.len()..].starts_with(':')).map(|l| l[name.len() + 1..].trim().to_owned());
    let ids = |v: &str| v.split('<').filter_map(|p| p.split_once('>').map(|(id, _)| id.trim().to_owned())).filter(|id| id.contains('@') && !id.contains(char::is_whitespace) && id.len() <= 512).collect::<Vec<_>>();
    let mid = field("Message-ID").and_then(|v| ids(&v).into_iter().next());
    let mut refs = field("References").map(|v| ids(&v)).unwrap_or_default();
    refs.truncate(32);
    (mid, refs)
}
impl Worker {
    /// Invitation (answer None) or RespondInvitation (answer Some): the message's original bytes
    /// first, from the provider.
    pub(super) fn invitation(&mut self, id: u64, key: Key, message: String, answer: Option<(String, invite::Partstat)>) -> Result<()> {
        self.store.entry_conversation(&key.account, &message)?.ok_or(Fault::Stale)?;
        let remote = self.remote(&key.account)?;
        let dir = self.dir.clone();
        self.jobs.spawn(async move {
            let result = async {
                let (src, _, _) = remote.open_source(&dir, false).await?;
                let raw = src.raw_message(&message, 4 << 20).await?;
                let mut list = vec![];
                for part in source_imap::calendar_parts(&raw) {
                    if let Ok(v) = invite::parse(&part) {
                        list.extend(v);
                    }
                }
                Ok::<_, Fault>((list, thread_ids(&raw)))
            }
            .await;
            Done::Invitations { id, key, message, answer, result }
        });
        Ok(())
    }
    pub(super) fn finish_invitations(&mut self, id: u64, key: Key, message: String, answer: Option<(String, invite::Partstat)>, result: Result<Read>) {
        if let Ok((list, _)) = &result {
            // A failed cache write must not break viewing or answering the invitation.
            crate::log::ok_or_note("agenda: recording invitation", self.store.remember_events(&key.account, &message, "", list));
        }
        let r = result.and_then(|(list, ids)| match answer {
            None => list.into_iter().map(|i| { let kept = self.store.invite_answer(&key.account, &i.uid, &instance(&i))?; Ok(facts(i, kept)) }).collect::<Result<Vec<_>>>().map(Answer::Invitations),
            Some((uid, part)) => self.answer_invitation(&key, &list, ids, &uid, part),
        });
        self.reply(id, r);
    }
    /// The REPLY, to the organiser from the address the invitation names (one of the account's),
    /// with a line of text and the REPLY as text/calendar; method=REPLY, threaded with the
    /// invitation (round 13: In-Reply-To and References, and on Gmail its thread), then the
    /// normal send (hold, undo, the send gate, the outbox). A reply of an earlier answer still
    /// held is taken back first (round 13: one reply goes, the last).
    fn answer_invitation(&mut self, key: &Key, list: &[invite::Invitation], ids: (Option<String>, Vec<String>), uid: &str, part: invite::Partstat) -> Result<Answer> {
        let inv = list.iter().find(|i| i.uid == uid).ok_or(Fault::Stale)?;
        let own = self.store.own_addresses(&key.account)?;
        let me = inv
            .attendees
            .iter()
            .find(|a| own.iter().any(|o| o.eq_ignore_ascii_case(&a.address)))
            .ok_or(Fault::Provider(s::ProviderFailure::local(s::FailureKind::Permission, "notInvited")))?;
        let organizer = inv.organizer.as_ref().map(|o| o.address.clone()).filter(|a| a.contains('@')).ok_or(Fault::Invalid)?;
        let (word, says, kept) = match part {
            invite::Partstat::Accepted => ("Accepted", "has accepted", "ACCEPTED"),
            invite::Partstat::Tentative => ("Maybe", "might attend", "TENTATIVE"),
            invite::Partstat::Declined => ("Declined", "has declined", "DECLINED"),
            _ => return Err(Fault::Invalid),
        };
        let rid = instance(inv);
        if let Some(prev) = self.store.invite_answer(&key.account, uid, &rid)?.and_then(|k| k.held)
            && self.store.discard_held_send(prev)?
        {
            crate::log::note("invitation", format!("an earlier answer still held was replaced (send {prev})"));
        }
        let ics = invite::reply(inv, &me.address, part, submission::now(), PRODID).map_err(|_| Fault::Invalid)?;
        let mut d = inbox_mail::make_draft(&key.account, &own, inbox_mail::Mode::New, None).ok_or(Fault::Invalid)?;
        let from = self.store.select_from(&key.account, Some(&me.address), &[]).or_else(|_| self.store.select_from(&key.account, None, &[]))?;
        d.from = Some(from.address);
        d.fields.to = vec![organizer];
        d.fields.subject = format!("{word}: {}", inv.summary).chars().take(900).collect();
        let who = if me.name.trim().is_empty() { me.address.clone() } else { me.name.clone() };
        d.fields.body = format!("{who} {says}.\n");
        // Round 13: in the invitation's conversation (its thread on Gmail).
        let (mid, mut refs) = ids;
        if let Some(m) = mid {
            if !refs.contains(&m) {
                refs.push(m.clone());
            }
            d.parent_id = Some(m);
            d.refs = refs;
        }
        d.thread = Some(key.id.clone());
        self.store.save_new_draft(&d)?;
        let t = inbox_store::blobs::take(&self.dir, ics.as_bytes(), Some(ics.len() as u64), super::outfiles::sha())?;
        let mut att = super::outfiles::row("reply.ics", "text/calendar; method=REPLY; charset=UTF-8".into(), t.blob, t.size, inbox_mail::AttachState::Ready, None);
        att.sha256 = t.sha256;
        let d = self.store.add_attachment(&d.id, att)?;
        let o = self.freeze_submission(&d, None, None)?;
        self.store.set_invite_answer(&key.account, uid, &rid, &inbox_store::identity::InviteAnswer {
            answer: kept.into(),
            at_ms: submission::now(),
            sequence: inv.sequence,
            start_ms: inv.start.as_ref().map(|w| w.utc_ms),
            end_ms: inv.end.as_ref().map(|w| w.utc_ms),
            location: inv.location.clone(),
            held: Some(o.id),
        })?;
        self.changed(vec![key.account.clone()], vec![], true, false, false, false)?;
        Ok(Answer::Submission(self.explained(o)))
    }
}
