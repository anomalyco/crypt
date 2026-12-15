/**
 * Method handlers: one per Gmail v1 method id (79 total, from the discovery
 * document). The router matches, validates and coerces; handlers implement.
 */

import type { AuthContext } from "../driver";
import type { Draft, Message } from "../generated/types";
import * as err from "./errors";
import type { MailboxEngine } from "./engine/mailbox";
import type { SettingsEngine } from "./engine/settings";
import { parseAttachmentId, toMessagePart, findPart } from "./mime/gmail";
import { decodedBody, parseMime } from "./mime/parse";
import { encodeBase64Url } from "./base64url";

export interface HandlerCtx {
  engine: MailboxEngine;
  settings: SettingsEngine;
  auth: AuthContext;
  /** Coerced params (path + query merged). */
  params: Record<string, unknown>;
  body: unknown;
  now: () => number;
}

/** Returning `undefined` produces an empty 204 response. */
export type Handler = (ctx: HandlerCtx) => Promise<unknown>;

const str = (v: unknown): string | undefined => (typeof v === "string" ? v : undefined);
const num = (v: unknown): number | undefined => (typeof v === "number" ? v : undefined);
const bool = (v: unknown): boolean | undefined => (typeof v === "boolean" ? v : undefined);
const strs = (v: unknown): string[] | undefined =>
  Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : undefined;

const METADATA_SCOPE = "https://www.googleapis.com/auth/gmail.metadata";

/** format=full/raw is not allowed when the token only has the metadata scope. */
function checkMetadataScope(auth: AuthContext, format: string): void {
  if (format !== "full" && format !== "raw") return;
  const hasBroader = auth.scopes.some(
    (s) => s !== METADATA_SCOPE && s.startsWith("https://"),
  );
  if (auth.scopes.includes(METADATA_SCOPE) && !hasBroader) {
    throw new err.GmailApiError(
      403,
      "forbidden",
      `Metadata scope doesn't allow format ${format.toUpperCase()}`,
    );
  }
}

function sentShape(msg: { id: string; threadId: string; labelIds: string[] }): Message {
  return { id: msg.id, threadId: msg.threadId, labelIds: [...msg.labelIds] };
}

type Body = Record<string, unknown>;
const asBody = (b: unknown): Body => (b && typeof b === "object" ? (b as Body) : {});

export const HANDLERS: Record<string, Handler> = {
  // -- users -----------------------------------------------------------------

  "gmail.users.getProfile": async ({ engine }) => engine.getProfile(),

  "gmail.users.watch": async ({ engine, body }) => engine.watch(asBody(body)),

  "gmail.users.stop": async ({ engine }) => {
    await engine.stop();
    return undefined;
  },

  // -- messages ----------------------------------------------------------------

  "gmail.users.messages.list": async ({ engine, params }) =>
    engine.listMessages({
      q: str(params.q),
      labelIds: strs(params.labelIds),
      includeSpamTrash: bool(params.includeSpamTrash),
      maxResults: num(params.maxResults),
      pageToken: str(params.pageToken),
    }),

  "gmail.users.messages.get": async ({ engine, auth, params }) => {
    const format = str(params.format) ?? "full";
    checkMetadataScope(auth, format);
    const doc = await engine.getMessageDoc(String(params.id));
    return engine.renderMessage(doc, format, strs(params.metadataHeaders));
  },

  "gmail.users.messages.send": async ({ engine, body }) => {
    const b = asBody(body);
    const sent = await engine.sendMessage(str(b.raw), str(b.threadId));
    return sentShape(sent);
  },

  "gmail.users.messages.insert": async ({ engine, params, body }) => {
    const b = asBody(body);
    if (typeof b.raw !== "string") {
      throw err.invalidArgument(
        "'raw' RFC822 payload message string or uploading message via /upload/* URL required",
      );
    }
    const { decodeBase64Url } = await import("./base64url");
    let raw: Uint8Array;
    try {
      raw = decodeBase64Url(b.raw);
    } catch {
      throw err.invalidArgument("Invalid value for ByteString: " + b.raw.slice(0, 32));
    }
    const labelIds = strs(b.labelIds) ?? [];
    for (const l of labelIds) {
      if (!(await engine.labelExists(l))) throw err.invalidArgument(`Invalid label: ${l}`);
    }
    const doc = await engine.ingestMessage(raw, labelIds, {
      threadId: str(b.threadId),
      internalDateSource:
        (str(params.internalDateSource) as "receivedTime" | "dateHeader") ?? "receivedTime",
    });
    return sentShape(doc);
  },

  "gmail.users.messages.import": async ({ engine, params, body }) => {
    const b = asBody(body);
    if (typeof b.raw !== "string") {
      throw err.invalidArgument(
        "'raw' RFC822 payload message string or uploading message via /upload/* URL required",
      );
    }
    const { decodeBase64Url } = await import("./base64url");
    let raw: Uint8Array;
    try {
      raw = decodeBase64Url(b.raw);
    } catch {
      throw err.invalidArgument("Invalid value for ByteString: " + b.raw.slice(0, 32));
    }
    const labelIds = strs(b.labelIds) ?? [];
    for (const l of labelIds) {
      if (!(await engine.labelExists(l))) throw err.invalidArgument(`Invalid label: ${l}`);
    }
    const doc = await engine.ingestMessage(raw, labelIds, {
      threadId: str(b.threadId),
      internalDateSource:
        (str(params.internalDateSource) as "receivedTime" | "dateHeader") ?? "dateHeader",
    });
    return sentShape(doc);
  },

  "gmail.users.messages.delete": async ({ engine, params }) => {
    await engine.deleteMessage(String(params.id));
    return undefined;
  },

  "gmail.users.messages.trash": async ({ engine, params }) => {
    const doc = await engine.trashMessage(String(params.id));
    return sentShape(doc);
  },

  "gmail.users.messages.untrash": async ({ engine, params }) => {
    const doc = await engine.untrashMessage(String(params.id));
    return sentShape(doc);
  },

  "gmail.users.messages.modify": async ({ engine, params, body }) => {
    const b = asBody(body);
    const doc = await engine.modifyMessage(
      String(params.id),
      strs(b.addLabelIds) ?? [],
      strs(b.removeLabelIds) ?? [],
    );
    return sentShape(doc);
  },

  "gmail.users.messages.batchDelete": async ({ engine, body }) => {
    const ids = strs(asBody(body).ids) ?? [];
    if (ids.length > 1000) throw err.invalidArgument("Too many ids (max 1000)");
    for (const id of ids) await engine.deleteMessage(id).catch(() => {});
    return undefined;
  },

  "gmail.users.messages.batchModify": async ({ engine, body }) => {
    const b = asBody(body);
    const ids = strs(b.ids) ?? [];
    if (ids.length > 1000) throw err.invalidArgument("Too many ids (max 1000)");
    const add = strs(b.addLabelIds) ?? [];
    const remove = strs(b.removeLabelIds) ?? [];
    for (const id of ids) await engine.modifyMessage(id, add, remove).catch(() => {});
    return undefined;
  },

  "gmail.users.messages.attachments.get": async ({ engine, params }) => {
    const ref = parseAttachmentId(String(params.id));
    const messageId = String(params.messageId);
    if (!ref || ref.m !== messageId) throw err.invalidArgument("Invalid attachment token");
    await engine.getMessageDoc(messageId);
    const raw = await engine.getRaw(messageId);
    const mime = parseMime(raw);
    const part = findPart(mime, ref.p);
    if (!part) throw err.notFound();
    const data = decodedBody(part);
    return { size: data.length, data: encodeBase64Url(data) };
  },

  // -- threads --------------------------------------------------------------------

  "gmail.users.threads.list": async ({ engine, params }) =>
    engine.listThreads({
      q: str(params.q),
      labelIds: strs(params.labelIds),
      includeSpamTrash: bool(params.includeSpamTrash),
      maxResults: num(params.maxResults),
      pageToken: str(params.pageToken),
    }),

  "gmail.users.threads.get": async ({ engine, auth, params }) => {
    const format = str(params.format) ?? "full";
    checkMetadataScope(auth, format);
    return engine.renderThread(String(params.id), format, strs(params.metadataHeaders));
  },

  "gmail.users.threads.modify": async ({ engine, params, body }) => {
    const b = asBody(body);
    await engine.modifyThread(
      String(params.id),
      strs(b.addLabelIds) ?? [],
      strs(b.removeLabelIds) ?? [],
    );
    return engine.renderThread(String(params.id), "minimal");
  },

  "gmail.users.threads.trash": async ({ engine, params }) => {
    await engine.trashThread(String(params.id));
    return engine.renderThreadStub(String(params.id));
  },

  "gmail.users.threads.untrash": async ({ engine, params }) => {
    await engine.untrashThread(String(params.id));
    return engine.renderThreadStub(String(params.id));
  },

  "gmail.users.threads.delete": async ({ engine, params }) => {
    await engine.deleteThread(String(params.id));
    return undefined;
  },

  // -- labels ------------------------------------------------------------------------

  "gmail.users.labels.list": async ({ engine }) => ({ labels: await engine.listLabels() }),

  "gmail.users.labels.get": async ({ engine, params }) =>
    engine.getLabelWithCounts(String(params.id)),

  "gmail.users.labels.create": async ({ engine, body }) => engine.createLabel(asBody(body)),

  "gmail.users.labels.update": async ({ engine, params, body }) =>
    engine.updateLabel(String(params.id), asBody(body), false),

  "gmail.users.labels.patch": async ({ engine, params, body }) =>
    engine.updateLabel(String(params.id), asBody(body), true),

  "gmail.users.labels.delete": async ({ engine, params }) => {
    await engine.deleteLabel(String(params.id));
    return undefined;
  },

  // -- drafts -------------------------------------------------------------------------

  "gmail.users.drafts.list": async ({ engine, params }) =>
    engine.listDrafts({
      q: str(params.q),
      includeSpamTrash: bool(params.includeSpamTrash),
      maxResults: num(params.maxResults),
      pageToken: str(params.pageToken),
    }),

  "gmail.users.drafts.get": async ({ engine, auth, params }) => {
    const format = str(params.format) ?? "full";
    checkMetadataScope(auth, format);
    return engine.renderDraft(String(params.id), format);
  },

  "gmail.users.drafts.create": async ({ engine, body }) => {
    const msg = asBody(asBody(body).message);
    const draft = await engine.createDraft(str(msg.raw), str(msg.threadId));
    return withDraftLabels(draft);
  },

  "gmail.users.drafts.update": async ({ engine, params, body }) => {
    const msg = asBody(asBody(body).message);
    const draft = await engine.updateDraft(String(params.id), str(msg.raw), str(msg.threadId));
    return withDraftLabels(draft);
  },

  "gmail.users.drafts.delete": async ({ engine, params }) => {
    await engine.deleteDraft(String(params.id));
    return undefined;
  },

  "gmail.users.drafts.send": async ({ engine, body }) => {
    const b = asBody(body);
    const id = str(b.id);
    if (!id) throw err.invalidArgument("Invalid draft id");
    const sent = await engine.sendDraft(id);
    return sentShape(sent);
  },

  // -- history ------------------------------------------------------------------------

  "gmail.users.history.list": async ({ engine, params }) =>
    engine.listHistory({
      startHistoryId: params.startHistoryId !== undefined ? String(params.startHistoryId) : undefined,
      historyTypes: strs(params.historyTypes),
      labelId: str(params.labelId),
      maxResults: num(params.maxResults),
      pageToken: str(params.pageToken),
    }),

  // -- settings --------------------------------------------------------------------------

  "gmail.users.settings.getImap": async ({ settings }) => settings.getImap(),
  "gmail.users.settings.updateImap": async ({ settings, body }) => settings.updateImap(body),
  "gmail.users.settings.getPop": async ({ settings }) => settings.getPop(),
  "gmail.users.settings.updatePop": async ({ settings, body }) => settings.updatePop(body),
  "gmail.users.settings.getVacation": async ({ settings }) => settings.getVacation(),
  "gmail.users.settings.updateVacation": async ({ settings, body }) =>
    settings.updateVacation(body),
  "gmail.users.settings.getLanguage": async ({ settings }) => settings.getLanguage(),
  "gmail.users.settings.updateLanguage": async ({ settings, body }) =>
    settings.updateLanguage(body),
  "gmail.users.settings.getAutoForwarding": async ({ settings }) => settings.getAutoForwarding(),
  "gmail.users.settings.updateAutoForwarding": async ({ settings, body }) =>
    settings.updateAutoForwarding(body),

  // -- settings.sendAs ---------------------------------------------------------------------

  "gmail.users.settings.sendAs.list": async ({ settings }) => ({
    sendAs: await settings.listSendAs(),
  }),
  "gmail.users.settings.sendAs.get": async ({ settings, params }) =>
    settings.getSendAs(String(params.sendAsEmail)),
  "gmail.users.settings.sendAs.create": async ({ settings, body }) => settings.createSendAs(body),
  "gmail.users.settings.sendAs.update": async ({ settings, params, body }) =>
    settings.updateSendAs(String(params.sendAsEmail), body, false),
  "gmail.users.settings.sendAs.patch": async ({ settings, params, body }) =>
    settings.updateSendAs(String(params.sendAsEmail), body, true),
  "gmail.users.settings.sendAs.delete": async ({ settings, params }) => {
    await settings.deleteSendAs(String(params.sendAsEmail));
    return undefined;
  },
  "gmail.users.settings.sendAs.verify": async ({ settings, params }) => {
    await settings.verifySendAs(String(params.sendAsEmail));
    return undefined;
  },

  // -- settings.sendAs.smimeInfo --------------------------------------------------------------

  "gmail.users.settings.sendAs.smimeInfo.list": async ({ settings, params }) => ({
    smimeInfo: await settings.listSmime(String(params.sendAsEmail)),
  }),
  "gmail.users.settings.sendAs.smimeInfo.get": async ({ settings, params }) =>
    settings.getSmime(String(params.sendAsEmail), String(params.id)),
  "gmail.users.settings.sendAs.smimeInfo.insert": async ({ settings, params, body }) =>
    settings.insertSmime(String(params.sendAsEmail), body),
  "gmail.users.settings.sendAs.smimeInfo.delete": async ({ settings, params }) => {
    await settings.deleteSmime(String(params.sendAsEmail), String(params.id));
    return undefined;
  },
  "gmail.users.settings.sendAs.smimeInfo.setDefault": async ({ settings, params }) => {
    await settings.setDefaultSmime(String(params.sendAsEmail), String(params.id));
    return undefined;
  },

  // -- settings.filters --------------------------------------------------------------------------

  "gmail.users.settings.filters.list": async ({ settings }) => ({
    filter: await settings.listFilters(),
  }),
  "gmail.users.settings.filters.get": async ({ settings, params }) =>
    settings.getFilter(String(params.id)),
  "gmail.users.settings.filters.create": async ({ settings, engine, body }) =>
    settings.createFilter(body, (id) => engine.labelExists(id)),
  "gmail.users.settings.filters.delete": async ({ settings, params }) => {
    await settings.deleteFilter(String(params.id));
    return undefined;
  },

  // -- settings.forwardingAddresses ----------------------------------------------------------------

  "gmail.users.settings.forwardingAddresses.list": async ({ settings }) => ({
    forwardingAddresses: await settings.listForwarding(),
  }),
  "gmail.users.settings.forwardingAddresses.get": async ({ settings, params }) =>
    settings.getForwarding(String(params.forwardingEmail)),
  "gmail.users.settings.forwardingAddresses.create": async ({ settings, body }) =>
    settings.createForwarding(body),
  "gmail.users.settings.forwardingAddresses.delete": async ({ settings, params }) => {
    await settings.deleteForwarding(String(params.forwardingEmail));
    return undefined;
  },

  // -- settings.delegates ---------------------------------------------------------------------------

  "gmail.users.settings.delegates.list": async ({ settings }) => ({
    delegates: await settings.listDelegates(),
  }),
  "gmail.users.settings.delegates.get": async ({ settings, params }) =>
    settings.getDelegate(String(params.delegateEmail)),
  "gmail.users.settings.delegates.create": async ({ settings, body }) =>
    settings.createDelegate(body),
  "gmail.users.settings.delegates.delete": async ({ settings, params }) => {
    await settings.deleteDelegate(String(params.delegateEmail));
    return undefined;
  },

  // -- settings.cse ------------------------------------------------------------------------------------

  "gmail.users.settings.cse.identities.list": async ({ settings }) => ({
    cseIdentities: await settings.listCseIdentities(),
  }),
  "gmail.users.settings.cse.identities.get": async ({ settings, params }) =>
    settings.getCseIdentity(String(params.cseEmailAddress)),
  "gmail.users.settings.cse.identities.create": async ({ settings, body }) =>
    settings.createCseIdentity(body),
  "gmail.users.settings.cse.identities.patch": async ({ settings, params, body }) =>
    settings.patchCseIdentity(String(params.emailAddress), body),
  "gmail.users.settings.cse.identities.delete": async ({ settings, params }) => {
    await settings.deleteCseIdentity(String(params.cseEmailAddress));
    return undefined;
  },

  "gmail.users.settings.cse.keypairs.list": async ({ settings }) => ({
    cseKeyPairs: await settings.listCseKeypairs(),
  }),
  "gmail.users.settings.cse.keypairs.get": async ({ settings, params }) =>
    settings.getCseKeypair(String(params.keyPairId)),
  "gmail.users.settings.cse.keypairs.create": async ({ settings, body }) =>
    settings.createCseKeypair(body),
  "gmail.users.settings.cse.keypairs.enable": async ({ settings, params, now }) =>
    settings.setCseKeypairState(String(params.keyPairId), "enabled", now()),
  "gmail.users.settings.cse.keypairs.disable": async ({ settings, params, now }) =>
    settings.setCseKeypairState(String(params.keyPairId), "disabled", now()),
  "gmail.users.settings.cse.keypairs.obliterate": async ({ settings, params }) => {
    await settings.obliterateCseKeypair(String(params.keyPairId));
    return undefined;
  },
};

function withDraftLabels(draft: Draft): Draft {
  if (draft.message) draft.message.labelIds = ["DRAFT"];
  return draft;
}

/** Attachment payload helper re-exported for tests. */
export { toMessagePart };
