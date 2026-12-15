/**
 * Response-shape conformance: every JSON response must validate against the
 * discovery document's schema for that method — correct types, enum members,
 * and NO fields that Gmail doesn't define. This catches drift that
 * behavioral tests can't.
 */

import { describe, expect, test } from "bun:test";
import discovery from "../../spec/gmail-v1-discovery.json";
import { ROUTES } from "../../src/generated/routes";
import { USER, call, composeMime, composeRaw, makeAdapter, sampleEmail } from "../helpers";

type Schema = {
  id?: string;
  type?: string;
  format?: string;
  $ref?: string;
  enum?: string[];
  items?: Schema;
  properties?: Record<string, Schema>;
  additionalProperties?: Schema;
};

const SCHEMAS = (discovery as { schemas: Record<string, Schema> }).schemas;

function resolve(s: Schema): Schema {
  return s.$ref ? SCHEMAS[s.$ref]! : s;
}

function validate(value: unknown, schema: Schema, path: string, errors: string[]): void {
  const s = resolve(schema);
  if (value === null || value === undefined) return; // optional fields
  switch (s.type) {
    case "object": {
      if (typeof value !== "object" || Array.isArray(value)) {
        errors.push(`${path}: expected object, got ${typeof value}`);
        return;
      }
      const obj = value as Record<string, unknown>;
      if (s.additionalProperties) {
        for (const [k, v] of Object.entries(obj)) {
          validate(v, s.additionalProperties, `${path}.${k}`, errors);
        }
        return;
      }
      const props = s.properties ?? {};
      for (const [k, v] of Object.entries(obj)) {
        const prop = props[k];
        if (!prop) {
          errors.push(`${path}.${k}: field not defined in schema ${s.id ?? ""}`);
          continue;
        }
        validate(v, prop, `${path}.${k}`, errors);
      }
      return;
    }
    case "array": {
      if (!Array.isArray(value)) {
        errors.push(`${path}: expected array, got ${typeof value}`);
        return;
      }
      value.forEach((v, i) => validate(v, s.items ?? {}, `${path}[${i}]`, errors));
      return;
    }
    case "string": {
      // int64/uint64 are serialized as JSON strings — already strings.
      if (typeof value !== "string") {
        errors.push(`${path}: expected string, got ${typeof value}`);
        return;
      }
      if (s.enum && !s.enum.includes(value)) {
        errors.push(`${path}: '${value}' not in enum [${s.enum.join(", ")}]`);
      }
      return;
    }
    case "integer":
    case "number":
      if (typeof value !== "number") errors.push(`${path}: expected number, got ${typeof value}`);
      return;
    case "boolean":
      if (typeof value !== "boolean") errors.push(`${path}: expected boolean, got ${typeof value}`);
      return;
    default:
      return; // "any" or untyped
  }
}

function expectValid(body: unknown, schemaName: string, label: string): void {
  const errors: string[] = [];
  validate(body, { $ref: schemaName }, label, errors);
  expect(errors).toEqual([]);
}

const routeById = new Map(ROUTES.map((r) => [r.id, r]));

describe("response shapes validate against discovery schemas", () => {
  test("messages: get (all formats), list, send, modify, trash", async () => {
    const { adapter } = makeAdapter();
    const delivered = await adapter.deliver(
      USER,
      composeMime({
        from: "Bob <bob@remote.test>",
        to: USER,
        subject: "Schema check",
        text: "text",
        html: "<p>html</p>",
        attachments: [{ filename: "f.bin", content: new Uint8Array(64) }],
      }),
    );
    for (const format of ["full", "metadata", "minimal", "raw"]) {
      const res = await call(
        adapter,
        "GET",
        `/gmail/v1/users/me/messages/${delivered.id}?format=${format}`,
      );
      expectValid(res.json, "Message", `messages.get(${format})`);
    }
    const list = await call(adapter, "GET", "/gmail/v1/users/me/messages");
    expectValid(list.json, routeById.get("gmail.users.messages.list")!.responseSchema!, "messages.list");

    const sent = await call(adapter, "POST", "/gmail/v1/users/me/messages/send", {
      raw: composeRaw({ from: USER, to: "x@y.z", subject: "s", text: "t" }),
    });
    expectValid(sent.json, "Message", "messages.send");

    const mod = await call(adapter, "POST", `/gmail/v1/users/me/messages/${delivered.id}/modify`, {
      addLabelIds: ["STARRED"],
    });
    expectValid(mod.json, "Message", "messages.modify");

    const trash = await call(adapter, "POST", `/gmail/v1/users/me/messages/${delivered.id}/trash`);
    expectValid(trash.json, "Message", "messages.trash");
  });

  test("threads: get, list, modify", async () => {
    const { adapter } = makeAdapter();
    const msgId = "<schema-thread@remote.test>";
    const first = await adapter.deliver(USER, sampleEmail({ messageId: msgId }));
    await adapter.deliver(
      USER,
      sampleEmail({ subject: "Re: x", inReplyTo: msgId, references: [msgId] }),
    );
    const get = await call(adapter, "GET", `/gmail/v1/users/me/threads/${first.threadId}`);
    expectValid(get.json, "Thread", "threads.get");
    const list = await call(adapter, "GET", "/gmail/v1/users/me/threads");
    expectValid(list.json, "ListThreadsResponse", "threads.list");
    const mod = await call(adapter, "POST", `/gmail/v1/users/me/threads/${first.threadId}/modify`, {
      removeLabelIds: ["UNREAD"],
    });
    expectValid(mod.json, "Thread", "threads.modify");
  });

  test("labels: list, get, create", async () => {
    const { adapter } = makeAdapter();
    await adapter.deliver(USER, sampleEmail());
    const list = await call(adapter, "GET", "/gmail/v1/users/me/labels");
    expectValid(list.json, "ListLabelsResponse", "labels.list");
    const get = await call(adapter, "GET", "/gmail/v1/users/me/labels/INBOX");
    expectValid(get.json, "Label", "labels.get");
    const created = await call(adapter, "POST", "/gmail/v1/users/me/labels", {
      name: "SchemaLabel",
      color: { textColor: "#000000", backgroundColor: "#fb4c2f" },
    });
    expectValid(created.json, "Label", "labels.create");
  });

  test("drafts: create, get, list; profile, history, watch", async () => {
    const { adapter } = makeAdapter();
    const draft = await call(adapter, "POST", "/gmail/v1/users/me/drafts", {
      message: { raw: composeRaw({ from: USER, to: "x@y.z", subject: "d", text: "t" }) },
    });
    expectValid(draft.json, "Draft", "drafts.create");
    const get = await call(adapter, "GET", `/gmail/v1/users/me/drafts/${draft.json.id}`);
    expectValid(get.json, "Draft", "drafts.get");
    const list = await call(adapter, "GET", "/gmail/v1/users/me/drafts");
    expectValid(list.json, "ListDraftsResponse", "drafts.list");

    const profile = await call(adapter, "GET", "/gmail/v1/users/me/profile");
    expectValid(profile.json, "Profile", "getProfile");

    const start = profile.json.historyId;
    await adapter.deliver(USER, sampleEmail());
    const hist = await call(adapter, "GET", `/gmail/v1/users/me/history?startHistoryId=${start}`);
    expectValid(hist.json, "ListHistoryResponse", "history.list");

    const watch = await call(adapter, "POST", "/gmail/v1/users/me/watch", {
      topicName: "projects/p/topics/t",
    });
    expectValid(watch.json, "WatchResponse", "watch");
  });

  test("settings resources", async () => {
    const { adapter } = makeAdapter();
    const checks: [string, string][] = [
      ["/gmail/v1/users/me/settings/imap", "ImapSettings"],
      ["/gmail/v1/users/me/settings/pop", "PopSettings"],
      ["/gmail/v1/users/me/settings/vacation", "VacationSettings"],
      ["/gmail/v1/users/me/settings/language", "LanguageSettings"],
      ["/gmail/v1/users/me/settings/autoForwarding", "AutoForwarding"],
      ["/gmail/v1/users/me/settings/sendAs", "ListSendAsResponse"],
      ["/gmail/v1/users/me/settings/filters", "ListFiltersResponse"],
      ["/gmail/v1/users/me/settings/forwardingAddresses", "ListForwardingAddressesResponse"],
      ["/gmail/v1/users/me/settings/delegates", "ListDelegatesResponse"],
    ];
    for (const [path, schema] of checks) {
      const res = await call(adapter, "GET", path);
      expect(res.status).toBe(200);
      expectValid(res.json, schema, path);
    }

    const filter = await call(adapter, "POST", "/gmail/v1/users/me/settings/filters", {
      criteria: { from: "a@b.c" },
      action: { addLabelIds: ["STARRED"] },
    });
    expectValid(filter.json, "Filter", "filters.create");
  });

  test("attachment body", async () => {
    const { adapter } = makeAdapter();
    const raw = composeMime({
      from: "b@r.t",
      to: USER,
      subject: "att",
      text: "x",
      attachments: [{ filename: "a.bin", content: new Uint8Array(10) }],
    });
    const { id } = await adapter.deliver(USER, raw);
    const msg = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}`);
    const attId = msg.json.payload.parts[1].body.attachmentId;
    const att = await call(adapter, "GET", `/gmail/v1/users/me/messages/${id}/attachments/${attId}`);
    expectValid(att.json, "MessagePartBody", "attachments.get");
  });
});
