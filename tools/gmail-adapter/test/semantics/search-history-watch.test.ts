/** q= search grammar, history.list, profile, watch, batch endpoint, fields mask. */

import { describe, expect, test } from "bun:test";
import { USER, TOKEN, call, composeMime, makeAdapter, sampleEmail } from "../helpers";
import { encodeBase64Url } from "../../src/core/base64url";

describe("search (q=)", () => {
  async function seed(adapter: any) {
    const a = await adapter.deliver(
      USER,
      sampleEmail({
        from: "Alice Smith <alice@corp.test>",
        subject: "Invoice #42",
        text: "Please find the invoice attached. Total: $100",
      }),
    );
    const b = await adapter.deliver(
      USER,
      composeMime({
        from: "bob@remote.test",
        to: USER,
        subject: "Vacation photos",
        text: "photos from the trip",
        attachments: [{ filename: "beach.jpg", contentType: "image/jpeg", content: new Uint8Array(2000) }],
      }),
    );
    return { a, b };
  }

  const q = (adapter: any, query: string) =>
    call(adapter, "GET", `/gmail/v1/users/me/messages?q=${encodeURIComponent(query)}`);

  test("from:", async () => {
    const { adapter } = makeAdapter();
    const { a } = await seed(adapter);
    const res = await q(adapter, "from:alice@corp.test");
    expect(res.json.messages.map((m: any) => m.id)).toEqual([a.id]);
  });

  test("subject: with phrase", async () => {
    const { adapter } = makeAdapter();
    const { a } = await seed(adapter);
    const res = await q(adapter, 'subject:"Invoice #42"');
    expect(res.json.messages.map((m: any) => m.id)).toEqual([a.id]);
  });

  test("body text search", async () => {
    const { adapter } = makeAdapter();
    await seed(adapter);
    const res = await q(adapter, "trip");
    expect(res.json.messages).toHaveLength(1);
  });

  test("has:attachment and filename:", async () => {
    const { adapter } = makeAdapter();
    const { b } = await seed(adapter);
    const res = await q(adapter, "has:attachment");
    expect(res.json.messages.map((m: any) => m.id)).toEqual([b.id]);
    const res2 = await q(adapter, "filename:jpg");
    expect(res2.json.messages.map((m: any) => m.id)).toEqual([b.id]);
  });

  test("negation and OR", async () => {
    const { adapter } = makeAdapter();
    const { a, b } = await seed(adapter);
    const neg = await q(adapter, "-from:alice@corp.test");
    expect(neg.json.messages.map((m: any) => m.id)).toEqual([b.id]);
    const or = await q(adapter, "subject:invoice OR subject:vacation");
    expect(or.json.messages).toHaveLength(2);
    void a;
  });

  test("brace OR group and parentheses", async () => {
    const { adapter } = makeAdapter();
    await seed(adapter);
    const braces = await q(adapter, "{subject:invoice subject:vacation}");
    expect(braces.json.messages).toHaveLength(2);
    const parens = await q(adapter, "(from:alice@corp.test subject:invoice)");
    expect(parens.json.messages).toHaveLength(1);
  });

  test("is:unread / is:read / in:inbox", async () => {
    const { adapter } = makeAdapter();
    const { a, b } = await seed(adapter);
    await call(adapter, "POST", `/gmail/v1/users/me/messages/${a.id}/modify`, {
      removeLabelIds: ["UNREAD"],
    });
    const unread = await q(adapter, "is:unread");
    expect(unread.json.messages.map((m: any) => m.id)).toEqual([b.id]);
    const read = await q(adapter, "is:read");
    expect(read.json.messages.map((m: any) => m.id)).toEqual([a.id]);
    const inbox = await q(adapter, "in:inbox");
    expect(inbox.json.messages).toHaveLength(2);
  });

  test("label: with user label name", async () => {
    const { adapter } = makeAdapter();
    const { a } = await seed(adapter);
    const created = await call(adapter, "POST", "/gmail/v1/users/me/labels", { name: "My Label" });
    await call(adapter, "POST", `/gmail/v1/users/me/messages/${a.id}/modify`, {
      addLabelIds: [created.json.id],
    });
    const res = await q(adapter, "label:my-label");
    expect(res.json.messages.map((m: any) => m.id)).toEqual([a.id]);
  });

  test("rfc822msgid:", async () => {
    const { adapter } = makeAdapter();
    const msgId = "<needle-1@remote.test>";
    const m = await adapter.deliver(USER, sampleEmail({ messageId: msgId }));
    await seed(adapter);
    const res = await q(adapter, `rfc822msgid:${msgId}`);
    expect(res.json.messages.map((x: any) => x.id)).toEqual([m.id]);
  });

  test("larger:/smaller:", async () => {
    const { adapter } = makeAdapter();
    const { b } = await seed(adapter);
    const res = await q(adapter, "larger:2k");
    expect(res.json.messages.map((m: any) => m.id)).toEqual([b.id]);
  });

  test("in:trash only returns trash", async () => {
    const { adapter } = makeAdapter();
    const { a } = await seed(adapter);
    await call(adapter, "POST", `/gmail/v1/users/me/messages/${a.id}/trash`);
    const res = await q(adapter, "in:trash");
    expect(res.json.messages.map((m: any) => m.id)).toEqual([a.id]);
  });
});

describe("history", () => {
  test("history.list replays changes since startHistoryId", async () => {
    const { adapter } = makeAdapter();
    const first = await adapter.deliver(USER, sampleEmail());
    const profile = await call(adapter, "GET", "/gmail/v1/users/me/profile");
    const checkpoint = profile.json.historyId;

    const second = await adapter.deliver(USER, sampleEmail());
    await call(adapter, "POST", `/gmail/v1/users/me/messages/${first.id}/modify`, {
      removeLabelIds: ["UNREAD"],
    });
    await call(adapter, "DELETE", `/gmail/v1/users/me/messages/${second.id}`);

    const hist = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/history?startHistoryId=${checkpoint}`,
    );
    expect(hist.status).toBe(200);
    const kinds = hist.json.history.map((h: any) =>
      h.messagesAdded ? "added" : h.messagesDeleted ? "deleted" : h.labelsAdded ? "l+" : "l-",
    );
    expect(kinds).toEqual(["added", "l-", "deleted"]);
    const labelRemoved = hist.json.history[1];
    expect(labelRemoved.labelsRemoved[0].labelIds).toEqual(["UNREAD"]);
    expect(labelRemoved.labelsRemoved[0].message.id).toBe(first.id);
  });

  test("historyTypes filter", async () => {
    const { adapter } = makeAdapter();
    const first = await adapter.deliver(USER, sampleEmail());
    const start = (await call(adapter, "GET", "/gmail/v1/users/me/profile")).json.historyId;
    await adapter.deliver(USER, sampleEmail());
    await call(adapter, "POST", `/gmail/v1/users/me/messages/${first.id}/modify`, {
      removeLabelIds: ["UNREAD"],
    });
    const hist = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/history?startHistoryId=${start}&historyTypes=labelRemoved`,
    );
    expect(hist.json.history).toHaveLength(1);
    expect(hist.json.history[0].labelsRemoved).toBeDefined();
  });

  test("omitted startHistoryId -> 400 (documented as required)", async () => {
    const { adapter } = makeAdapter();
    const res = await call(adapter, "GET", "/gmail/v1/users/me/history");
    expect(res.status).toBe(400);
    expect(res.json.error.message).toContain("startHistoryId");
  });

  test("future startHistoryId -> 404", async () => {
    const { adapter } = makeAdapter();
    await adapter.deliver(USER, sampleEmail());
    const res = await call(adapter, "GET", "/gmail/v1/users/me/history?startHistoryId=999999");
    expect(res.status).toBe(404);
  });
});

describe("profile and watch", () => {
  test("getProfile counts messages and threads", async () => {
    const { adapter } = makeAdapter();
    await adapter.deliver(USER, sampleEmail());
    await adapter.deliver(USER, sampleEmail());
    const res = await call(adapter, "GET", "/gmail/v1/users/me/profile");
    expect(res.json.emailAddress).toBe(USER);
    expect(res.json.messagesTotal).toBe(2);
    expect(res.json.threadsTotal).toBe(2);
    expect(res.json.historyId).toBeString();
  });

  test("watch stores subscription and publishes on change; stop ends it", async () => {
    const { adapter, driver } = makeAdapter();
    const watch = await call(adapter, "POST", "/gmail/v1/users/me/watch", {
      topicName: "projects/p/topics/t",
    });
    expect(watch.status).toBe(200);
    expect(watch.json.historyId).toBeString();
    expect(Number(watch.json.expiration)).toBeGreaterThan(Date.now());

    await adapter.deliver(USER, sampleEmail());
    expect(driver.notifications.published.length).toBeGreaterThan(0);
    expect(driver.notifications.published[0]!.topicName).toBe("projects/p/topics/t");
    expect(driver.notifications.published[0]!.notification.emailAddress).toBe(USER);

    const count = driver.notifications.published.length;
    const stop = await call(adapter, "POST", "/gmail/v1/users/me/stop");
    expect(stop.status).toBe(204);
    await adapter.deliver(USER, sampleEmail());
    expect(driver.notifications.published.length).toBe(count);
  });

  test("watch without topicName -> 400", async () => {
    const { adapter } = makeAdapter();
    const res = await call(adapter, "POST", "/gmail/v1/users/me/watch", {});
    expect(res.status).toBe(400);
  });
});

describe("fields mask", () => {
  test("messages.get with fields=id,labelIds", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const res = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/messages/${id}?fields=id,labelIds`,
    );
    expect(Object.keys(res.json).sort()).toEqual(["id", "labelIds"]);
  });

  test("nested mask messages.list fields=messages/id", async () => {
    const { adapter } = makeAdapter();
    await adapter.deliver(USER, sampleEmail());
    const res = await call(adapter, "GET", "/gmail/v1/users/me/messages?fields=messages/id");
    expect(res.json.messages[0]).toEqual({ id: res.json.messages[0].id });
    expect(res.json.resultSizeEstimate).toBeUndefined();
  });

  test("paren group payload(headers)", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const res = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/messages/${id}?fields=payload(mimeType)`,
    );
    expect(res.json).toEqual({ payload: { mimeType: "multipart/alternative" } });
  });
});

describe("batch endpoint", () => {
  test("multipart/mixed batch executes parts and returns per-part responses", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const boundary = "batch_test_1";
    const part = (cid: string, line: string) =>
      [
        `--${boundary}`,
        "Content-Type: application/http",
        `Content-ID: <${cid}>`,
        "",
        line,
        "",
        "",
      ].join("\r\n");
    const body =
      part("item1", "GET /gmail/v1/users/me/profile HTTP/1.1") +
      part("item2", `GET /gmail/v1/users/me/messages/${id}?format=minimal HTTP/1.1`) +
      part("item3", "GET /gmail/v1/users/me/messages/nope HTTP/1.1") +
      `--${boundary}--`;

    const res = await adapter.fetch(
      new Request("https://gmail.googleapis.com/batch/gmail/v1", {
        method: "POST",
        headers: {
          authorization: `Bearer ${TOKEN}`,
          "content-type": `multipart/mixed; boundary=${boundary}`,
        },
        body,
      }),
    );
    expect(res.status).toBe(200);
    const text = await res.text();
    expect(text).toContain("Content-ID: <response-item1>");
    expect(text).toContain(`"emailAddress": "${USER}"`);
    expect(text).toContain("HTTP/1.1 200 OK");
    expect(text).toContain("HTTP/1.1 404");
    expect(text).toContain('"id": "' + id + '"');
  });

  test("batch part with body (POST modify)", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const boundary = "batch_test_2";
    const body =
      [
        `--${boundary}`,
        "Content-Type: application/http",
        "Content-ID: <mod1>",
        "",
        `POST /gmail/v1/users/me/messages/${id}/modify HTTP/1.1`,
        "Content-Type: application/json",
        "",
        JSON.stringify({ removeLabelIds: ["UNREAD"] }),
        "",
      ].join("\r\n") + `\r\n--${boundary}--`;

    const res = await adapter.fetch(
      new Request("https://gmail.googleapis.com/batch/gmail/v1", {
        method: "POST",
        headers: {
          authorization: `Bearer ${TOKEN}`,
          "content-type": `multipart/mixed; boundary=${boundary}`,
        },
        body,
      }),
    );
    const text = await res.text();
    expect(text).toContain("HTTP/1.1 200");
    const check = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}?format=minimal`);
    expect(check.json.labelIds).not.toContain("UNREAD");
  });
});

describe("metadata scope restrictions", () => {
  test("metadata-only scope cannot use format=full or raw", async () => {
    const { adapter } = makeAdapter(["https://www.googleapis.com/auth/gmail.metadata"]);
    // Need to seed via a full-scope adapter sharing the driver — use deliver directly.
    const { id } = await adapter.deliver(USER, sampleEmail());
    const full = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}`);
    expect(full.status).toBe(403);
    expect(full.json.error.message).toContain("Metadata scope");
    const raw = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}?format=raw`);
    expect(raw.status).toBe(403);
    const meta = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}?format=metadata`);
    expect(meta.status).toBe(200);
  });
});
