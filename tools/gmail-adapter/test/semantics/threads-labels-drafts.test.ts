/** Thread, label, and draft semantics. */

import { describe, expect, test } from "bun:test";
import { encodeBase64Url } from "../../src/core/base64url";
import { USER, call, composeMime, makeAdapter, sampleEmail } from "../helpers";

describe("threads", () => {
  async function makeThread(adapter: any) {
    const msgId = "<t1@remote.test>";
    const first = await adapter.deliver(USER, sampleEmail({ messageId: msgId, subject: "Topic" }));
    const second = await adapter.deliver(
      USER,
      sampleEmail({
        messageId: "<t2@remote.test>",
        subject: "Re: Topic",
        inReplyTo: msgId,
        references: [msgId],
      }),
    );
    expect(second.threadId).toBe(first.threadId);
    return { first, second };
  }

  test("threads.get returns messages in chronological order", async () => {
    const { adapter } = makeAdapter();
    const { first, second } = await makeThread(adapter);
    const get = await call(adapter, "GET", `/gmail/v1/users/me/threads/${first.threadId}`);
    expect(get.status).toBe(200);
    expect(get.json.id).toBe(first.threadId);
    expect(get.json.messages.map((m: any) => m.id)).toEqual([first.id, second.id]);
    expect(get.json.messages[0].payload).toBeDefined();
  });

  test("threads.get format=metadata", async () => {
    const { adapter } = makeAdapter();
    const { first } = await makeThread(adapter);
    const get = await call(
      adapter,
      "GET",
      `/gmail/v1/users/me/threads/${first.threadId}?format=metadata&metadataHeaders=Subject`,
    );
    expect(get.json.messages[0].payload.headers).toHaveLength(1);
    expect(get.json.messages[0].payload.parts).toBeUndefined();
  });

  test("threads.list groups by thread", async () => {
    const { adapter } = makeAdapter();
    await makeThread(adapter);
    await adapter.deliver(USER, sampleEmail({ subject: "Solo" }));
    const list = await call(adapter, "GET", "/gmail/v1/users/me/threads");
    expect(list.json.threads).toHaveLength(2);
    expect(list.json.threads[0].snippet).toBeString();
    expect(list.json.threads[0].historyId).toBeString();
  });

  test("threads.modify applies labels to every message", async () => {
    const { adapter } = makeAdapter();
    const { first, second } = await makeThread(adapter);
    const mod = await call(adapter, "POST", `/gmail/v1/users/me/threads/${first.threadId}/modify`, {
      removeLabelIds: ["UNREAD"],
    });
    expect(mod.status).toBe(200);
    expect(mod.json.messages).toHaveLength(2);
    for (const id of [first.id, second.id]) {
      const m = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}?format=minimal`);
      expect(m.json.labelIds).not.toContain("UNREAD");
    }
  });

  test("threads.trash / untrash / delete", async () => {
    const { adapter } = makeAdapter();
    const { first } = await makeThread(adapter);
    const trash = await call(adapter, "POST", `/gmail/v1/users/me/threads/${first.threadId}/trash`);
    expect(trash.status).toBe(200);
    const listAfterTrash = await call(adapter, "GET", "/gmail/v1/users/me/threads");
    expect(listAfterTrash.json.threads).toBeUndefined();

    await call(adapter, "POST", `/gmail/v1/users/me/threads/${first.threadId}/untrash`);
    const del = await call(adapter, "DELETE", `/gmail/v1/users/me/threads/${first.threadId}`);
    expect(del.status).toBe(204);
    const get = await call(adapter, "GET", `/gmail/v1/users/me/threads/${first.threadId}`);
    expect(get.status).toBe(404);
  });
});

describe("labels", () => {
  test("labels.list contains the full system set", async () => {
    const { adapter } = makeAdapter();
    const list = await call(adapter, "GET", "/gmail/v1/users/me/labels");
    const ids = list.json.labels.map((l: any) => l.id);
    for (const sys of [
      "INBOX",
      "SENT",
      "DRAFT",
      "TRASH",
      "SPAM",
      "UNREAD",
      "STARRED",
      "IMPORTANT",
      "CHAT",
      "CATEGORY_PERSONAL",
      "CATEGORY_SOCIAL",
      "CATEGORY_PROMOTIONS",
      "CATEGORY_UPDATES",
      "CATEGORY_FORUMS",
    ]) {
      expect(ids).toContain(sys);
    }
    const inbox = list.json.labels.find((l: any) => l.id === "INBOX");
    expect(inbox.type).toBe("system");
  });

  test("create, get with counts, update, patch, delete", async () => {
    const { adapter } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/labels", {
      name: "Receipts",
      labelListVisibility: "labelShow",
      messageListVisibility: "show",
    });
    expect(create.status).toBe(200);
    expect(create.json.id).toMatch(/^Label_\d+$/);
    expect(create.json.type).toBe("user");
    const labelId = create.json.id;

    // Apply to a message, check counts.
    const { id: msgId } = await adapter.deliver(USER, sampleEmail());
    await call(adapter, "POST", `/gmail/v1/users/me/messages/${msgId}/modify`, {
      addLabelIds: [labelId],
    });
    const get = await call(adapter, "GET", `/gmail/v1/users/me/labels/${labelId}`);
    expect(get.json.messagesTotal).toBe(1);
    expect(get.json.messagesUnread).toBe(1);
    expect(get.json.threadsTotal).toBe(1);

    const patch = await call(adapter, "PATCH", `/gmail/v1/users/me/labels/${labelId}`, {
      name: "Receipts 2026",
    });
    expect(patch.json.name).toBe("Receipts 2026");
    expect(patch.json.messageListVisibility).toBe("show");

    const update = await call(adapter, "PUT", `/gmail/v1/users/me/labels/${labelId}`, {
      name: "Receipts Final",
      color: { textColor: "#000000", backgroundColor: "#fb4c2f" },
    });
    expect(update.json.color.backgroundColor).toBe("#fb4c2f");

    const del = await call(adapter, "DELETE", `/gmail/v1/users/me/labels/${labelId}`);
    expect(del.status).toBe(204);
    // Label removed from the message too.
    const msg = await call(adapter, "GET", `/gmail/v1/users/me/messages/${msgId}?format=minimal`);
    expect(msg.json.labelIds).not.toContain(labelId);
  });

  test("duplicate label name -> 409", async () => {
    const { adapter } = makeAdapter();
    await call(adapter, "POST", "/gmail/v1/users/me/labels", { name: "Dup" });
    const second = await call(adapter, "POST", "/gmail/v1/users/me/labels", { name: "Dup" });
    expect(second.status).toBe(409);
  });

  test("deleting or renaming a system label -> 400", async () => {
    const { adapter } = makeAdapter();
    const del = await call(adapter, "DELETE", "/gmail/v1/users/me/labels/INBOX");
    expect(del.status).toBe(400);
    const upd = await call(adapter, "PUT", "/gmail/v1/users/me/labels/INBOX", { name: "X" });
    expect(upd.status).toBe(400);
  });

  test("labelIds filter on messages.list", async () => {
    const { adapter } = makeAdapter();
    const a = await adapter.deliver(USER, sampleEmail());
    await adapter.deliver(USER, sampleEmail());
    await call(adapter, "POST", `/gmail/v1/users/me/messages/${a.id}/modify`, {
      addLabelIds: ["STARRED"],
    });
    const list = await call(adapter, "GET", "/gmail/v1/users/me/messages?labelIds=STARRED");
    expect(list.json.messages).toHaveLength(1);
    expect(list.json.messages[0].id).toBe(a.id);

    const both = await call(
      adapter,
      "GET",
      "/gmail/v1/users/me/messages?labelIds=STARRED&labelIds=INBOX",
    );
    expect(both.json.messages).toHaveLength(1);
  });
});

describe("drafts", () => {
  const draftRaw = () =>
    encodeBase64Url(
      composeMime({ from: USER, to: "dest@remote.test", subject: "Draft subj", text: "wip" }),
    );

  test("create -> get -> list -> update -> send", async () => {
    const { adapter, driver } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/drafts", {
      message: { raw: draftRaw() },
    });
    expect(create.status).toBe(200);
    expect(create.json.id).toMatch(/^r/);
    expect(create.json.message.labelIds).toEqual(["DRAFT"]);
    const draftId = create.json.id;

    const get = await call(adapter, "GET", `/gmail/v1/users/me/drafts/${draftId}`);
    expect(get.json.message.payload.headers.find((h: any) => h.name === "Subject").value).toBe(
      "Draft subj",
    );

    const list = await call(adapter, "GET", "/gmail/v1/users/me/drafts");
    expect(list.json.drafts).toHaveLength(1);

    const update = await call(adapter, "PUT", `/gmail/v1/users/me/drafts/${draftId}`, {
      message: {
        raw: encodeBase64Url(
          composeMime({ from: USER, to: "dest@remote.test", subject: "Draft v2", text: "wip2" }),
        ),
      },
    });
    expect(update.status).toBe(200);
    // Gmail assigns a new message id on update.
    expect(update.json.message.id).not.toBe(create.json.message.id);

    const send = await call(adapter, "POST", "/gmail/v1/users/me/drafts/send", { id: draftId });
    expect(send.status).toBe(200);
    expect(send.json.labelIds).toEqual(["SENT"]);
    expect(driver.transport.sent).toHaveLength(1);

    // Draft is gone after sending.
    const getAfter = await call(adapter, "GET", `/gmail/v1/users/me/drafts/${draftId}`);
    expect(getAfter.status).toBe(404);
    // Draft messages never show in messages.list by default (DRAFT excluded? they do show)
    const msgs = await call(adapter, "GET", "/gmail/v1/users/me/messages");
    expect(msgs.json.messages).toHaveLength(1); // only the sent message
  });

  test("drafts.delete removes draft and its message", async () => {
    const { adapter } = makeAdapter();
    const create = await call(adapter, "POST", "/gmail/v1/users/me/drafts", {
      message: { raw: draftRaw() },
    });
    const del = await call(adapter, "DELETE", `/gmail/v1/users/me/drafts/${create.json.id}`);
    expect(del.status).toBe(204);
    const msgs = await call(adapter, "GET", "/gmail/v1/users/me/messages");
    expect(msgs.json.messages).toBeUndefined();
  });

  test("drafts.send with unknown id -> 400/404", async () => {
    const { adapter } = makeAdapter();
    const send = await call(adapter, "POST", "/gmail/v1/users/me/drafts/send", { id: "rxxx" });
    expect(send.status).toBe(404);
  });
});
