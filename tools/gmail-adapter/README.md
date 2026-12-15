# gmail-adapter

**A Gmail-API-compatible front end for any email provider.**

Implement one small driver interface and your mail platform speaks the full
Gmail v1 REST API — the same endpoints, resources, formats, search operators,
error envelopes, and OAuth scope semantics that `gmail.googleapis.com` serves.
Existing Gmail integrations (including Google's official client libraries)
work against it unmodified: just point them at your base URL.

```ts
import { createGmailAdapter } from "gmail-adapter";
import { SqliteStore } from "gmail-adapter/sqlite";
import { createInboundDriver, handleInboundWebhook } from "gmail-adapter/inbound";

const adapter = createGmailAdapter({
  driver: createInboundDriver({ apiKey: process.env.INBOUND_API_KEY!, store: new SqliteStore("mail.db") }),
  authenticate: async (req) => lookupOAuthToken(req), // your OAuth server
});

// Serve the Gmail v1 surface (Bun / Node / Cloudflare Workers / Deno):
export default { fetch: adapter.fetch };

// Feed inbound mail (webhook, SES event, Email Worker...):
await handleInboundWebhook(adapter, webhookPayload);
```

Then any Gmail client just works:

```ts
import { google } from "googleapis";
const gmail = google.gmail({ version: "v1", rootUrl: "https://mail-api.yourservice.com" });
const { data } = await gmail.users.messages.list({ userId: "me", q: "is:unread has:attachment" });
```

## Why

Every mail client, CRM, and AI agent already knows how to talk to Gmail.
Instead of asking that ecosystem to integrate your provider's bespoke API,
expose the API they already speak. This package is the generic middle layer:

```
Gmail-speaking client (googleapis, IMAP-era apps, agents, Zapier-likes)
        │  Gmail v1 REST (OAuth bearer + scopes)
        ▼
┌──────────────────────────────────────────────┐
│ gmail-adapter core                           │
│  routes/types generated from Google's        │
│  discovery doc · labels · threads · history  │
│  search (q=) · drafts · settings · batch     │
│  MIME payload trees · watch notifications    │
└──────────────────────────────────────────────┘
        │  Driver = Store + Transport (small!)
        ▼
  Inbound · Cloudflare Email · Resend · SES · anything
```

## What "compatible" means here

- **Surface**: all **79 methods** in the Gmail v1 discovery document
  (revision pinned in `spec/`) are routed and implemented — messages, threads,
  labels, drafts, history, profile, watch/stop, attachments, and every
  `users.settings.*` resource (imap, pop, vacation, language, autoForwarding,
  sendAs, smimeInfo, filters, forwardingAddresses, delegates, CSE).
- **Types & validation**: request/response types and parameter validation are
  *generated* from the discovery document (`bun run generate`), so the surface
  cannot drift from Google's.
- **Semantics**: system labels, INBOX/UNREAD/TRASH behavior, thread
  resolution via References/In-Reply-To, `format=full|metadata|minimal|raw`,
  base64url `raw` round-tripping, Gmail search operators (`from: to: subject:
  label: in: is: has: filename: rfc822msgid: before:/after: older_than:
  larger:` + `OR`, `-`, `()`, `{}`, quoted phrases), history records with
  `startHistoryId`, page tokens, `resultSizeEstimate`, partial responses via
  `fields=`, media uploads (`/upload/...`, `message/rfc822`), and the
  `POST /batch/gmail/v1` multipart/mixed batch endpoint.
- **Errors**: Google's exact error envelope (`error.code/message/errors[]/status`),
  401 `authError`, 403 `insufficientPermissions` scope enforcement per method
  (from the discovery doc), 404 `"Requested entity was not found."`, metadata-
  scope format restrictions, `"Delegation denied"` for cross-user access.
- **Proof**: the conformance suite runs **Google's official `googleapis`
  client** against the adapter unmodified. See `test/`. Known divergences are
  documented in [docs/COMPAT.md](docs/COMPAT.md).

## The driver interface

A provider implements two things (see `src/driver/index.ts`):

```ts
interface Store {           // durable docs + blobs, scoped per mailbox
  get/put/delete/list/count(mailbox, collection, ...)
  increment(mailbox, key)   // atomic counter (historyId)
  putBlob/getBlob/deleteBlob(mailbox, id)  // raw MIME
}

interface Transport {       // outbound submission
  send({ mailbox, raw, from, to, messageId })
}
```

Everything else — labels, threads, search, history, drafts, settings,
pagination, MIME parsing — is generic and lives in the core. Inbound delivery
is push-based: call `adapter.deliver(mailbox, rawMime)` from your webhook.

Included drivers:

| Driver | File | Notes |
|---|---|---|
| Memory | `src/drivers/memory` | reference + tests |
| SQLite | `src/drivers/sqlite` | durable single-node (`bun:sqlite`) |
| Inbound | `src/drivers/inbound` | transport via `POST /api/e2/emails`, webhook ingestion |

Writing a new one: [docs/INTEGRATION.md](docs/INTEGRATION.md).

## OAuth

The adapter deliberately does not ship an OAuth server. You map bearer tokens
to `{ emailAddress, scopes }` via the `authenticate` hook and issue tokens
however you like (your existing OAuth infrastructure, API keys with implied
scopes, etc.). Scope enforcement per method — including read-only and
metadata-scope restrictions — is handled by the core using the scope lists in
the discovery document.

## Development

```
bun install
bun run generate   # regenerate types/routes from spec/gmail-v1-discovery.json
bun test           # 183 tests: conformance + semantics + drivers
bun run typecheck
```

To pick up a new Gmail API revision:
`curl -sL 'https://gmail.googleapis.com/$discovery/rest?version=v1' -o spec/gmail-v1-discovery.json && bun run generate && bun test`
— the surface-conformance suite is generated from the route table, so new or
changed methods fail loudly until handled.
