//! What a profile folder holds, and the repair of one that was damaged.
use crate::mail;
use serde::{Deserialize, Serialize};

/// Cached remote message images shared by accounts in this profile.
pub const IMAGE_CACHE_DIR: &str = "image-cache";

/// What is in a profile directory, read before starting an engine on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileCheck {
    /// No profile yet: starting creates one.
    Missing,
    /// A profile this build opens (older schemas are migrated on open).
    Ready { schema: i32 },
    /// Written by a newer version of the app: this build refuses it and never changes it.
    /// Say so and ask for the newer app; do not offer to reset.
    NewerVersion { schema: i32, supported: i32 },
    /// Not a profile this build can read.
    Unreadable,
}
/// A sign-in to add an account that ended with nothing saved (round 8). It stays in the profile
/// until an account is added, so an app opening a profile with no account says "Signing in
/// didn't finish" with the reason, rather than showing the demo as if nothing had happened.
/// `kind` is "google" or "imap"; `fault` the stable code ("invalidResponse", "consentDenied",
/// "readDenied", "offline", "authRequired"…), `words` the fault's sentence. A sign-in the
/// person cancelled, or a different address they chose not to keep, isn't one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedSignIn {
    pub at_ms: i64,
    pub kind: String,
    pub fault: String,
    pub words: String,
}
/// What a profile holds, read without starting the engine (read-only, safe while another
/// process has it open): its mail accounts on disk (the demo isn't one) and a failed sign-in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileFacts {
    pub accounts: usize,
    pub failed_sign_in: Option<FailedSignIn>,
}
/// Why the engine couldn't open the mail (round 8, the Mac agent's ask), read after
/// Event::StartupFailed (whose Fault stays Storage or Invalid: the app matches Fault
/// exhaustively). None: nothing more specific is known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartFailure {
    /// The disk is full (SQLite said so, or a small write here fails for lack of space).
    DiskFull,
    /// Damaged and the repair failed: "check" (still damaged after rebuilding), "sqlite"
    /// (damage it couldn't get past), "io" (a file couldn't be written, opened or renamed).
    Unrepairable { kind: String },
    /// Written by a newer version of the app.
    NewerVersion { schema: i32, supported: i32 },
    /// Not a profile this app made.
    NotAStore,
}
/// A repair of the mail store (Engine::subscribe_repair): at a start that met damage, or in a
/// session (after a failed read). Repairing, then Repaired (what was done; also
/// DirectoryPage.repaired) or Refused (the repair failed: the engine stops with
/// StartupFailed; start_failure says Unrepairable { kind }).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RepairProgress {
    Repairing,
    Repaired(mail::Repair),
    Refused { kind: String },
}
