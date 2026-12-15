//! The computer's network path, and looking up a server another device named.
use super::{Fault, s};
use std::net::{IpAddr, SocketAddr};

/// The addresses of a server another device named, when every one of them is public: a client
/// must not make the engine reach the person's own network, however the host is written. The
/// connection goes to these, so a second look-up can't name others.
pub(super) async fn public_addresses(host: &str, port: u16) -> super::Result<Vec<SocketAddr>> {
    let found: Vec<SocketAddr> = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => tokio::net::lookup_host((host, port)).await.map_err(|_| Fault::Offline)?.collect(),
    };
    if found.is_empty() || found.iter().any(|a| inbox_domain::refused_address(a.ip())) {
        return Err(Fault::Provider(s::ProviderFailure::local(s::FailureKind::Permission, "serverNotPublic")));
    }
    Ok(found)
}
/// Where to reach an account's mail server: a kept one another device named, at its public addresses
/// as they are now. None otherwise: its name is looked up as it connects.
pub(super) async fn mail_server(c: &super::ImapAccount) -> super::Result<Vec<SocketAddr>> {
    match c.imap_public {
        true => kept(&c.host, c.port).await,
        false => Ok(vec![]),
    }
}
/// The same for its sending server.
pub(super) async fn sending_server(c: &super::ImapAccount, host: &str, port: u16) -> super::Result<Option<IpAddr>> {
    match c.smtp_public {
        true => Ok(kept(host, port).await?.first().map(|a| a.ip())),
        false => Ok(None),
    }
}
/// A name that now leads somewhere else may do so for a while only (a hotel's sign-in page answers
/// for every name): what waits for the server goes on waiting.
async fn kept(host: &str, port: u16) -> super::Result<Vec<SocketAddr>> {
    public_addresses(host, port).await.map_err(|f| match f {
        Fault::Provider(p) => Fault::Provider(s::ProviderFailure::local(s::FailureKind::Unavailable, p.reason)),
        f => f,
    })
}
#[cfg(target_os = "macos")]
/// The helper and the write end of its stdin: dropping or losing it (even by a crash) ends the
/// helper, which also watches this process's PID.
pub(super) struct Monitor(std::process::Child, Option<std::process::ChildStdin>);
#[cfg(target_os = "macos")]
impl Drop for Monitor {
    fn drop(&mut self) {
        drop(self.1.take());
        let _ended = self.0.kill(); // the helper may have ended already
        let _ended = self.0.wait(); // the helper may have ended already
    }
}
#[cfg(target_os = "macos")]
impl Monitor {
    /// To the helper: "power" (tell the system's sleep), "go" (it may sleep now). False: it is gone.
    pub(super) fn say(&mut self, word: &str) -> bool {
        use std::io::Write;
        self.1.as_mut().is_some_and(|w| w.write_all(format!("{word}\n").as_bytes()).and_then(|()| w.flush()).is_ok())
    }
    pub(super) fn start(tx: super::mpsc::Sender<super::Push>) -> Option<Self> {
        use std::{
            io::{BufRead, BufReader},
            process::{Command, Stdio},
        };
        let bin = std::env::current_exe()
            .ok()?
            .parent()?
            .join("inbox-network-path");
        #[cfg(debug_assertions)]
        let bin = if bin.is_file() {
            bin
        } else {
            std::path::PathBuf::from(env!("INBOX_DEV_PATH_MONITOR"))
        };
        let mut child = Command::new(bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let pipe = child.stdout.take()?;
        let stdin = child.stdin.take();
        let guard = Self(child, stdin);
        std::thread::Builder::new()
            .name("inbox-path".into())
            .spawn(move || {
                use super::NetworkPath::*;
                for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                    if matches!(l.as_str(), "sleep" | "awake") {
                        if tx.blocking_send(super::Push::Power(l == "sleep")).is_err() {
                            return;
                        }
                        continue;
                    }
                    let p = match l.as_str() {
                        "unmetered" => Unmetered,
                        "offline" => Offline,
                        "metered" => Metered,
                        "constrained" => Constrained,
                        _ => Unknown,
                    };
                    if tx.blocking_send(super::Push::Network(p)).is_err() {
                        return;
                    }
                }
                // Nothing to do if the other side has gone: no one waits for this.
                let _unheard = tx.blocking_send(super::Push::Network(Unknown));
            })
            .ok()?;
        Some(guard)
    }
}
/// The platform's network path on Windows and Linux, told to the worker by a thread of this
/// crate's own: Windows' notification runs on a system thread that must not wait on the worker,
/// and the newest path is all the worker wants, so a burst is told once. Its sleep monitor is
/// started on the first "power", and told "go" once the accounts are let go.
#[cfg(any(target_os = "windows", target_os = "linux"))]
#[allow(dead_code, reason = "held only so dropping it stops the platform's monitors")]
pub(super) struct Monitor {
    _network: inbox_platform::NetworkGuard,
    tx: super::mpsc::Sender<super::Push>,
    sleep: Option<(inbox_platform::SleepGuard, inbox_platform::SleepHandle)>,
}
#[cfg(any(target_os = "windows", target_os = "linux"))]
impl Monitor {
    /// To the platform's sleep monitor: "power" (tell the system's sleep), "go" (it may sleep
    /// now). False: it is not watching.
    pub(super) fn say(&mut self, word: &str) -> bool {
        match word {
            "power" => {
                if self.sleep.is_none() {
                    // Nothing waits in the callback, which may run on a system thread (one that
                    // must not wait on the worker) or a runtime's: what it says is kept until the
                    // thread below tells the worker.
                    let (found, mut sleeps) = tokio::sync::mpsc::unbounded_channel::<bool>();
                    let started = inbox_platform::start_sleep_monitor(move |sleeping| {
                        let _unheard = found.send(sleeping);
                    });
                    if let Some((guard, handle)) = started {
                        let tx = self.tx.clone();
                        let spawned = std::thread::Builder::new()
                            .name("inbox-power".into())
                            .spawn(move || {
                                let Ok(runtime) = tokio::runtime::Builder::new_current_thread().build() else { return };
                                runtime.block_on(async {
                                    while let Some(sleeping) = sleeps.recv().await {
                                        if tx.send(super::Push::Power(sleeping)).await.is_err() {
                                            return;
                                        }
                                    }
                                });
                            });
                        // A monitor nothing can be heard from would hold the system's sleep.
                        if spawned.is_ok() {
                            self.sleep = Some((guard, handle));
                        }
                    }
                }
                self.sleep.is_some()
            }
            "go" => {
                if let Some((_, handle)) = self.sleep.as_ref() {
                    handle.allow_sleep();
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }
    pub(super) fn start(tx: super::mpsc::Sender<super::Push>) -> Option<Self> {
        let (found, mut changes) = tokio::sync::watch::channel(super::NetworkPath::Unknown);
        // Nothing waits in the callback, which may run on a system thread: the newest path is
        // kept there until the thread below takes it.
        let guard = inbox_platform::start_network_monitor(move |state| {
            let _last = found.send_replace(match state {
                inbox_platform::NetworkState::Offline => super::NetworkPath::Offline,
                inbox_platform::NetworkState::Unmetered => super::NetworkPath::Unmetered,
                inbox_platform::NetworkState::Metered => super::NetworkPath::Metered,
                inbox_platform::NetworkState::Constrained => super::NetworkPath::Constrained,
                inbox_platform::NetworkState::Unknown => super::NetworkPath::Unknown,
            });
        })?;
        let path_tx = tx.clone();
        std::thread::Builder::new()
            .name("inbox-path".into())
            .spawn(move || {
                let Ok(runtime) = tokio::runtime::Builder::new_current_thread().build() else { return };
                runtime.block_on(async {
                    // Ends with the monitor: dropping it drops the sender the platform calls.
                    while changes.changed().await.is_ok() {
                        let p = *changes.borrow_and_update();
                        if path_tx.send(super::Push::Network(p)).await.is_err() {
                            return;
                        }
                    }
                });
            })
            .ok()?;
        Some(Self {
            _network: guard,
            tx,
            sleep: None,
        })
    }
}
