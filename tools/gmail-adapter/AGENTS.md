# AGENTS.md — gmail-adapter

Provider-agnostic Gmail-API-compatible mail layer. Bun + TypeScript, zero
runtime deps in the core.

## Commands

| Task | Command |
|---|---|
| Tests (all) | `bun test` |
| One file | `bun test test/semantics/messages.test.ts` |
| Typecheck | `bun run typecheck` |
| Regenerate from discovery | `bun run generate` |
| Example server | `bun examples/serve.ts` (port 8790, token `dev-token`) |

## Iron rules

1. **`spec/gmail-v1-discovery.json` is the source of truth.** Never hand-edit
   `src/generated/*`; change the generator (`scripts/generate.ts`) and rerun
   `bun run generate`.
2. **Compatibility over convenience.** Behavior should match live Gmail; any
   deliberate divergence MUST be listed in `docs/COMPAT.md` and covered by a
   test.
3. The core (`src/core`, `src/driver`) must stay portable: fetch-native, no
   Node/Bun-only APIs (bun:sqlite lives only in `src/drivers/sqlite`).
4. Every behavior change needs a test. Suites: `test/conformance` (surface,
   schema shapes, official googleapis client), `test/semantics` (behavior),
   drivers in `test/semantics/drivers.test.ts`.

## Layout

```
spec/                      pinned Gmail v1 discovery document
scripts/generate.ts        discovery -> src/generated/{types,routes}.ts
src/core/router.ts         HTTP dispatch, params, scopes, batch, upload, fields
src/core/handlers.ts       method-id -> handler map (all 79)
src/core/engine/mailbox.ts messages/threads/labels/drafts/history/watch/deliver
src/core/engine/settings.ts users.settings.* CRUD
src/core/mime/             parser -> Gmail payload trees, RFC2047, composer
src/core/query.ts          Gmail q= grammar (parser + matcher)
src/driver/index.ts        Store/Transport/Authenticator contracts
src/drivers/{memory,sqlite,inbound}/
docs/{INTEGRATION,COMPAT}.md
```

## Upgrading the Gmail API revision

```
curl -sL 'https://gmail.googleapis.com/$discovery/rest?version=v1' -o spec/gmail-v1-discovery.json
bun run generate && bun test
```

New methods fail the "every discovery method has a handler" conformance test
until implemented in `src/core/handlers.ts`.
