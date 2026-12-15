//! Remote access through OpenTunnel.
//!
//! One route on the device's tunnel: the shared "default" profile the opentunnel CLI and every
//! OpenTunnel app on this computer use, so the CLI may route the tunnel's own hostname and other
//! apps their own routes. The route name is random, because tunnel hostnames appear in the
//! certificate's public log while its wildcard certificate covers every subdomain: a guessable
//! name would give the service's address away. It is kept in the profile, so the address survives
//! restarts.

use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use opentunnel::{Client, Route, Routes, State};
use ring::rand::{SecureRandom, SystemRandom};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};

/// The profile every OpenTunnel app on this computer shares.
const PROFILE: &str = "default";
/// Where the route name is kept, in the profile.
const ROUTE_FILE: &str = "remote-route";
/// The route name's length: 36^16, about 82 bits, so the address cannot be guessed.
const ROUTE_LEN: usize = 16;
/// The characters a route name is made of.
const ROUTE_CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
/// The delay before retrying a failure that may pass, doubled after each try up to the cap.
const RETRY_FIRST: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(30);
/// Creating a tunnel issues its certificate, which can take minutes; an interrupted issuance
/// resumes on the next try.
const SETUP_LIMIT: Duration = Duration::from_secs(300);
/// How long a tunnel let go of may take to end its connections.
const LET_GO: Duration = Duration::from_secs(1);

/// The sentence while the tunnel service doesn't answer.
const UNREACHED: &str = "The tunnel service can't be reached.";

/// What remote access is doing.
#[derive(Clone, PartialEq, Debug)]
pub enum Status {
    /// Switched off.
    Off,
    /// Creating the device's tunnel, which issues its certificate. With what the last try met, a
    /// sentence for the person, while it's tried again.
    SettingUp { trouble: Option<String> },
    /// Attaching this service's route, or reattaching after a disconnection; likewise.
    Connecting { trouble: Option<String> },
    /// Reachable at `host`, a route under the tunnel's hostname.
    On { host: String },
    /// A failure that a retry cannot fix; enabling again tries once more.
    Failed { reason: String },
}

/// One route on the device's tunnel, switched on and off from the service. It leads to a listener of
/// its own, not the service's: a visitor names whatever Host it likes, so only where it arrives says
/// that it came through the tunnel.
pub struct Remote {
    commands: mpsc::UnboundedSender<bool>,
    status: watch::Receiver<Status>,
}

impl Remote {
    /// Starts the controller that owns the route. Nothing is created or connected until the first
    /// enable.
    pub fn new(handle: Handle, port: u16, store: PathBuf) -> Self {
        let (commands, receiver) = mpsc::unbounded_channel();
        let (status, current) = watch::channel(Status::Off);
        handle.spawn(run(port, store, receiver, status));
        Self { commands, status: current }
    }

    /// Switches remote access on, or tries again after a failure.
    pub fn enable(&self) {
        let _ignored = self.commands.send(true);
    }

    /// Switches remote access off. The tunnel and the routes other apps claim stay.
    pub fn disable(&self) {
        let _ignored = self.commands.send(false);
    }

    /// Switches remote access off and waits, up to `limit`, until nothing comes through the tunnel.
    pub async fn stop(&self, limit: Duration) {
        self.disable();
        let mut status = self.status.clone();
        let _within = timeout(limit, status.wait_for(|now| matches!(now, Status::Off | Status::Failed { .. }))).await;
    }

    /// Watches the state, from `Off` until enabled.
    pub fn status(&self) -> watch::Receiver<Status> {
        self.status.clone()
    }
}

/// How an attempt or a run ended.
enum Ended {
    /// The service was switched off.
    Off,
    /// The Remote was dropped.
    Dropped,
    /// This attempt failed and may pass later, with a sentence for the person.
    Retry(&'static str),
    /// This attempt failed for good, with a sentence for the person.
    Failed(String),
}

/// The controller: keeps the route attached until switched off, or until a failure that cannot
/// heal, and tries again whenever remote access is switched on.
async fn run(
    port: u16,
    store: PathBuf,
    mut commands: mpsc::UnboundedReceiver<bool>,
    status: watch::Sender<Status>,
) {
    let client = Client::default();
    while wait_enabled(&mut commands).await {
        if !serve(&client, port, &store, &status, &mut commands).await {
            return;
        }
    }
}

/// Keeps one route attached, retrying after a failure that may pass, until switched off or a
/// failure that cannot heal; false once the Remote is gone.
async fn serve(
    client: &Client,
    port: u16,
    store: &Path,
    status: &watch::Sender<Status>,
    commands: &mut mpsc::UnboundedReceiver<bool>,
) -> bool {
    let mut delay = RETRY_FIRST;
    let mut trouble = None;
    loop {
        match attempt(client, port, store, trouble.take(), status, commands).await {
            Ended::Retry(why) => {
                trouble = Some(why.to_owned());
                status.send_modify(|now| match now {
                    Status::SettingUp { trouble } | Status::Connecting { trouble } => *trouble = Some(why.to_owned()),
                    now => *now = Status::Connecting { trouble: Some(why.to_owned()) },
                });
                tokio::select! {
                    command = commands.recv() => match command {
                        None => return false,
                        Some(false) => {
                            status.send_replace(Status::Off);
                            return true;
                        }
                        Some(true) => {}
                    },
                    () = sleep(delay) => delay = (delay * 2).min(RETRY_MAX),
                }
            }
            Ended::Off => {
                status.send_replace(Status::Off);
                return true;
            }
            Ended::Failed(reason) => {
                status.send_replace(Status::Failed { reason });
                return true;
            }
            Ended::Dropped => return false,
        }
    }
}

/// One try: find or create the tunnel, attach the route, and watch it until it stops.
async fn attempt(
    client: &Client,
    port: u16,
    store: &Path,
    trouble: Option<String>,
    status: &watch::Sender<Status>,
    commands: &mut mpsc::UnboundedReceiver<bool>,
) -> Ended {
    // Tried again after a failed setup, it's still setting up.
    if !matches!(&*status.borrow(), Status::SettingUp { .. }) {
        status.send_replace(Status::Connecting { trouble: trouble.clone() });
    }
    let route = match route(store) {
        Ok(route) => route,
        Err(reason) => return Ended::Failed(reason),
    };
    let identity = match client.get(PROFILE) {
        Ok(Some(identity)) => identity,
        Ok(None) => {
            // The first enable creates the device's tunnel. If the person switches remote access
            // off while the certificate is being issued, the attempt stops here and the issuance
            // resumes on the next one.
            status.send_replace(Status::SettingUp { trouble });
            let mut setup = std::pin::pin!(timeout(SETUP_LIMIT, client.ensure(PROFILE)));
            let setup = loop {
                tokio::select! {
                    command = commands.recv() => match command {
                        None => return Ended::Dropped,
                        Some(false) => return Ended::Off,
                        Some(true) => {}
                    },
                    result = &mut setup => break result,
                }
            };
            match setup {
                Ok(Ok(identity)) => {
                    status.send_replace(Status::Connecting { trouble: None });
                    identity
                }
                Ok(Err(error)) => return setup_failed(&error),
                Err(_) => return Ended::Retry("The tunnel's certificate is taking longer than usual."),
            }
        }
        Err(error) => return setup_failed(&error),
    };
    let routes: Routes = [(route.clone(), Route::new(format!("127.0.0.1:{port}")))].into();
    let mut tunnel = match client.connect(PROFILE, routes) {
        Ok(tunnel) => tunnel,
        Err(error) => return setup_failed(&error),
    };
    let host = format!("{route}.{}", identity.hostname);
    let mut current = tunnel.status_watch();
    // The state it is already in counts as news; after that only changes do.
    current.mark_changed();
    let ended = watch_tunnel(&mut tunnel, &mut current, &host, status, commands).await;
    // Off only once nothing more comes through: it is told to stop as it is dropped, and ends its
    // connections as it stops.
    drop(tunnel);
    let _within = timeout(LET_GO, current.wait_for(|now| now.state == State::Stopped)).await;
    ended
}

/// Watches an attached tunnel until it stops or is switched off.
async fn watch_tunnel(
    tunnel: &mut opentunnel::Tunnel,
    current: &mut watch::Receiver<opentunnel::Status>,
    host: &str,
    status: &watch::Sender<Status>,
    commands: &mut mpsc::UnboundedReceiver<bool>,
) -> Ended {
    let mut stopping = std::pin::pin!(tunnel.wait());
    loop {
        tokio::select! {
            command = commands.recv() => match command {
                None => return Ended::Dropped,
                Some(false) => return Ended::Off,
                Some(true) => {}
            },
            next = current.changed() => {
                if next.is_err() {
                    return Ended::Retry(UNREACHED);
                }
                let (state, failing) = {
                    let now = current.borrow_and_update();
                    (now.state.clone(), now.last_error.is_some())
                };
                match state {
                    State::Connected => {
                        status.send_replace(Status::On { host: host.to_owned() });
                    }
                    State::Connecting | State::Reconnecting | State::WaitingRoutes => {
                        status.send_replace(Status::Connecting { trouble: failing.then(|| UNREACHED.to_owned()) });
                    }
                    // Reported just before `wait` returns why the tunnel stopped.
                    State::Stopped => {}
                }
            }
            result = &mut stopping => return match result {
                Ok(()) => Ended::Retry(UNREACHED),
                Err(error) => stopped(&error),
            },
        }
    }
}

/// Waits for an enable; false once the Remote is gone.
async fn wait_enabled(commands: &mut mpsc::UnboundedReceiver<bool>) -> bool {
    loop {
        match commands.recv().await {
            Some(true) => return true,
            Some(false) => {}
            None => return false,
        }
    }
}

/// A setup step failed: report the failures that will not pass on a retry, retry the rest.
fn setup_failed(error: &opentunnel::Error) -> Ended {
    match fatal(error) {
        Some(reason) => Ended::Failed(reason.to_owned()),
        None => Ended::Retry(passing(error)),
    }
}

/// The tunnel stopped after attaching. The SDK reconnects through failures that can pass, so this
/// ends the route; a failure it does not name gets a general sentence.
fn stopped(error: &opentunnel::Error) -> Ended {
    match fatal(error) {
        Some(reason) => Ended::Failed(reason.to_owned()),
        None => Ended::Failed("The tunnel could not reconnect.".to_owned()),
    }
}

/// The sentence for a failure that may pass.
fn passing(error: &opentunnel::Error) -> &'static str {
    match error {
        opentunnel::Error::Api { status: 429, .. } => "The tunnel service is asking this computer to wait.",
        opentunnel::Error::Api { status: 400..500, .. } => "The tunnel service refused the request.",
        opentunnel::Error::Io { .. } => "The tunnel's details can't be saved on this computer.",
        _ => UNREACHED,
    }
}

/// The sentence for a failure that retrying cannot fix; `None` for one that may pass.
fn fatal(error: &opentunnel::Error) -> Option<&'static str> {
    match error {
        opentunnel::Error::Api { status: 401 | 403, .. } => Some("The tunnel service rejected this computer's access token."),
        opentunnel::Error::Attach(code) if code == "bad_token" => Some("The tunnel service rejected this computer's access token."),
        opentunnel::Error::Attach(code) if code == "cert_not_ready" => Some("The tunnel's certificate is not ready."),
        opentunnel::Error::CertificateFailed(_) => Some("The tunnel's certificate could not be issued."),
        opentunnel::Error::Invalid(message) if message.contains("proxy") => Some("The network proxy cannot carry the tunnel."),
        opentunnel::Error::Corrupt { .. } => Some("The tunnel's saved details cannot be read."),
        opentunnel::Error::Crypto(_) => Some("The tunnel's saved certificate cannot be used."),
        _ => None,
    }
}

/// The route name, kept in the profile so the address survives restarts; a file that is not a
/// route name is replaced.
fn route(store: &Path) -> Result<String, String> {
    let path = store.join(ROUTE_FILE);
    if let Ok(saved) = std::fs::read_to_string(&path)
        && is_route(&saved)
    {
        return Ok(saved);
    }
    let name = random_route().ok_or_else(|| "Remote access could not make an address.".to_owned())?;
    std::fs::create_dir_all(store).map_err(|_| "Remote access could not save its address.".to_owned())?;
    save(&path, &name).map_err(|_| "Remote access could not save its address.".to_owned())?;
    Ok(name)
}

/// Whether `name` is one of our route names.
fn is_route(name: &str) -> bool {
    name.len() == ROUTE_LEN && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

/// A random route name: 16 characters from `ROUTE_CHARS`.
fn random_route() -> Option<String> {
    let random = SystemRandom::new();
    let mut name = String::with_capacity(ROUTE_LEN);
    while name.len() < ROUTE_LEN {
        let mut bytes = [0u8; ROUTE_LEN];
        random.fill(&mut bytes).ok()?;
        for byte in bytes {
            // 252 is 36 × 7: bytes from there up would favour the first few characters.
            if byte < 252 {
                name.push(ROUTE_CHARS[usize::from(byte) % ROUTE_CHARS.len()] as char);
                if name.len() == ROUTE_LEN {
                    break;
                }
            }
        }
    }
    Some(name)
}

/// Writes the name beside its file, flushed, and renames it in: a crash leaves either the old name
/// or the new one. The file is the owner's alone: the name is the service's address.
fn save(path: &Path, name: &str) -> std::io::Result<()> {
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    // A temp file left by a crash would block create_new below.
    let _gone = std::fs::remove_file(&temp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    if let Err(error) = file.write_all(name.as_bytes()).and_then(|()| file.sync_all()) {
        drop(file);
        let _gone = std::fs::remove_file(&temp);
        return Err(error);
    }
    drop(file);
    #[cfg(unix)]
    {
        std::fs::rename(&temp, path)
    }
    #[cfg(windows)]
    {
        // A new file inherits the folder's access, which may let others in, so the owner's alone
        // is set before the name takes its place as the service's address.
        if let Err(error) = inbox_platform::restrict_owner_file(&temp) {
            let _gone = std::fs::remove_file(&temp);
            return Err(error);
        }
        if let Err(error) = inbox_platform::atomic_replace(&temp, path) {
            let _gone = std::fs::remove_file(&temp);
            return Err(error);
        }
        Ok(())
    }
}
