//! This engine among a person's others: the servers it is given (Options::peers) and what they ask of
//! it (MeshHandle). With no peers it is as if there were none.
use crate::Fault;
use inbox_api::mesh::MeshView;
pub use inbox_api::mesh::{Role, ServerKind};
pub use inbox_store::repl::{self, HandedJob, Page, RelayAck, RelayedSend};
use std::{
    collections::BTreeMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};

/// The other servers, however they are reached.
pub trait Peers: Send + Sync + 'static {
    /// The authenticated identity of this server.
    fn me(&self) -> String;
    fn roster(&self) -> Vec<PeerSeen>;
    /// Resume a seed immediately; on the tail, wait up to `wait` for a change past `after`.
    fn changes<'a>(
        &'a self,
        peer: &'a str,
        a: &'a str,
        after: u64,
        seed: Option<String>,
        wait: Duration,
    ) -> PeerCall<'a, Page>;
    /// From its cache; a message the person opened (`opened`) may make the lead fetch it.
    fn body<'a>(
        &'a self,
        peer: &'a str,
        a: &'a str,
        entry: &'a str,
        part: &'a str,
        opened: bool,
    ) -> PeerCall<'a, Vec<u8>>;
    /// The ids it has now.
    fn hand<'a>(
        &'a self,
        peer: &'a str,
        a: &'a str,
        jobs: Vec<HandedJob>,
    ) -> PeerCall<'a, Vec<i64>>;
    fn relay<'a>(&'a self, peer: &'a str, send: RelayedSend) -> PeerCall<'a, RelayAck>;
    /// Told to every peer.
    fn claim(&self, claim: Claim);
    /// The person's choice for an account, from the list.
    fn preferred(&self, a: &str) -> Option<String>;
}
pub type PeerCall<'a, T> = Pin<Box<dyn Future<Output = Result<T, PeerError>> + Send + 'a>>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerError {
    Unreachable,
    Refused,
    NotLead { lead: Option<String>, term: u64 },
    Behind,
    Invalid,
}
/// A member of the list, as it was last heard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerSeen {
    pub server: String,
    pub kind: ServerKind,
    pub reachable: bool,
    /// UTC ms, and how long ago on a clock that doesn't jump (None: not since this engine started).
    pub heard_ms: i64,
    pub heard_ago: Option<Duration>,
    pub claims: Vec<Claim>,
}
/// What a server says of itself for an account.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Claim {
    pub account: String,
    pub server: String,
    pub term: u64,
    pub role: Role,
    pub signed_in: bool,
    pub seq: u64,
    pub caught_up: bool,
    /// It is leaving (sleep, quit, update) and has stopped asking the provider: a signed-in server
    /// that has applied `final_seq` leads at once.
    #[serde(default)]
    pub release: bool,
    /// With `release`: its feed's last seq in this term.
    #[serde(default)]
    pub final_seq: Option<u64>,
    /// It could lead the account: signed in, it has reached the provider since its last start or
    /// wake, and it has applied the feed to its head (or the mail it has is its own). Only those that
    /// could are placed against each other.
    #[serde(default)]
    pub ready: bool,
}
/// What the other servers ask, for the worker.
pub(crate) enum Ask {
    Page {
        a: String,
        after: u64,
        seed: Option<String>,
        wait: Duration,
        max_bytes: usize,
        answer: oneshot::Sender<Result<Page, Fault>>,
    },
    Body {
        a: String,
        entry: String,
        part: String,
        opened: bool,
        answer: oneshot::Sender<Result<Vec<u8>, Fault>>,
    },
    Jobs {
        origin: String,
        a: String,
        jobs: Vec<HandedJob>,
        answer: oneshot::Sender<Result<Vec<i64>, Fault>>,
    },
    Send {
        origin: String,
        send: Box<RelayedSend>,
        answer: oneshot::Sender<Result<RelayAck, Fault>>,
    },
    /// A claim was heard (Told has it), or the list changed.
    Heard,
    /// The computer is about to sleep, or the service to stop: the accounts let go of.
    Leave(oneshot::Sender<Result<Vec<Claim>, Fault>>),
    /// It didn't, or has come back.
    Back,
    /// The others' list knows this server as a later one than its profile does.
    Restored,
    /// The service has told the others: the Mac may sleep.
    MaySleep,
    /// The service is joining this server to another's list.
    Joining,
}
/// What the handle and the worker both have.
#[derive(Default)]
pub(crate) struct Told {
    /// The newest claims, by (account, server), and when they were heard.
    pub(crate) heard: Mutex<BTreeMap<(String, String), (Claim, Instant)>>,
    /// This engine's own, and how its accounts stand.
    pub(crate) own: Mutex<Vec<Claim>>,
    pub(crate) view: Mutex<MeshView>,
    /// Which mailbox each account is (MeshHandle::mailboxes).
    pub(crate) mailboxes: Mutex<BTreeMap<String, String>>,
    /// How many times the system said it is about to sleep.
    pub(crate) sleeps: Sleeps,
}
pub(crate) struct Sleeps(pub(crate) tokio::sync::watch::Sender<u64>);
impl Default for Sleeps {
    fn default() -> Self {
        Self(tokio::sync::watch::channel(0).0)
    }
}
/// Why a server leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Sleep,
    Stop,
}
/// What the server's mesh routes ask of the engine. Cheap to clone.
#[derive(Clone)]
pub struct MeshHandle {
    /// None: an engine with no peers, which answers Invalid.
    asks: Option<mpsc::Sender<Ask>>,
    told: Arc<Told>,
}
/// Asks the worker takes before it must catch up.
pub(crate) const ASKS: usize = 64;
impl MeshHandle {
    pub(crate) fn new(asks: Option<mpsc::Sender<Ask>>, told: Arc<Told>) -> Self {
        Self { asks, told }
    }
    async fn ask<T>(
        &self,
        make: impl FnOnce(oneshot::Sender<Result<T, Fault>>) -> Ask,
    ) -> Result<T, Fault> {
        let (answer, heard) = oneshot::channel();
        let asks = self.asks.as_ref().ok_or(Fault::Invalid)?;
        asks.send(make(answer)).await.map_err(|_| Fault::Closed)?;
        heard.await.unwrap_or(Err(Fault::Closed))
    }
    /// Stale: this server doesn't lead the account (view() says who does, and in which term), or the
    /// place asked for isn't one of its feed's.
    pub async fn page(
        &self,
        a: &str,
        after: u64,
        seed: Option<String>,
        wait: Duration,
        max_bytes: usize,
    ) -> Result<Page, Fault> {
        self.ask(|answer| Ask::Page {
            a: a.into(),
            after,
            seed,
            wait,
            max_bytes,
            answer,
        })
        .await
    }
    pub async fn body(
        &self,
        a: &str,
        entry: &str,
        part: &str,
        opened: bool,
    ) -> Result<Vec<u8>, Fault> {
        self.ask(|answer| Ask::Body {
            a: a.into(),
            entry: entry.into(),
            part: part.into(),
            opened,
            answer,
        })
        .await
    }
    pub async fn accept_jobs(
        &self,
        origin: &str,
        a: &str,
        jobs: Vec<HandedJob>,
    ) -> Result<Vec<i64>, Fault> {
        self.ask(|answer| Ask::Jobs {
            origin: origin.into(),
            a: a.into(),
            jobs,
            answer,
        })
        .await
    }
    pub async fn accept_send(&self, origin: &str, send: RelayedSend) -> Result<RelayAck, Fault> {
        self.ask(|answer| Ask::Send {
            origin: origin.into(),
            send: Box::new(send),
            answer,
        })
        .await
    }
    /// A peer's claim came. It is kept, and the worker looks.
    pub fn heard(&self, claim: Claim) {
        let Some(asks) = &self.asks else { return };
        self.told
            .heard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                (claim.account.clone(), claim.server.clone()),
                (claim, Instant::now()),
            );
        // Full: it is looking already.
        let _looking = asks.try_send(Ask::Heard);
    }
    /// The list of servers changed, or which of them is reached: the worker looks now rather than at
    /// its next turn.
    pub fn changed(&self) {
        if let Some(asks) = &self.asks {
            let _looking = asks.try_send(Ask::Heard);
        }
    }
    /// Before a sleep, a quit, an update or a stop. The engine asks no provider for anything more and
    /// waits for the changes and sends under way (3 s; then they are cut off, and settled by this
    /// server when it is back); answers the last claim of each account it led, `release` with the
    /// feed's `final_seq`. It has told Peers::claim of them too. Pages of that last term are given for
    /// as long as it runs. Empty: it led none. Asked again it answers the same.
    pub async fn leaving(&self, why: Why) -> Vec<Claim> {
        crate::log::note("mesh", format!("leaving ({why:?})"));
        tokio::time::timeout(Duration::from_secs(5), self.ask(Ask::Leave))
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default()
    }
    /// The system's sleep notices (macOS: the network-path helper's, once there is another server;
    /// none elsewhere): the value changes as the Mac is about to sleep. The engine is leaving by then
    /// (what leaving() does); the service tells the others (leaving(Why::Sleep) answers the claims at
    /// once if it is done) and says may_sleep(). The Mac goes on when the engine has let go and the
    /// service has said so, or 2.5 s after the notice, whichever is first; the helper lets it after
    /// 3 s whatever is said. A receiver taken after a notice hears only the next.
    pub fn sleeps(&self) -> tokio::sync::watch::Receiver<u64> {
        self.told.sleeps.0.subscribe()
    }
    pub fn may_sleep(&self) {
        if let Some(asks) = &self.asks {
            let _looking = asks.try_send(Ask::MaySleep);
        }
    }
    /// Which mailbox each account here is: "google:<address>" (as Google tells addresses apart), or
    /// "imap:<host>:<port>:<user>". For the check of a join alone: never shown, and told to nobody
    /// but who joins. An account copied without a sign-in is here only where its address says it.
    pub fn mailboxes(&self) -> Vec<(String, String)> {
        self.told
            .mailboxes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|(a, m)| (a.clone(), m.clone()))
            .collect()
    }
    /// This server is about to enter another's list (a join by code or invitation), and leaves the
    /// mail it has with the others' lead: it leads none of it until it has applied that one's feed,
    /// or nobody that could lead is heard for 2 minutes. Call it before the join is asked; one that
    /// doesn't come about changes nothing.
    pub fn joining(&self) {
        if let Some(asks) = &self.asks {
            let _looking = asks.try_send(Ask::Joining);
        }
    }
    /// The sleep was called off, or is over (which is noticed without it, a little later).
    pub fn back(&self) {
        if let Some(asks) = &self.asks {
            let _looking = asks.try_send(Ask::Back);
        }
    }
    /// The others' list knows this server as a later one than its profile does: the profile is an old
    /// one put back. Nothing that was due goes out by itself, and nothing is led on its strength.
    pub fn restored(&self) {
        if let Some(asks) = &self.asks {
            let _looking = asks.try_send(Ask::Restored);
        }
    }
    /// This engine's own.
    pub fn claims(&self) -> Vec<Claim> {
        self.told
            .own
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
    /// Its accounts and how each server stands for them; the servers and devices are the list's.
    pub fn view(&self) -> MeshView {
        self.told
            .view
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}
