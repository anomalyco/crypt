/**
 * The acid test: Google's OFFICIAL `googleapis` Node.js client, pointed at
 * this adapter instead of gmail.googleapis.com. If the official client works
 * unmodified, real-world Gmail integrations will too.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { google, type gmail_v1 } from "googleapis";
import { DEFAULT_SCOPES, TOKEN, USER, composeRaw, makeAdapter, sampleEmail } from "../helpers";

let server: ReturnType<typeof Bun.serve>;
let gmail: gmail_v1.Gmail;
let ctx: ReturnType<typeof makeAdapter>;

beforeAll(() => {
  ctx = makeAdapter(DEFAULT_SCOPES);
  server = Bun.serve({ port: 0, fetch: (req) => ctx.adapter.fetch(req) });
  gmail = google.gmail({
    version: "v1",
    auth: undefined,
    headers: { authorization: `Bearer ${TOKEN}` },
    rootUrl: `http://localhost:${server.port}`,
  });
});

afterAll(() => {
  server.stop(true);
});

describe("official googleapis client", () => {
  test("users.getProfile", async () => {
    const res = await gmail.users.getProfile({ userId: "me" });
    expect(res.status).toBe(200);
    expect(res.data.emailAddress).toBe(USER);
  });

  test("full message lifecycle through the official client", async () => {
    // Deliver a message directly (simulating inbound mail).
    const delivered = await ctx.adapter.deliver(USER, sampleEmail({ subject: "Client test" }));

    // list
    const list = await gmail.users.messages.list({ userId: "me", q: "subject:client" });
    expect(list.data.messages).toHaveLength(1);
    const id = list.data.messages![0]!.id!;
    expect(id).toBe(delivered.id!);

    // get full
    const full = await gmail.users.messages.get({ userId: "me", id });
    expect(full.data.payload?.mimeType).toBe("multipart/alternative");
    expect(full.data.labelIds).toContain("INBOX");

    // modify
    const modified = await gmail.users.messages.modify({
      userId: "me",
      id,
      requestBody: { removeLabelIds: ["UNREAD"], addLabelIds: ["STARRED"] },
    });
    expect(modified.data.labelIds).toContain("STARRED");
    expect(modified.data.labelIds).not.toContain("UNREAD");

    // trash + untrash
    await gmail.users.messages.trash({ userId: "me", id });
    const untrashed = await gmail.users.messages.untrash({ userId: "me", id });
    expect(untrashed.data.labelIds).not.toContain("TRASH");

    // delete
    const del = await gmail.users.messages.delete({ userId: "me", id });
    expect(del.status).toBe(204);
  });

  test("send through the official client", async () => {
    const raw = composeRaw({
      from: USER,
      to: "friend@remote.test",
      subject: "From googleapis",
      text: "hello from the official client",
    });
    const res = await gmail.users.messages.send({ userId: "me", requestBody: { raw } });
    expect(res.status).toBe(200);
    expect(res.data.labelIds).toEqual(["SENT"]);
    expect(ctx.driver.transport.sent).toHaveLength(1);
  });

  test("labels through the official client", async () => {
    const created = await gmail.users.labels.create({
      userId: "me",
      requestBody: { name: "Client Label" },
    });
    expect(created.data.id).toMatch(/^Label_/);
    const list = await gmail.users.labels.list({ userId: "me" });
    expect(list.data.labels!.some((l) => l.name === "Client Label")).toBe(true);
    await gmail.users.labels.delete({ userId: "me", id: created.data.id! });
  });

  test("drafts through the official client", async () => {
    const draft = await gmail.users.drafts.create({
      userId: "me",
      requestBody: {
        message: { raw: composeRaw({ from: USER, to: "x@y.z", subject: "D", text: "d" }) },
      },
    });
    expect(draft.data.id).toBeDefined();
    const sent = await gmail.users.drafts.send({
      userId: "me",
      requestBody: { id: draft.data.id },
    });
    expect(sent.data.labelIds).toEqual(["SENT"]);
  });

  test("history through the official client", async () => {
    const profile = await gmail.users.getProfile({ userId: "me" });
    const start = profile.data.historyId!;
    await ctx.adapter.deliver(USER, sampleEmail({ subject: "history trigger" }));
    const hist = await gmail.users.history.list({ userId: "me", startHistoryId: String(start) });
    expect(hist.data.history!.length).toBeGreaterThan(0);
    expect(hist.data.history![0]!.messagesAdded).toBeDefined();
  });

  test("threads through the official client", async () => {
    const msgId = "<client-thread@remote.test>";
    const first = await ctx.adapter.deliver(
      USER,
      sampleEmail({ subject: "Thread topic", messageId: msgId }),
    );
    await ctx.adapter.deliver(
      USER,
      sampleEmail({ subject: "Re: Thread topic", inReplyTo: msgId, references: [msgId] }),
    );
    const thread = await gmail.users.threads.get({ userId: "me", id: first.threadId! });
    expect(thread.data.messages).toHaveLength(2);
  });

  test("settings through the official client", async () => {
    const imap = await gmail.users.settings.getImap({ userId: "me" });
    expect(imap.data.enabled).toBe(false);
    const vac = await gmail.users.settings.updateVacation({
      userId: "me",
      requestBody: { enableAutoReply: true, responseSubject: "OOO" },
    });
    expect(vac.data.enableAutoReply).toBe(true);
  });

  test("attachment fetch through the official client", async () => {
    const raw = composeRaw({
      from: "sender@remote.test",
      to: USER,
      subject: "attach",
      text: "body",
      attachments: [
        { filename: "data.bin", contentType: "application/octet-stream", content: new Uint8Array([1, 2, 3, 4]) },
      ],
    });
    const imported = await gmail.users.messages["import"]({
      userId: "me",
      requestBody: { raw, labelIds: ["INBOX"] },
    });
    const full = await gmail.users.messages.get({ userId: "me", id: imported.data.id! });
    const attPart = full.data.payload!.parts!.find((p) => p.filename === "data.bin")!;
    const att = await gmail.users.messages.attachments.get({
      userId: "me",
      messageId: imported.data.id!,
      id: attPart.body!.attachmentId!,
    });
    expect(att.data.size).toBe(4);
  });

  test("error handling matches client expectations (404 -> GaxiosError)", async () => {
    let caught: any = null;
    try {
      await gmail.users.messages.get({ userId: "me", id: "does-not-exist" });
    } catch (e) {
      caught = e;
    }
    expect(caught).not.toBeNull();
    expect(caught.status ?? caught.code).toBe(404);
    expect(caught.message).toBe("Requested entity was not found.");
  });
});
