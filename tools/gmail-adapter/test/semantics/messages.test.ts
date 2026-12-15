/** Gmail message lifecycle semantics: deliver, get formats, send, modify, trash, delete. */

import { describe, expect, test } from "bun:test";
import { decodeBase64Url, encodeBase64Url } from "../../src/core/base64url";
import { USER, call, composeMime, makeAdapter, sampleEmail } from "../helpers";

describe("delivery and retrieval", () => {
  test("deliver -> list -> get full payload tree", async () => {
    const { adapter } = makeAdapter();
    const delivered = await adapter.deliver(USER, sampleEmail());
    expect(delivered.labelIds).toEqual(["INBOX", "UNREAD"]);

    const list = await call(adapter, "GET", "/gmail/v1/users/me/messages");
    expect(list.status).toBe(200);
    expect(list.json.messages).toHaveLength(1);
    expect(list.json.messages[0]).toEqual({ id: delivered.id, threadId: delivered.threadId });
    expect(list.json.resultSizeEstimate).toBe(1);

    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${delivered.id}`);
    expect(get.status).toBe(200);
    const msg = get.json;
    expect(msg.id).toBe(delivered.id);
    expect(msg.threadId).toBe(delivered.threadId);
    expect(msg.labelIds).toEqual(["INBOX", "UNREAD"]);
    expect(msg.snippet).toContain("plain text body");
    expect(typeof msg.internalDate).toBe("string");
    expect(msg.sizeEstimate).toBeGreaterThan(100);
    expect(msg.historyId).toBeString();

    // multipart/alternative tree
    expect(msg.payload.partId).toBe("");
    expect(msg.payload.mimeType).toBe("multipart/alternative");
    expect(msg.payload.filename).toBe("");
    expect(msg.payload.body).toEqual({ size: 0 });
    expect(msg.payload.parts).toHaveLength(2);
    const [plain, html] = msg.payload.parts;
    expect(plain.partId).toBe("0");
    expect(plain.mimeType).toBe("text/plain");
    expect(new TextDecoder().decode(decodeBase64Url(plain.body.data))).toContain(
      "plain text body",
    );
    expect(html.partId).toBe("1");
    expect(html.mimeType).toBe("text/html");
    const subject = msg.payload.headers.find((h: any) => h.name === "Subject");
    expect(subject.value).toBe("Hello world");
  });

  test("format=raw roundtrips the exact original bytes", async () => {
    const { adapter } = makeAdapter();
    const raw = sampleEmail();
    const { id } = await adapter.deliver(USER, raw);
    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}?format=raw`);
    expect(get.json.raw).toBe(encodeBase64Url(raw));
    expect(get.json.payload).toBeUndefined();
  });

  test("format=minimal omits payload and raw", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}?format=minimal`);
    expect(get.json.payload).toBeUndefined();
    expect(get.json.raw).toBeUndefined();
    expect(get.json.labelIds).toEqual(["INBOX", "UNREAD"]);
  });

  test("format=metadata with metadataHeaders filters headers", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const get = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/messages/${id}?format=metadata&metadataHeaders=Subject&metadataHeaders=From`,
    );
    const names = get.json.payload.headers.map((h: any) => h.name).sort();
    expect(names).toEqual(["From", "Subject"]);
    expect(get.json.payload.parts).toBeUndefined();
    expect(get.json.payload.body).toEqual({ size: 0 });
  });

  test("RFC 2047 subject is decoded in payload headers", async () => {
    const { adapter } = makeAdapter();
    const raw = new TextEncoder().encode(
      [
        "From: bob@remote.test",
        `To: ${USER}`,
        "Subject: =?UTF-8?B?SMOpbGxvIPCfjIc=?=",
        "Date: Mon, 10 Aug 2026 10:00:00 +0000",
        "Content-Type: text/plain",
        "",
        "hi",
      ].join("\r\n"),
    );
    const { id } = await adapter.deliver(USER, raw);
    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}`);
    const subject = get.json.payload.headers.find((h: any) => h.name === "Subject");
    expect(subject.value).toBe("Héllo 🌇");
  });
});

describe("attachments", () => {
  test("attachment part exposes attachmentId; attachments.get returns the bytes", async () => {
    const { adapter } = makeAdapter();
    const fileBytes = new TextEncoder().encode("PDF-ish content here");
    const raw = composeMime({
      from: "bob@remote.test",
      to: USER,
      subject: "with attachment",
      text: "see attached",
      attachments: [{ filename: "doc.pdf", contentType: "application/pdf", content: fileBytes }],
    });
    const { id } = await adapter.deliver(USER, raw);
    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}`);
    expect(get.json.payload.mimeType).toBe("multipart/mixed");
    const att = get.json.payload.parts[1];
    expect(att.filename).toBe("doc.pdf");
    expect(att.mimeType).toBe("application/pdf");
    expect(att.body.attachmentId).toBeString();
    expect(att.body.size).toBe(fileBytes.length);
    expect(att.body.data).toBeUndefined();

    const attRes = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/messages/${id}/attachments/${att.body.attachmentId}`,
    );
    expect(attRes.status).toBe(200);
    expect(attRes.json.size).toBe(fileBytes.length);
    expect(new TextDecoder().decode(decodeBase64Url(attRes.json.data))).toBe(
      "PDF-ish content here",
    );
  });
});

describe("sending", () => {
  test("messages.send delivers via transport, labels SENT, assigns Message-ID", async () => {
    const { adapter, driver } = makeAdapter();
    const raw = composeMime({ from: USER, to: "dest@remote.test", subject: "Hi", text: "yo" });
    const send = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: encodeBase64Url(raw),
    });
    expect(send.status).toBe(200);
    expect(send.json.labelIds).toEqual(["SENT"]);
    expect(send.json.id).toBeString();
    expect(send.json.threadId).toBeString();

    expect(driver.transport.sent).toHaveLength(1);
    const sent = driver.transport.sent[0]!;
    expect(sent.from).toBe(USER);
    expect(sent.to).toEqual(["dest@remote.test"]);
    expect(sent.messageId).toMatch(/^<.+@.+>$/);
  });

  test("send without recipients -> 400", async () => {
    const { adapter } = makeAdapter();
    const raw = composeMime({ from: USER, subject: "no dest", text: "x" });
    const send = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: encodeBase64Url(raw),
    });
    expect(send.status).toBe(400);
    expect(send.json.error.message).toContain("Recipient address required");
  });

  test("send with invalid threadId -> 400 Invalid thread_id", async () => {
    const { adapter } = makeAdapter();
    const raw = composeMime({ from: USER, to: "a@b.c", subject: "t", text: "x" });
    const send = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: encodeBase64Url(raw),
      threadId: "deadbeef",
    });
    expect(send.status).toBe(400);
    expect(send.json.error.message).toBe("Invalid thread_id");
  });

  test("reply with References threads automatically", async () => {
    const { adapter } = makeAdapter();
    const msgId = "<original-123@remote.test>";
    const original = await adapter.deliver(USER, sampleEmail({ messageId: msgId }));
    const reply = composeMime({
      from: USER,
      to: "bob@remote.test",
      subject: "Re: Hello world",
      text: "replying",
      inReplyTo: msgId,
      references: [msgId],
    });
    const send = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: encodeBase64Url(reply),
    });
    expect(send.json.threadId).toBe(original.threadId);
  });

  test("media upload: POST /upload with message/rfc822 body", async () => {
    const { adapter, driver } = makeAdapter();
    const raw = composeMime({ from: USER, to: "x@y.z", subject: "up", text: "body" });
    const res = await call(adapter, "POST", "/upload/gmail/v1/users/me/messages/send", undefined, {
      headers: { "content-type": "message/rfc822" },
      rawBody: raw,
    });
    expect(res.status).toBe(200);
    expect(res.json.labelIds).toEqual(["SENT"]);
    expect(driver.transport.sent).toHaveLength(1);
  });
});

describe("mutations", () => {
  test("modify add/remove labels", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const mod = await call(adapter, "POST", `/gmail/v1/users/me/messages/${id}/modify`, {
      addLabelIds: ["STARRED"],
      removeLabelIds: ["UNREAD"],
    });
    expect(mod.status).toBe(200);
    expect(mod.json.labelIds.sort()).toEqual(["INBOX", "STARRED"]);
  });

  test("modify with unknown label -> 400 Invalid label", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const mod = await call(adapter, "POST", `/gmail/v1/users/me/messages/${id}/modify`, {
      addLabelIds: ["Label_999"],
    });
    expect(mod.status).toBe(400);
    expect(mod.json.error.message).toBe("Invalid label: Label_999");
  });

  test("modify cannot apply SENT or DRAFT", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    for (const label of ["SENT", "DRAFT"]) {
      const mod = await call(adapter, "POST", `/gmail/v1/users/me/messages/${id}/modify`, {
        addLabelIds: [label],
      });
      expect(mod.status).toBe(400);
    }
  });

  test("trash removes INBOX and adds TRASH; untrash removes TRASH", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const trash = await call(adapter, "POST", `/gmail/v1/users/me/messages/${id}/trash`);
    expect(trash.json.labelIds).not.toContain("INBOX");
    expect(trash.json.labelIds).toContain("TRASH");

    // Trashed messages are hidden from default list
    const list = await call(adapter, "GET", "/gmail/v1/users/me/messages");
    expect(list.json.messages).toBeUndefined();
    const listWith = await call(
      adapter,
      "GET",
      "/gmail/v1/users/me/messages?includeSpamTrash=true",
    );
    expect(listWith.json.messages).toHaveLength(1);

    const untrash = await call(adapter, "POST", `/gmail/v1/users/me/messages/${id}/untrash`);
    expect(untrash.json.labelIds).not.toContain("TRASH");
  });

  test("delete is permanent -> 204 then 404", async () => {
    const { adapter } = makeAdapter();
    const { id } = await adapter.deliver(USER, sampleEmail());
    const del = await call(adapter, "DELETE", `/gmail/v1/users/me/messages/${id}`);
    expect(del.status).toBe(204);
    const get = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}`);
    expect(get.status).toBe(404);
  });

  test("batchDelete and batchModify", async () => {
    const { adapter } = makeAdapter();
    const a = await adapter.deliver(USER, sampleEmail());
    const b = await adapter.deliver(USER, sampleEmail());
    const mod = await call(adapter, "POST", "/gmail/v1/users/me/messages/batchModify", {
      ids: [a.id, b.id],
      removeLabelIds: ["UNREAD"],
    });
    expect(mod.status).toBe(204);
    const getA = await call(adapter, "GET", `/gmail/v1/users/me/messages/${a.id}?format=minimal`);
    expect(getA.json.labelIds).not.toContain("UNREAD");

    const del = await call(adapter, "POST", "/gmail/v1/users/me/messages/batchDelete", {
      ids: [a.id, b.id],
    });
    expect(del.status).toBe(204);
    const list = await call(adapter, "GET", "/gmail/v1/users/me/messages");
    expect(list.json.messages).toBeUndefined();
  });
});

describe("insert and import", () => {
  test("messages.insert stores without sending", async () => {
    const { adapter, driver } = makeAdapter();
    const raw = composeMime({ from: "x@y.z", to: USER, subject: "ins", text: "b" });
    const res = await call(adapter, "POST", "/gmail/v1/users/me/messages", {
      raw: encodeBase64Url(raw),
      labelIds: ["INBOX"],
    });
    expect(res.status).toBe(200);
    expect(res.json.labelIds).toEqual(["INBOX"]);
    expect(driver.transport.sent).toHaveLength(0);
  });

  test("messages.import uses Date header for internalDate by default", async () => {
    const { adapter } = makeAdapter();
    const raw = composeMime({
      from: "x@y.z",
      to: USER,
      subject: "imp",
      text: "b",
      date: new Date("2020-05-01T12:00:00Z"),
    });
    const res = await call(adapter, "POST", "/gmail/v1/users/me/messages/import", {
      raw: encodeBase64Url(raw),
    });
    expect(res.status).toBe(200);
    const get = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/messages/${res.json.id}?format=minimal`,
    );
    expect(get.json.internalDate).toBe(String(Date.parse("2020-05-01T12:00:00Z")));
  });
});

describe("pagination", () => {
  test("maxResults + nextPageToken walk the full set", async () => {
    const { adapter } = makeAdapter();
    for (let i = 0; i < 7; i++) {
      await adapter.deliver(USER, sampleEmail({ subject: `msg ${i}` }));
    }
    const seen: string[] = [];
    let pageToken = "";
    for (;;) {
      const page = await call(
        adapter,
        "GET",
        `/gmail/v1/users/me/messages?maxResults=3${pageToken ? `&pageToken=${encodeURIComponent(pageToken)}` : ""}`,
      );
      for (const m of page.json.messages ?? []) seen.push(m.id);
      if (!page.json.nextPageToken) break;
      pageToken = page.json.nextPageToken;
    }
    expect(seen).toHaveLength(7);
    expect(new Set(seen).size).toBe(7);
  });
});
