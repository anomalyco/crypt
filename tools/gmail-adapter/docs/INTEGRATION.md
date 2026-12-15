# Adding Gmail-API compatibility to your email provider

This is the integration guide for providers (Inbound, Cloudflare Email,
Resend, SES-based platforms, ...) who want to expose their mailboxes through
the Gmail v1 API using `gmail-adapter`.

## What you get

Your users point any Gmail-speaking software at
`https://mail-api.yourservice.com` with an OAuth token you issue, and it
works: Google's official client libraries, mail clients, CRMs, AI agents,
automation platforms. You do not write any Gmail-specific logic — the adapter
core implements all 79 Gmail v1 methods, and you implement a driver.

## The 4 integration points

### 1. Store (required)

Durable storage for adapter state, scoped per mailbox. ~10 methods, all
trivial to map onto any KV, SQL, or document store:

```ts
import type { Store } from "gmail-adapter/driver";

class MyStore implements Store {
  get(mailbox, collection, id)        // read one JSON doc
  put(mailbox, collection, id, doc)   // upsert
  delete(mailbox, collection, id)
  list(mailbox, collection, opts)     // ordered by id; afterId/limit/descending
  count(mailbox, collection)
  increment(mailbox, key, by?)        // atomic counter — powers historyId
  putBlob / getBlob / deleteBlob      // raw MIME bytes (S3/R2/bytea/file)
}
```

Collections the engine uses: `messages`, `threads`, `labels`, `drafts`,
`history`, `msgids`, `settings`, `sendAs`, `smime`, `filters`, `forwarding`,
`delegates`, `cseIdentities`, `cseKeypairs`, `watch`. Document schemas are
owned by the engine — your store is dumb by design. A Postgres implementation
is one table for docs (`mailbox, collection, id, jsonb`), one for counters,
one (or object storage) for blobs. See `src/drivers/sqlite` for the complete
pattern in ~130 lines.

### 2. Transport (required for sending)

```ts
class MyTransport implements Transport {
  async send({ mailbox, raw, from, to, messageId }) {
    // hand the RFC 5322 bytes to your delivery pipeline
  }
}
```

If your send API is structured (like Inbound's or Resend's) rather than raw
MIME, decompose with the helpers in `gmail-adapter` — see
`rawToInboundSend()` in `src/drivers/inbound` for a complete example that
preserves threading headers and attachments.

### 3. Inbound delivery (required for receiving)

Wherever you currently receive mail (webhook, SES S3 event, Cloudflare Email
Worker), push it into the adapter:

```ts
await adapter.deliver(mailboxAddress, rawMimeBytes);
```

The engine threads it, applies the user's Gmail filters, assigns
INBOX/UNREAD, records history, and fires `users.watch` notifications.

### 4. OAuth (`authenticate` hook)

You issue tokens; the adapter enforces Gmail scopes per method:

```ts
const adapter = createGmailAdapter({
  driver,
  authenticate: async (req) => {
    const token = req.headers.get("authorization")?.replace(/^Bearer /i, "");
    const grant = await myOAuth.introspect(token);
    if (!grant) return null; // -> Google-shaped 401
    return { emailAddress: grant.mailbox, scopes: grant.scopes };
  },
});
```

Issue the standard Gmail scope URLs (`https://mail.google.com/`,
`.../gmail.readonly`, `.../gmail.send`, `.../gmail.modify`,
`.../gmail.metadata`, `.../gmail.settings.basic`, ...) so existing client code
requesting Gmail scopes maps 1:1.

## Provider recipes

### Inbound (inbound.new)

Shipping in-repo: `gmail-adapter/inbound`.

```ts
import { createInboundDriver, handleInboundWebhook } from "gmail-adapter/inbound";
import { SqliteStore } from "gmail-adapter/sqlite";

const driver = createInboundDriver({ apiKey, store: new SqliteStore("mail.db") });
const adapter = createGmailAdapter({ driver, authenticate });

// Next.js route receiving Inbound's email.received webhook:
export async function POST(req: Request) {
  await handleInboundWebhook(adapter, await req.json());
  return Response.json({ ok: true });
}
```

Deploying inside Inbound's own infrastructure instead: keep `InboundTransport`
(or call SES directly), implement `Store` over Drizzle/Postgres, and ingest at
the point where `structuredEmails.rawContent` is written. Inbound's IMAP
folder tables can be projected into labels later via a Store view.

### Cloudflare Email + Workers

- **Store**: D1 (docs + counters) + R2 (blobs) — or Durable Objects with SQLite.
- **Transport**: MailChannels / your outbound partner, raw MIME passthrough.
- **Delivery**: an [Email Worker](https://developers.cloudflare.com/email-routing/email-workers/)
  receives the message; call `adapter.deliver(message.to, rawBytes)`.
- **Serve**: `export default { fetch: adapter.fetch }` — the core is
  fetch-native and has zero Node dependencies.

### Resend

Resend is send-only plus inbound webhooks:

- **Transport**: `POST https://api.resend.com/emails` — decompose raw MIME the
  same way `rawToInboundSend` does.
- **Delivery**: Resend inbound webhooks -> `adapter.deliver()`.
- **Store**: your own Postgres/SQLite.

## Compatibility discipline

- Do not hand-edit `src/generated/*` — regenerate from the discovery doc.
- Run the conformance suite (`bun test test/conformance`) against your
  deployment habits; it includes Google's official client.
- Divergences from live Gmail are tracked in [COMPAT.md](COMPAT.md). If you
  find a new one, add it there with a test.
