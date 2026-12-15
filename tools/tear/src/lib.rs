//! tear models of Inbox. Each model drives the real program through a surface a person or a
//! client uses, with a fresh disposable profile per trial, and compares every step with what the
//! model predicts:
//! - `inbox-mail` (mail.rs): mail actions, undo, remote changes, sync and restarts through the
//!   service's `POST /api/command`, against the Gmail stand-in (scripts/gmail-fixture.ts).
//! - `inbox-keys` (keys.rs): the list's keys in the headless app on the demo mail, read back from
//!   the element tree.
//!
//! The programs come from the environment (README.md): INBOX_BIN, INBOXCTL_BIN, INBOX_REPO, BUN.

pub mod keys;
pub mod mail;

use tear_run::stepping::SteppingRegistry;

pub fn registry() -> SteppingRegistry {
    let registry = SteppingRegistry::new();
    let registry = mail::register(registry);
    keys::register(registry)
}
