//! Explicit CLI diagnostics run the same bounded flow on the existing exclusive writer.
use super::*;
async fn step(send: &mpsc::Sender<Push>, make: impl Fn() -> Command) -> Result<Answer> {
    let end = tokio::time::Instant::now() + Duration::from_secs(120);
    loop {
        let (tx, rx) = oneshot::channel();
        send.send(Push::CheckStep {
            command: make(),
            reply: tx,
        })
        .await
        .map_err(|_| Fault::Closed)?;
        match tokio::time::timeout_at(end, rx)
            .await
            .map_err(|_| Fault::Offline)?
            .map_err(|_| Fault::Closed)?
        {
            Err(Fault::Full) if tokio::time::Instant::now() < end => {
                tokio::time::sleep(Duration::from_millis(150)).await
            }
            other => return other,
        }
    }
}
pub(super) async fn run(
    id: u64,
    from: String,
    to: String,
    reply: bool,
    send: mpsc::Sender<Push>,
    progress: broadcast::Sender<CheckProgress>,
    wake: Wake,
) -> Result<Answer> {
    let phase = |op, state: &str| {
        if progress
            .send(CheckProgress {
                request: id,
                action_id: op,
                state: state.into(),
            })
            .is_ok()
        {
            wake()
        }
    };
    phase(None, "starting");
    let Answer::Submission(mut s) = step(&send, || Command::BeginSendCheck {
        from: from.clone(),
        to: to.clone(),
        reply,
    })
    .await?
    else {
        return Err(Fault::Invalid);
    };
    let op = s.id;
    phase(Some(op), "held");
    tokio::time::sleep(Duration::from_millis(
        (s.due_ms - submission::now()).max(0) as u64 + 1,
    ))
    .await;
    for _ in 0..4 {
        if s.state == "accepted" && !matches!(s.filing.as_str(), "deciding" | "pending" | "uncertain") {
            break;
        }
        if !matches!(
            s.state.as_str(),
            "held" | "uncertain" | "unconfirmed" | "accepted" | "submitting"
        ) {
            return Err(Fault::ServerRefused);
        }
        let Answer::Submission(next) = step(&send, || Command::DriveOutgoing(op)).await? else {
            return Err(Fault::Invalid);
        };
        if next.state == "unconfirmed" {
            return Err(Fault::Provider(s::ProviderFailure::local(s::FailureKind::Unavailable, "deliveryNotConfirmed")));
        }
        s = next;
        phase(Some(op), &s.state);
    }
    if s.state != "accepted" {
        return Err(Fault::ServerRefused);
    }
    phase(Some(op), "syncing");
    for a in [&from, &to] {
        step(&send, || Command::SyncPages { account: a.clone(), max_pages: 1 }).await?;
        if from == to { break; }
    }
    phase(Some(op), "checking");
    for wait in [0, 1, 2, 4, 8, 15] {
        if wait > 0 {
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
        let result = step(&send, || Command::ConfirmSendCheck(op)).await?;
        if matches!(
            result,
            Answer::SendCheck {
                sent: true,
                inbox: true,
                threads: true
            }
        ) {
            phase(Some(op), "confirmed");
            return Ok(result);
        }
    }
    Err(Fault::Provider(s::ProviderFailure::local(
        s::FailureKind::Unavailable,
        "deliveryNotConfirmed",
    )))
}
impl Worker {
    /// Round 12: what a check sends is never left behind: at every start a check's message
    /// still held (the app quit inside its hold) is canceled, never sent later; and the test
    /// messages of checks that ended (the send check's own, and the delivery and identity
    /// checks') are moved to Trash in each account that can be written: exactly their copies
    /// (the sender's by the ID the provider answered, received ones by Message-ID, the
    /// provider's own included, each carrying the check's marker), never anything else.
    pub(super) fn tidy_checks(&mut self) -> Result<()> {
        // A copy of a profile is read, never tidied (what it shows stays as it was taken).
        if crate::api::PROFILE_COPY.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
            return Ok(());
        }
        let canceled = self.store.cancel_held_checks()?;
        if canceled > 0 {
            crate::log::note("check messages", format!("{canceled} held check message(s) canceled at start"));
        }
        let now = submission::now();
        let mut touched = vec![];
        for (a, entries) in self.store.check_copies()? {
            if self.require_mail_writes(&a).is_err() {
                continue;
            }
            let mut n = 0;
            for e in &entries {
                if let Some(conv) = self.store.entry_conversation(&a, e)? {
                    // One account's refusal (no Trash known) doesn't stop the others.
                    match self.store.queue_mail(&a, &conv, std::slice::from_ref(e), &MailAction::Trash, now) {
                        Ok(_) => n += 1,
                        Err(err) if err.already_in_trash() => {}
                        Err(err) => crate::log::note("check message kept", format!("{a}: {err}")),
                    }
                }
            }
            if n > 0 {
                self.schedule_mail(&a)?;
                touched.push(a);
            }
        }
        if !touched.is_empty() {
            self.changed(touched, vec![], true, true, true, false)?;
        }
        Ok(())
    }
}
