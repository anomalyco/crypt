//! Which server a client connects to, attempt by attempt.
use inbox_api::Fault;
use inbox_api::mesh::MeshView;

/// Where a server is, and how to prove this client may talk to it.
#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    /// ws://127.0.0.1:49731/api/connect on this computer, wss://… elsewhere and on the web.
    pub url: String,
    /// This computer's service's Bearer token, from its registration file, or a session there. None
    /// on the web: the session cookie goes with the socket there.
    pub token: Option<String>,
    /// The server's key (65 bytes): its certificate's must be it. None: plain ws on this computer, or
    /// the browser's own check.
    pub pin: Option<Vec<u8>>,
    /// The server expected there.
    pub server: Option<String>,
}
impl Target {
    /// No key and no server named: this computer's own, or the page's.
    pub fn new(url: String, token: Option<String>) -> Target {
        Target {
            url,
            token,
            pin: None,
            server: None,
        }
    }
}

/// How the last attempt on a target ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It said hello, and was lost since.
    Lost { server: Option<String> },
    /// Nothing answered.
    Unreachable,
    /// It answered, and took no credential of this client's.
    Refused,
    /// Its key isn't the one expected.
    WrongKey,
}

/// Asked for the next target on every attempt, off the interface thread (it may start the service,
/// which takes seconds).
pub trait Targets: Send {
    /// `last`: how the last attempt ended; None before the first. While an address is being tried
    /// it is asked again for the one to start beside it 150 ms later (a server's second address);
    /// answering with the target it has just given, or an error, says there is no other.
    fn next(&mut self, last: Option<&Outcome>) -> Result<Target, Fault>;
    /// The next-best target beside the one connected to: it is connected to and signed in to, and
    /// kept so (nothing read through it), to move to at once when the current one goes. None: there is
    /// no other. Asked after each hello, and after `told`.
    fn standby(&mut self, _current: &Target) -> Option<Target> {
        None
    }
    /// What a server said the servers are.
    fn told(&mut self, _mesh: &MeshView) {}
}
/// One way of finding one service.
impl<F: FnMut() -> Result<Target, Fault> + Send> Targets for F {
    fn next(&mut self, _last: Option<&Outcome>) -> Result<Target, Fault> {
        self()
    }
}
