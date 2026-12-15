/**
 * Minimal runnable example: Gmail-compatible API over SQLite, one dev token.
 *
 *   bun examples/serve.ts
 *
 * Then:
 *   curl -H 'Authorization: Bearer dev-token' \
 *     http://localhost:8790/gmail/v1/users/me/profile
 *
 * Or with the official client:
 *   const gmail = google.gmail({ version: "v1", rootUrl: "http://localhost:8790",
 *                                headers: { authorization: "Bearer dev-token" } });
 */

import { createGmailAdapter, staticTokens } from "../src";
import { SqliteStore } from "../src/drivers/sqlite";
import { MemoryNotifications, MemoryTransport } from "../src/drivers/memory";
import { composeMime } from "../src/core/mime/build";

const MAILBOX = "demo@example.com";

const adapter = createGmailAdapter({
  driver: {
    store: new SqliteStore("example-mail.db"),
    transport: new MemoryTransport(), // swap for a real Transport
    notifications: new MemoryNotifications(),
  },
  authenticate: staticTokens({
    "dev-token": {
      emailAddress: MAILBOX,
      scopes: [
        "https://mail.google.com/",
        "https://www.googleapis.com/auth/gmail.settings.basic",
        "https://www.googleapis.com/auth/gmail.settings.sharing",
      ],
    },
  }),
});

// Seed one message so the mailbox isn't empty.
await adapter.deliver(
  MAILBOX,
  composeMime({
    from: "Welcome Bot <hello@gmail-adapter.dev>",
    to: MAILBOX,
    subject: "Your Gmail-compatible mailbox is live",
    text: "Query me with any Gmail client. Try q=is:unread",
    html: "<p>Query me with any Gmail client. Try <code>q=is:unread</code></p>",
  }),
);

const server = Bun.serve({ port: 8790, fetch: adapter.fetch });
console.log(`Gmail v1 surface listening on http://localhost:${server.port}`);
console.log(`  curl -H 'Authorization: Bearer dev-token' http://localhost:${server.port}/gmail/v1/users/me/messages`);
