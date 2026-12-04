//! Embedded on-device backend. The handle neither opens files nor waits for the worker.
mod api;
mod knowing;
mod list;
mod log;
pub mod mesh;
pub use log::{LogLine, mirror_to_stderr, mirrored, recent_log};
mod read;
mod worker;
mod impostor;
pub use api::*;
/// The test-only environment readers (inbox-source), for the app.
pub use inbox_source::{lab_var, lab_var_os};
pub use inbox_store::image_cache;
pub use inbox_store::private_folder;
pub use source_gmail::oauth::client_callback;
#[cfg(target_os = "linux")]
pub use source_imap::secrets::{enable_file_credentials, has_secret_service};
/// Whether this build has the test mode (the `lab` feature): test profiles, loopback servers,
/// file credentials and the INBOX_TEST_* switches. The release is built without it.
pub const LAB: bool = cfg!(feature = "lab");
/// Round 11: what this process may do with the credential store, and the calls it made.
pub use source_imap::secrets::{Policy as CredentialPolicy, calls as credential_calls, list_items as keychain_items, TAG_PREFIX as KEYCHAIN_TAG_PREFIX, policy as credential_policy, reason as credential_reason, set_policy as set_credential_policy, signed_release_helper, without_prompts};
#[cfg(all(target_os = "macos", not(debug_assertions), not(feature = "lab")))]
pub use source_imap::secrets::{MailItemAccess, signed_transition_helper, transition_mail_item};
/// Remove one item of this app's service (round 11: keychain-orphans --remove), governed and
/// counted as every credential-store call.
pub fn remove_keychain_item(account: &str) -> Result<(), &'static str> {
    source_imap::secrets::without_prompts(|| source_imap::secrets::open(std::path::Path::new("/"), account, "", false, false).and_then(|v| v.remove())).map_err(|e| source_imap::secrets::reason(&*e))
}
use std::{
    collections::BTreeSet,
    sync::{Arc, mpsc},
    thread,
};
use tokio::sync::{broadcast, mpsc as tm, watch};
pub type OutgoingSubscription = broadcast::Receiver<OutgoingChange>;
pub type SendCheckSubscription = broadcast::Receiver<CheckProgress>;
pub type TransferSubscription = broadcast::Receiver<TransferProgress>;
pub type SignInSubscription = broadcast::Receiver<SignInProgress>;
pub type DraftSubscription = broadcast::Receiver<DraftChange>;
pub type RepairSubscription = broadcast::Receiver<RepairProgress>;
pub use tokio::sync::broadcast::error::TryRecvError as SubscriptionError;
pub const NOTICE_CAPACITY: usize = 128;
pub struct Engine {
    tx: tm::Sender<(u64, Command, Asker, Option<RequestKey>)>,
    reads_ui: mpsc::SyncSender<read::Request>,
    reads_bg: mpsc::SyncSender<read::Request>,
    read_flags: Arc<read::ReadFlags>,
    rx: mpsc::Receiver<Event>,
    notices: broadcast::Receiver<Notice>,
    checks: broadcast::Sender<CheckProgress>,
    outgoing: broadcast::Sender<OutgoingChange>,
    transfers: broadcast::Sender<TransferProgress>,
    sign_in: broadcast::Sender<SignInProgress>,
    drafts: broadcast::Sender<DraftChange>,
    repairs: broadcast::Sender<RepairProgress>,
    /// The repair under way (round 11): a subscriber that comes after it began still hears it.
    repair_now: Arc<std::sync::Mutex<Option<RepairProgress>>>,
    stop: watch::Sender<bool>,
    join: Option<thread::JoinHandle<()>>,
    pending: BTreeSet<u64>,
    serial: u64,
    wake_pending: Arc<std::sync::atomic::AtomicBool>,
    mesh: mesh::MeshHandle,
    ending: bool,
    stopped: bool,
}
impl Engine {
    /// Returns immediately; Ready or StartupFailed reports profile opening and exclusive ownership.
    pub fn start(options: Options, wake: impl Fn() + Send + Sync + 'static) -> Result<Self, Fault> {
        let (tx, commands) = tm::channel(MAX_REQUESTS);
        let (ev, rx) = mpsc::channel();
        let (reads_ui, read_ui_rx) = mpsc::sync_channel(MAX_REQUESTS);
        let (reads_bg, read_bg_rx) = mpsc::sync_channel(MAX_REQUESTS);
        let read_pipe = ((reads_ui.clone(), read_ui_rx), (reads_bg.clone(), read_bg_rx));
        let (notes, notices) = broadcast::channel(NOTICE_CAPACITY);
        let (checks, _) = broadcast::channel(NOTICE_CAPACITY);
        let ck = checks.clone();
        let (outgoing, _) = broadcast::channel(NOTICE_CAPACITY);
        let out_tx = outgoing.clone();
        let (transfers, _) = broadcast::channel(NOTICE_CAPACITY * 4);
        let tr_tx = transfers.clone();
        let (sign_in, _) = broadcast::channel(NOTICE_CAPACITY);
        let si_tx = sign_in.clone();
        let (drafts, _) = broadcast::channel(NOTICE_CAPACITY * 4);
        let dr_tx = drafts.clone();
        let (repairs, _) = broadcast::channel(16);
        let repair_now = Arc::new(std::sync::Mutex::new(None));
        let rp_tx = RepairSignal { tx: repairs.clone(), now: repair_now.clone() };
        let (stop, closing) = watch::channel(false);
        let wake_pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // With no peers nothing asks, and the worker listens to nobody.
        let (asking, asks) = tm::channel(mesh::ASKS);
        let told = Arc::new(mesh::Told::default());
        let read_flags = Arc::new(read::ReadFlags::default());
        let worker_flags = read_flags.clone();
        let handle = mesh::MeshHandle::new(options.peers.is_some().then_some(asking), told.clone());
        let edge = wake_pending.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if !edge.swap(true, std::sync::atomic::Ordering::AcqRel) {
                wake();
            }
        });
        let join = thread::Builder::new()
            .name("inbox-owner".into())
            .spawn(move || {
                if let Err(f) = worker::run(
                    options,
                    commands,
                    closing,
                    ev.clone(),
                    notes,
                    wake.clone(),
                    read_pipe,
                    out_tx,
                    ck,
                    tr_tx,
                    si_tx,
                    dr_tx,
                    rp_tx,
                    asks,
                    told,
                    worker_flags,
                )
                    && ev.send(Event::StartupFailed(f)).is_ok() {
                        wake();
                    }
                if ev.send(Event::Stopped).is_ok() {
                    wake();
                }
            })
            .map_err(|_| Fault::Closed)?;
        Ok(Self {
            tx,
            reads_ui,
            reads_bg,
            read_flags,
            rx,
            notices,
            outgoing,
            checks,
            transfers,
            sign_in,
            drafts,
            repairs,
            repair_now,
            stop,
            join: Some(join),
            pending: BTreeSet::new(),
            serial: 0,
            wake_pending,
            mesh: handle,
            ending: false,
            stopped: false,
        })
    }
    /// Subscribe before RunSendCheck and match progress by request ID.
    pub fn subscribe_send_checks(&self) -> SendCheckSubscription {
        self.checks.subscribe()
    }
    /// Subscribe before Attachment / SaveAttachment and match progress by request ID.
    pub fn subscribe_transfers(&self) -> TransferSubscription {
        self.transfers.subscribe()
    }
    /// Subscribe before Add / AuthorizeGoogleModify (Google) and match by request ID: Finishing
    /// once the browser has come back and the code is being exchanged.
    pub fn subscribe_sign_in(&self) -> SignInSubscription {
        self.sign_in.subscribe()
    }
    /// Repairs of the mail store: Repairing, then Repaired or Refused. Subscribe right after
    /// start; a repair finished before that shows as DirectoryPage.repaired (or StartupFailed
    /// with start_failure).
    pub fn subscribe_repair(&self) -> RepairSubscription {
        let rx = self.repairs.subscribe();
        // Round 11: a repair that began before this subscription (a start that met damage
        // reports it at once, often before the app subscribes) is said again, so the new
        // subscriber sees it (the first list waited 5.1 s with no "Repairing" shown).
        let now = self.repair_now.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(p) = now {
            let _resent = self.repairs.send(p);
        }
        rx
    }
    /// Drafts saved to the account: each change of a draft's DraftServer, by draft ID.
    pub fn subscribe_drafts(&self) -> DraftSubscription {
        self.drafts.subscribe()
    }
    /// Subscribe before ListOutgoing. On lag re-list; no polling or extra writer.
    pub fn subscribe_outgoing(&self) -> OutgoingSubscription {
        self.outgoing.subscribe()
    }
    pub fn submit(&mut self, c: Command) -> Result<u64, Fault> {
        self.submit_from(c, Asker::ThisComputer)
    }
    /// submit, saying who asks.
    pub fn submit_from(&mut self, c: Command, asker: Asker) -> Result<u64, Fault> {
        self.submit_keyed(c, asker, None)
    }
    /// submit_from, with the client's key for it: asked again with the same one, it is answered and
    /// not done again. A read needs none.
    pub fn submit_keyed(&mut self, c: Command, asker: Asker, key: Option<RequestKey>) -> Result<u64, Fault> {
        if self.ending || *self.stop.borrow() {
            return Err(Fault::Closed);
        }
        if self.pending.len() >= MAX_REQUESTS {
            return Err(Fault::Full);
        }
        self.serial += 1;
        let id = self.serial;
        let ui_read = c.is_ui_read();
        let bg_read = !ui_read
            && (c.is_read()
                || (matches!(c, Command::FollowUps(_))
                    && !self.read_flags.has_followups.load(std::sync::atomic::Ordering::Acquire))
                || (matches!(c, Command::NewMail { for_notification: true, .. })
                    && !self.read_flags.has_arrival_gates.load(std::sync::atomic::Ordering::Acquire)));
        if ui_read {
            self.reads_ui.try_send(Some((id, c))).map_err(|e| match e {
                mpsc::TrySendError::Full(_) => Fault::Full,
                _ => Fault::Closed,
            })?;
        } else if bg_read {
            self.reads_bg.try_send(Some((id, c))).map_err(|e| match e {
                mpsc::TrySendError::Full(_) => Fault::Full,
                _ => Fault::Closed,
            })?;
        } else {
            self.tx.try_send((id, c, asker, key)).map_err(|e| match e {
                tm::error::TrySendError::Full(_) => Fault::Full,
                _ => Fault::Closed,
            })?;
        }
        self.pending.insert(id);
        Ok(id)
    }
    /// Nonblocking. Results have priority and cannot be lost to notification overflow.
    pub fn try_event(&mut self) -> Option<Event> {
        // Rearm before inspecting the queues: a racing publish is either drained or wakes us.
        self.wake_pending
            .store(false, std::sync::atomic::Ordering::Release);
        if !self.ending {
            match self.rx.try_recv() {
                Ok(Event::Stopped) | Err(mpsc::TryRecvError::Disconnected) => self.ending = true,
                Ok(e) => {
                    if let Event::Reply { id, .. } = &e {
                        self.pending.remove(id);
                    }
                    return Some(e);
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.ending {
            if let Some(id) = self.pending.pop_first() {
                return Some(Event::Reply {
                    id,
                    result: Err(Fault::Closed),
                });
            }
            if !self.stopped {
                self.stopped = true;
                return Some(Event::Stopped);
            }
            return None;
        }
        match self.notices.try_recv() {
            Ok(n) => Some(Event::Notice(n)),
            Err(broadcast::error::TryRecvError::Lagged(n)) => {
                let missed = n + self.notices.len() as u64;
                self.notices = self.notices.resubscribe();
                Some(Event::RefreshRequired { missed })
            }
            _ => None,
        }
    }
    /// What the server's mesh routes ask; answers Invalid in an engine with no peers.
    pub fn mesh(&self) -> mesh::MeshHandle {
        self.mesh.clone()
    }
    /// Signal only. Stopped means all network tasks finished/canceled and the profile lock was released.
    pub fn shutdown(&self) {
        self.stop.send_replace(true);
    }
    /// For a host's quit path (AppKit's applicationWillTerminate, a window-close handler that
    /// ends the process): signal shutdown and wait up to `limit` for the owner to stop network
    /// work, checkpoint the database and release the profile. True when it stopped in time.
    /// Replies still queued are dropped. Blocks the calling thread, so call it only when the
    /// process is about to exit.
    pub fn stop_within(&mut self, limit: std::time::Duration) -> bool {
        self.shutdown();
        if self.stopped || self.ending {
            return self.join.as_ref().is_none_or(|t| t.is_finished());
        }
        let end = std::time::Instant::now() + limit;
        loop {
            match self.rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
                Ok(Event::Stopped) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.ending = true;
                    if let Some(t) = self.join.take() {
                        let _result = t.join();
                    }
                    return true;
                }
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => return false,
            }
        }
    }
    /// Blocking join for CLI hosts, never for a Rune callback.
    pub fn join(mut self) {
        self.shutdown();
        if let Some(t) = self.join.take() {
            let _result = t.join();
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}
/// Where repair progress goes (round 11): the broadcast, and the repair under way kept for a
/// subscriber that comes later (cleared when it ends; a finished repair is in
/// DirectoryPage.repaired).
#[derive(Clone)]
pub(crate) struct RepairSignal {
    tx: broadcast::Sender<RepairProgress>,
    now: Arc<std::sync::Mutex<Option<RepairProgress>>>,
}
impl RepairSignal {
    pub(crate) fn send(&self, p: RepairProgress) -> Result<usize, broadcast::error::SendError<RepairProgress>> {
        *self.now.lock().unwrap_or_else(|e| e.into_inner()) = matches!(p, RepairProgress::Repairing).then(|| p.clone());
        self.tx.send(p)
    }
}
