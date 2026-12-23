# Crypt

Standalone desktop and browser email client written in Blood (`0.0.4`, pinned in `.toolchain/`).

## Layout
- `client/` — desktop app, `inboxctl` CLI, MCP server (`client/mcp*.blood`), platform C/ObjC shims (`mac/`, `linux/`, `win/`).
- `libs/` — first-party packages: `post` (SQLite mail store), `depot` (HTTP/WS server), `provider` (IMAP/SMTP/Gmail/Microsoft sans-I/O engines), `relay`, `letter`, `paper`, `page`, `scribe`, plus standalone `page_probe` and `motion_probe`.
- `web/` — zero-framework TypeScript + Vite browser UI.
- `site/` — marketing site.
- `pkg/` and `libs/ws/` — vendored SDK packages populated by `scripts/b`; do not edit or commit.

## Commands
Always use the pinned toolchain wrapper (`scripts/b`), never a mismatched global `blood`.
Set `BLOOD_SDK` to reuse an existing unpacked `.toolchain/blood-3e3a92ed-6ad85ad3a` in a worktree, and `BLOOD_DB` for an isolated store directory.

```sh
./scripts/b --all-errors check
./scripts/test
bash scripts/check-lint-ratchet.sh
bash scripts/check-file-sizes.sh
./scripts/build --release
(cd web && bun run typecheck && bun run build)
```

## Conventions
- Bare `blood test` runs the entire workspace (including ~1,960 vendored tests in `pkg/` and `libs/ws/`). Use `./scripts/test` to run only first-party `*_tests.blood` files.
- Put new tests in a sibling `<module>_tests.blood` file (not inside `client/signature_image_tests.blood`).
- Serialize JSON with `post.Out` (`libs/post/wire.blood`), not hand-escaped string interpolation.
- Reuse existing `post` helpers (`post.ACTIVITY_*`, `shown` view instead of raw `placements`, shared transaction helpers) and keep policy/settings reads fail-closed on corrupt or unreadable files.
- Keep unlisted non-test `.blood` files at or under 800 lines. Grandfathered files in `scripts/size-baseline.txt` are capped at 1,500 (if 801–1,500) or their listed ceiling (if over 1,500). Test files stay at or under 1,000 lines.
- `/.github/` is owned by `@thdxr` (`.github/CODEOWNERS`); keep workflow edits minimal.
