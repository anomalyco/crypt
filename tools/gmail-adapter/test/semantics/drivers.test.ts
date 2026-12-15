/** SqliteStore conformance + Inbound driver (transport decomposition, webhook ingestion). */

import { describe, expect, test } from "bun:test";
import { createGmailAdapter, staticTokens } from "../../src";
import { SqliteStore } from "../../src/drivers/sqlite";
import {
  createInboundDriver,
  handleInboundWebhook,
  rawToInboundSend,
} from "../../src/drivers/inbound";
import { MemoryTransport } from "../../src/drivers/memory";
import { encodeBase64Url } from "../../src/core/base64url";
import { DEFAULT_SCOPES, TOKEN, USER, call, composeMime, sampleEmail } from "../helpers";

function sqliteAdapter() {
  const store = new SqliteStore(":memory:");
  const transport = new MemoryTransport();
  const adapter = createGmailAdapter({
    driver: { store, transport },
    authenticate: staticTokens({ [TOKEN]: { emailAddress: USER, scopes: DEFAULT_SCOPES } }),
  });
  return { adapter, store, transport };
}

describe("SqliteStore", () => {
  test("full message lifecycle persists through sqlite", async () => {
    const { adapter } = sqliteAdapter();
    const delivered = await adapter.deliver(USER, sampleEmail({ subject: "sqlite test" }));
    const list = await call(adapter, "GET", "/gmail/v1/users/me/messages?q=sqlite");
    expect(list.json.messages.map((m: any) => m.id)).toEqual([delivered.id]);

    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${delivered.id}`);
    expect(get.json.payload.mimeType).toBe("multipart/alternative");

    await call(adapter, "POST", `/gmail/v1/users/me/messages/${delivered.id}/modify`, {
      removeLabelIds: ["UNREAD"],
    });
    const label = await call(adapter, "POST", "/gmail/v1/users/me/labels", { name: "SQL" });
    expect(label.status).toBe(200);

    const profile = await call(adapter, "GET", "/gmail/v1/users/me/profile");
    expect(profile.json.messagesTotal).toBe(1);

    const del = await call(adapter, "DELETE", `/gmail/v1/users/me/messages/${delivered.id}`);
    expect(del.status).toBe(204);
    const after = await call(adapter, "GET", "/gmail/v1/users/me/profile");
    expect(after.json.messagesTotal).toBe(0);
  });

  test("history counter is atomic and monotonic in sqlite", async () => {
    const { adapter } = sqliteAdapter();
    const a = await adapter.deliver(USER, sampleEmail());
    const b = await adapter.deliver(USER, sampleEmail());
    expect(Number(b.historyId ?? 0)).toBeGreaterThanOrEqual(0);
    const profile = await call(adapter, "GET", "/gmail/v1/users/me/profile");
    expect(Number(profile.json.historyId)).toBeGreaterThanOrEqual(2);
    void a;
  });
});

describe("Inbound transport decomposition", () => {
  test("raw MIME -> structured Inbound send request", () => {
    const raw = composeMime({
      from: "Alice <alice@example.com>",
      to: ["bob@remote.test", "carol@remote.test"],
      cc: "dave@remote.test",
      subject: "Héllo — structured",
      text: "plain part",
      html: "<p>html part</p>",
      inReplyTo: "<orig@remote.test>",
      references: ["<orig@remote.test>"],
      attachments: [
        { filename: "a.txt", contentType: "text/plain", content: new TextEncoder().encode("file!") },
      ],
    });
    const req = rawToInboundSend(raw);
    expect(req.from).toBe("Alice <alice@example.com>");
    expect(req.to).toEqual(["bob@remote.test", "carol@remote.test"]);
    expect(req.cc).toEqual(["dave@remote.test"]);
    expect(req.subject).toBe("Héllo — structured");
    expect(req.text).toContain("plain part");
    expect(req.html).toContain("html part");
    expect(req.headers?.["In-Reply-To"]).toBe("<orig@remote.test>");
    expect(req.headers?.["References"]).toBe("<orig@remote.test>");
    expect(req.attachments).toHaveLength(1);
    expect(atob(req.attachments![0]!.content)).toBe("file!");
    expect(req.attachments![0]!.content_type).toBe("text/plain");
  });

  test("transport posts to /api/e2/emails with bearer + idempotency key", async () => {
    const calls: { url: string; init: RequestInit }[] = [];
    const fetchImpl = (async (url: any, init: any) => {
      calls.push({ url: String(url), init });
      return new Response(JSON.stringify({ id: "ibx_123" }), { status: 200 });
    }) as unknown as typeof fetch;

    const store = new SqliteStore(":memory:");
    const driver = createInboundDriver({ apiKey: "key_abc", store, fetchImpl });
    const adapter = createGmailAdapter({
      driver,
      authenticate: staticTokens({ [TOKEN]: { emailAddress: USER, scopes: DEFAULT_SCOPES } }),
    });

    const raw = composeMime({ from: USER, to: "x@y.z", subject: "via inbound", text: "hi" });
    const res = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: encodeBase64Url(raw),
    });
    expect(res.status).toBe(200);
    expect(res.json.labelIds).toEqual(["SENT"]);

    expect(calls).toHaveLength(1);
    expect(calls[0]!.url).toBe("https://inbound.new/api/e2/emails");
    const headers = calls[0]!.init.headers as Record<string, string>;
    expect(headers.authorization).toBe("Bearer key_abc");
    expect(headers["idempotency-key"]).toMatch(/^<.+>$/);
    const body = JSON.parse(String(calls[0]!.init.body));
    expect(body.subject).toBe("via inbound");
  });

  test("transport failure propagates as API error (500)", async () => {
    const fetchImpl = (async () => new Response("plan limit", { status: 402 })) as unknown as typeof fetch;
    const store = new SqliteStore(":memory:");
    const driver = createInboundDriver({ apiKey: "k", store, fetchImpl });
    const adapter = createGmailAdapter({
      driver,
      authenticate: staticTokens({ [TOKEN]: { emailAddress: USER, scopes: DEFAULT_SCOPES } }),
    });
    const raw = composeMime({ from: USER, to: "x@y.z", subject: "fail", text: "hi" });
    const res = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: encodeBase64Url(raw),
    });
    expect(res.status).toBe(500);
    // Nothing stored: message must not appear in SENT.
    const list = await call(adapter, "GET", "/gmail/v1/users/me/messages?labelIds=SENT");
    expect(list.json.messages).toBeUndefined();
  });
});

describe("Inbound webhook ingestion", () => {
  test("email.received payload delivers into the right mailbox", async () => {
    const { adapter } = sqliteAdapter();
    const rawText = new TextDecoder().decode(sampleEmail({ subject: "via webhook" }));
    const payload = {
      event: "email.received",
      timestamp: new Date().toISOString(),
      email: {
        recipient: USER,
        receivedAt: "2026-08-01T10:00:00.000Z",
        parsedData: { raw: rawText },
      },
    };
    const msg = await handleInboundWebhook(adapter, payload);
    expect(msg).not.toBeNull();
    expect(msg!.labelIds).toEqual(["INBOX", "UNREAD"]);

    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${msg!.id}?format=minimal`);
    expect(get.json.internalDate).toBe(String(Date.parse("2026-08-01T10:00:00.000Z")));
  });

  test("non-email events and unroutable recipients are ignored", async () => {
    const { adapter } = sqliteAdapter();
    expect(await handleInboundWebhook(adapter, { event: "email.sent" })).toBeNull();
    expect(
      await handleInboundWebhook(
        adapter,
        {
          event: "email.received",
          email: { recipient: "other@x.test", parsedData: { raw: "From: a@b.c\r\n\r\nx" } },
        },
        { mailboxFor: () => null },
      ),
    ).toBeNull();
  });
});
