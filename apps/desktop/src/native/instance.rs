//! One running copy of the app per profile. A second launch (`open -n`, the binary started
//! again, a second copy of the bundle) asks the running copy to bring its window forward and
//! leaves before it opens one, instead of showing a window that says the mail is open elsewhere.
//!
//! macOS: the first copy holds a lock beside the profile and listens on a socket in the user's
//! own temporary folder; a later one finds the lock taken, connects, says "open" and is answered
//! with the first copy's process id, which it brings to the front. Rune's `single_instance` does
//! this on Windows and Linux and only says yes on macOS, where Launch Services usually reaches
//! the running app itself (a double-click, Spotlight, the Dock) but not `open -n` or a direct
//! launch. Elsewhere the app uses Rune's, under the profile's own id when one is named (so a
//! test run and the person's app run side by side); a later launch's `mailto:` goes to the
//! running copy as an `inbox://mailto?raw=…` link, since Rune's links need `://` and a `mailto:`
//! hasn't.

use std::path::Path;

use rune::AppHandle;

use crate::app::App;

pub enum Claim {
    /// This is the app's running copy; it serves later launches with the window it opens.
    First(Option<Primary>),
    /// Another copy runs and was asked to come forward: leave without a window.
    Handed,
}

#[cfg(target_os = "macos")]
pub fn claim(profile: &Path) -> Claim {
    use std::fs::{File, OpenOptions, TryLockError};
    use std::os::unix::net::UnixListener;
    let Some(dir) = profile.parent() else { return Claim::First(None) };
    if std::fs::create_dir_all(dir).is_err() {
        return Claim::First(None);
    }
    let lock: File = match OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("instance.lock")) {
        Ok(f) => f,
        Err(_) => return Claim::First(None),
    };
    let socket = socket_path(profile);
    match lock.try_lock() {
        Ok(()) => {
            // The lock is ours, so a socket left there is a copy's that has gone.
            let _removed = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).ok();
            Claim::First(Some(Primary { _lock: lock, listener }))
        }
        Err(TryLockError::WouldBlock) => {
            if hand_over(&socket) {
                Claim::Handed
            } else {
                // An older build holds the profile, or it can't be reached: open as before,
                // where the window says the mail is open in another copy.
                Claim::First(None)
            }
        }
        Err(TryLockError::Error(_)) => Claim::First(None),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn claim(profile: &Path) -> Claim {
    let id = instance_id(profile);
    if rune::single_instance(&id) {
        return Claim::First(None);
    }
    // Rune takes a link only with `://`, so it drops a `mailto:` from the launch's arguments. One
    // goes over as `inbox://mailto?raw=…` instead, through a copy started with it: that copy finds
    // the id taken, passes the link to the running copy and leaves; waiting for it here has the
    // link arrive before this launch exits. A copy started this way carries the link already, so
    // it never starts another.
    let sent = std::env::args().skip(1).any(|a| a.to_ascii_lowercase().starts_with("inbox://mailto?"));
    if !sent && let Some(mailto) = launch_mailto() {
        forward(&mailto);
    }
    Claim::Handed
}

/// The app's instance id, with the profile's hash in it when `INBOX_PROFILE` or `RUNE_DIRS_ROOT`
/// names one: those copies then find each other, and run beside the person's app instead of
/// handing on to it.
#[cfg(not(target_os = "macos"))]
fn instance_id(profile: &Path) -> String {
    if std::env::var_os("INBOX_PROFILE").is_none() && std::env::var_os(rune::dirs::ROOT_ENV).is_none() {
        return crate::app::APP_ID.to_owned();
    }
    // FNV-1a: stable across builds, unlike the standard hasher.
    let hash = profile.as_os_str().as_encoded_bytes().iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    format!("{}-{hash:016x}", crate::app::APP_ID)
}

/// The first `mailto:` among this launch's arguments: Windows and `xdg-open` start the app with
/// a clicked link as an argument.
#[cfg(not(target_os = "macos"))]
pub fn launch_mailto() -> Option<String> {
    std::env::args().skip(1).find(|a| a.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:")))
}

/// The `mailto:` in an `inbox://mailto?raw=…` link a copy handed over, if it holds one. The
/// scheme is read whichever case it was written in, as is the `mailto:` itself.
#[cfg(not(target_os = "macos"))]
pub fn decode_forwarded_mailto(url: &str) -> Option<String> {
    let raw = url.get(..FORWARDED.len()).filter(|s| s.eq_ignore_ascii_case(FORWARDED)).map(|_| &url[FORWARDED.len()..])?;
    let decoded = percent_decode(raw);
    decoded.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:")).then_some(decoded)
}

/// A `mailto:` handed to the running copy, the link's own and the `mailto:` percent-encoded.
#[cfg(not(target_os = "macos"))]
const FORWARDED: &str = "inbox://mailto?raw=";

/// Starts a copy with the link and waits for it to finish, which hands the link to the running
/// copy. The environment is inherited (the default): it names the same profile, so the copy
/// claims the same id.
#[cfg(not(target_os = "macos"))]
fn forward(mailto: &str) {
    let Ok(exe) = std::env::current_exe() else { return };
    let link = format!("{FORWARDED}{}", percent_encode(mailto));
    let _exited = std::process::Command::new(exe).arg(link).status();
}

/// `s` percent-encoded: every byte outside ASCII's unreserved set (`A-Za-z0-9-_.~`) as `%XX`.
#[cfg(not(target_os = "macos"))]
fn percent_encode(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            let _written = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Percent-decodes to bytes, then reads them as UTF-8 (a stray byte becomes U+FFFD).
#[cfg(not(target_os = "macos"))]
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The running copy's side: the lock, held for the life of the process, and the socket later
/// launches reach it on.
pub struct Primary {
    #[cfg(target_os = "macos")]
    _lock: std::fs::File,
    #[cfg(target_os = "macos")]
    listener: Option<std::os::unix::net::UnixListener>,
}

impl Primary {
    /// Answers later launches from now on: each brings the window forward (shown again if it
    /// was closed) and is told this process's id.
    pub fn serve(self, handle: AppHandle<App>) {
        #[cfg(target_os = "macos")]
        {
            use std::io::{Read, Write};
            let Primary { _lock: lock, listener } = self;
            let Some(listener) = listener else { return };
            let _serving = std::thread::Builder::new().name("inbox-instance".into()).spawn(move || {
                let _held = lock;
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let _timeout = stream.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                    let mut asked = [0u8; 8];
                    let n = stream.read(&mut asked).unwrap_or(0);
                    if asked[..n].starts_with(b"open") {
                        handle.open();
                        let _answered = writeln!(stream, "A {}", std::process::id());
                    }
                }
            });
        }
        #[cfg(not(target_os = "macos"))]
        let _ = handle;
    }
}

/// Asks the running copy to come forward. True once it was reached.
#[cfg(target_os = "macos")]
fn hand_over(socket: &Path) -> bool {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    use rune::time::Instant;
    // The first copy may be starting: it binds the socket right after taking the lock.
    let started = Instant::now();
    let mut stream = loop {
        match UnixStream::connect(socket) {
            Ok(s) => break s,
            Err(_) if started.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    };
    if stream.write_all(b"open\n").is_err() {
        return false;
    }
    let _timeout = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut answer = String::new();
    let _read = stream.read_to_string(&mut answer);
    // The first copy shows its window; activating it from here, the launch the person just
    // made, is what lets it come to the front.
    if let Some(pid) = answer.strip_prefix("A ").and_then(|p| p.trim().parse::<u32>().ok()) {
        inbox_mac::activate(pid);
    }
    true
}

/// The socket for a profile: in the user's private temporary folder (short enough for a socket
/// path), named for the profile so separate profiles run separately.
#[cfg(target_os = "macos")]
pub(super) fn socket_path(profile: &Path) -> std::path::PathBuf {
    // FNV-1a: stable across builds, unlike the standard hasher.
    let hash = profile.as_os_str().as_encoded_bytes().iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    std::env::temp_dir().join(format!("{}-{hash:016x}.sock", crate::app::APP_ID))
}
