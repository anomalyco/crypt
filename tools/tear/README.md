# tear models of Inbox

[tear](https://github.com/anomalyco/tear) runs random action sequences against the real program and compares every step with what a model predicts. Each trial gets a fresh, disposable profile; nothing here touches a real profile, the keychain or the service's own ports.

| Model | Drives | Checks |
|---|---|---|
| `inbox-mail` (src/mail.rs) | `inbox --serve` through `POST /api/command`, against the Gmail stand-in (`scripts/gmail-fixture.ts`) | mail actions in each place (Inbox, All mail, Trash, Spam), undo (and that it never undoes what was done elsewhere, docs/engine.md round 7), changes made at Gmail, new mail, restarts; every list and count, and after a settle that Gmail and the store agree |
| `inbox-keys` (src/keys.rs) | the app headless (`--scene zen --script … --tree …`) on the demo mail, the whole key sequence replayed each step | J/K, E, #, S, U, X, Z, ⇧Z, Return, Escape in the list: the rows, the cursor (the list's active descendant), the picks, the open conversation; exactly one cursor row at rest |

Build the app first (debug, so it has the headless tooling and the test mode), then, with the tear CLI at the revision Cargo.toml pins:

```sh
export INBOX_BIN=$PWD/target/debug/inbox INBOXCTL_BIN=$PWD/target/debug/inboxctl INBOX_REPO=$PWD BUN=$(command -v bun)
tear test inbox-mail --manifest tools/tear/Cargo.toml --runs 30 --max-steps 15
tear test inbox-keys --manifest tools/tear/Cargo.toml --runs 25 --max-steps 12
```

A failure prints a `tpbt1_…` token. Replay it exactly, masks and all (plain `--replay` can pass a masked failure):

```sh
tear test inbox-mail --manifest tools/tear/Cargo.toml --start <token> --max-steps 0 --runs 1 --masks run
```

`inbox-keys` replays the keys on Rune's virtual clock, 0.25 s apart; a failure that depends on timing should be checked again with `--realtime` before it's believed. The model follows docs/style.md; where the app does something else on purpose (Escape with picks while reading clears the picks first), the run fails there until that's decided.
