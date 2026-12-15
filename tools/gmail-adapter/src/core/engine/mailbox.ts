/**
 * MailboxEngine: full Gmail v1 semantics (messages, threads, labels, drafts,
 * history, profile, watch, delivery) implemented generically over a Driver.
 */

import type {
  Draft,
  History,
  Label,
  ListDraftsResponse,
  ListHistoryResponse,
  ListMessagesResponse,
  ListThreadsResponse,
  Message,
  Profile,
  Thread,
  WatchResponse,
} from "../../generated/types";
import type { Doc, Driver } from "../../driver";
import { decodeBase64Url, encodeBase64Url, utf8Encode } from "../base64url";
import * as err from "../errors";
import { newDraftId, newMessageId, newRfcMessageId, padHistoryId } from "../ids";
import {
  attachmentFilenames,
  internalDateFromHeaders,
  makeSnippet,
  parseAddressList,
  searchableText,
  toMessagePart,
  toMetadataPart,
} from "../mime/gmail";
import { getHeader, getHeaderAll, parseMime, type MimeNode } from "../mime/parse";
import { decodeEncodedWords } from "../mime/rfc2047";
import { matchQuery, parseQuery, type SearchableMessage } from "../query";
import { IMMUTABLE_LABEL_IDS, isSystemLabelId, systemLabels } from "./labels";

// ---------------------------------------------------------------------------
// Stored document shapes
// ---------------------------------------------------------------------------

export interface MessageDoc extends Doc {
  id: string;
  threadId: string;
  labelIds: string[];
  internalDate: number;
  historyId: string;
  sizeEstimate: number;
  snippet: string;
  // Search/list caches (derived from raw at ingest time)
  hFrom: string[];
  hTo: string[];
  hCc: string[];
  hBcc: string[];
  hDeliveredTo: string[];
  hListId: string[];
  hSubject: string;
  hMsgId: string;
  hInReplyTo: string;
  hReferences: string[];
  filenames: string[];
  hasAttachment: boolean;
  bodyText: string;
}

interface ThreadDoc extends Doc {
  id: string;
  messageIds: string[];
  historyId: string;
}

export interface UserLabelDoc extends Doc {
  id: string;
  name: string;
  messageListVisibility: string;
  labelListVisibility: string;
  type: "user";
  color?: { textColor?: string; backgroundColor?: string };
}

interface DraftDoc extends Doc {
  id: string;
  messageId: string;
}

type HistoryKind = "messageAdded" | "messageDeleted" | "labelAdded" | "labelRemoved";

interface HistoryDoc extends Doc {
  id: string; // padded decimal
  historyId: string;
  kind: HistoryKind;
  messageId: string;
  threadId: string;
  labelIds: string[]; // message labels at time of record
  changedLabelIds?: string[]; // for label(Added|Removed)
}

const MAX_BODY_TEXT_CACHE = 64 * 1024;

// ---------------------------------------------------------------------------

export class MailboxEngine {
  constructor(
    private readonly driver: Driver,
    readonly mailbox: string,
    private readonly now: () => number = () => Date.now(),
  ) {}

  private get store() {
    return this.driver.store;
  }

  // -- history ---------------------------------------------------------------

  private async nextHistoryId(): Promise<string> {
    const n = await this.store.increment(this.mailbox, "historyId");
    return String(n);
  }

  private async currentHistoryId(): Promise<string> {
    const n = await this.store.increment(this.mailbox, "historyId", 0);
    return String(Math.max(n, 1));
  }

  private async record(
    kind: HistoryKind,
    msg: MessageDoc,
    changedLabelIds?: string[],
  ): Promise<string> {
    const historyId = await this.nextHistoryId();
    const doc: HistoryDoc = {
      id: padHistoryId(Number(historyId)),
      historyId,
      kind,
      messageId: msg.id,
      threadId: msg.threadId,
      labelIds: [...msg.labelIds],
      ...(changedLabelIds ? { changedLabelIds } : {}),
    };
    await this.store.put(this.mailbox, "history", doc.id, doc);
    await this.notifyWatch(historyId);
    return historyId;
  }

  private async notifyWatch(historyId: string): Promise<void> {
    if (!this.driver.notifications) return;
    const watch = await this.store.get(this.mailbox, "watch", "current");
    if (!watch) return;
    if (typeof watch.expiration === "number" && watch.expiration < this.now()) return;
    try {
      await this.driver.notifications.publish(String(watch.topicName), {
        emailAddress: this.mailbox,
        historyId,
      });
    } catch {
      // Notification failures must not fail the API call (matches Gmail).
    }
  }

  // -- labels ------------------------------------------------------------------

  async listLabels(): Promise<Label[]> {
    const userDocs = (await this.store.list(this.mailbox, "labels")) as UserLabelDoc[];
    const user: Label[] = userDocs.map((d) => this.renderUserLabel(d));
    return [...systemLabels(), ...user];
  }

  private renderUserLabel(d: UserLabelDoc): Label {
    return {
      id: d.id,
      name: d.name,
      messageListVisibility: d.messageListVisibility as Label["messageListVisibility"],
      labelListVisibility: d.labelListVisibility as Label["labelListVisibility"],
      type: "user",
      ...(d.color ? { color: d.color } : {}),
    };
  }

  async getLabelDoc(id: string): Promise<Label | null> {
    if (isSystemLabelId(id)) {
      return systemLabels().find((l) => l.id === id) ?? null;
    }
    const doc = (await this.store.get(this.mailbox, "labels", id)) as UserLabelDoc | null;
    return doc ? this.renderUserLabel(doc) : null;
  }

  async labelExists(id: string): Promise<boolean> {
    return (await this.getLabelDoc(id)) !== null;
  }

  async getLabelWithCounts(id: string): Promise<Label> {
    const label = await this.getLabelDoc(id);
    if (!label) throw err.notFound();
    const messages = (await this.store.list(this.mailbox, "messages")) as MessageDoc[];
    let messagesTotal = 0;
    let messagesUnread = 0;
    const threadIds = new Set<string>();
    const threadUnread = new Set<string>();
    for (const m of messages) {
      if (!m.labelIds.includes(id)) continue;
      messagesTotal++;
      threadIds.add(m.threadId);
      if (m.labelIds.includes("UNREAD")) {
        messagesUnread++;
        threadUnread.add(m.threadId);
      }
    }
    return {
      ...label,
      messagesTotal,
      messagesUnread,
      threadsTotal: threadIds.size,
      threadsUnread: threadUnread.size,
    };
  }

  async createLabel(input: Label): Promise<Label> {
    const name = input.name?.trim();
    if (!name) throw err.invalidArgument("Invalid label name");
    const existing = await this.listLabels();
    if (existing.some((l) => l.name === name)) {
      throw new err.GmailApiError(409, "aborted", `Label name exists or conflicts`);
    }
    const seq = await this.store.increment(this.mailbox, "labelSeq");
    const doc: UserLabelDoc = {
      id: `Label_${seq}`,
      name,
      messageListVisibility: input.messageListVisibility ?? "show",
      labelListVisibility: input.labelListVisibility ?? "labelShow",
      type: "user",
      ...(input.color ? { color: input.color } : {}),
    };
    await this.store.put(this.mailbox, "labels", doc.id, doc);
    return this.renderUserLabel(doc);
  }

  async updateLabel(id: string, input: Label, patch: boolean): Promise<Label> {
    if (isSystemLabelId(id)) {
      throw err.invalidArgument(`Invalid update to system label: ${id}`);
    }
    const doc = (await this.store.get(this.mailbox, "labels", id)) as UserLabelDoc | null;
    if (!doc) throw err.notFound();
    if (input.name !== undefined) {
      const existing = await this.listLabels();
      if (existing.some((l) => l.name === input.name && l.id !== id)) {
        throw new err.GmailApiError(409, "aborted", `Label name exists or conflicts`);
      }
    }
    const merged: UserLabelDoc = patch
      ? {
          ...doc,
          ...(input.name !== undefined ? { name: input.name } : {}),
          ...(input.messageListVisibility !== undefined
            ? { messageListVisibility: input.messageListVisibility }
            : {}),
          ...(input.labelListVisibility !== undefined
            ? { labelListVisibility: input.labelListVisibility }
            : {}),
          ...(input.color !== undefined ? { color: input.color ?? undefined } : {}),
        }
      : {
          id,
          name: input.name ?? doc.name,
          messageListVisibility: input.messageListVisibility ?? "show",
          labelListVisibility: input.labelListVisibility ?? "labelShow",
          type: "user",
          ...(input.color ? { color: input.color } : {}),
        };
    await this.store.put(this.mailbox, "labels", id, merged);
    return this.renderUserLabel(merged);
  }

  async deleteLabel(id: string): Promise<void> {
    if (isSystemLabelId(id)) {
      throw err.invalidArgument(`Invalid delete request for system label: ${id}`);
    }
    const doc = await this.store.get(this.mailbox, "labels", id);
    if (!doc) throw err.notFound();
    await this.store.delete(this.mailbox, "labels", id);
    // Remove the label from all messages (recorded in history, like Gmail).
    const messages = (await this.store.list(this.mailbox, "messages")) as MessageDoc[];
    for (const m of messages) {
      if (!m.labelIds.includes(id)) continue;
      m.labelIds = m.labelIds.filter((l) => l !== id);
      m.historyId = await this.record("labelRemoved", m, [id]);
      await this.store.put(this.mailbox, "messages", m.id, m);
    }
  }

  // -- message ingestion -------------------------------------------------------

  private async resolveThread(
    mime: MimeNode,
    explicitThreadId: string | undefined,
    subject: string,
  ): Promise<string | null> {
    if (explicitThreadId) {
      const t = await this.store.get(this.mailbox, "threads", explicitThreadId);
      if (!t) return null; // caller decides the error
      return explicitThreadId;
    }
    // Match by References / In-Reply-To.
    const refs = [
      ...(getHeader(mime.headers, "References") ?? "").split(/\s+/),
      getHeader(mime.headers, "In-Reply-To") ?? "",
    ]
      .map((r) => r.trim())
      .filter(Boolean);
    for (const ref of refs) {
      const idx = await this.store.get(this.mailbox, "msgids", encodeURIComponent(ref));
      if (idx && typeof idx.threadId === "string") return idx.threadId;
    }
    void subject;
    return null;
  }

  /**
   * Core ingestion: store raw bytes, build caches, thread, and record history.
   */
  async ingestMessage(
    raw: Uint8Array,
    labelIds: string[],
    opts: {
      threadId?: string;
      internalDateSource?: "receivedTime" | "dateHeader";
      requireThreadMatch?: boolean;
      internalDateOverride?: number;
    } = {},
  ): Promise<MessageDoc> {
    const mime = parseMime(raw);
    const id = newMessageId(this.now());
    const subject = decodeEncodedWords(getHeader(mime.headers, "Subject") ?? "");

    let threadId = await this.resolveThread(mime, opts.threadId, subject);
    if (opts.threadId && threadId === null) {
      throw err.invalidArgument("Invalid thread_id");
    }
    if (!threadId) threadId = id;

    const internalDate =
      opts.internalDateOverride ??
      (opts.internalDateSource === "dateHeader"
        ? internalDateFromHeaders(mime, this.now())
        : this.now());

    const addrs = (name: string) =>
      getHeaderAll(mime.headers, name)
        .flatMap((v) => parseAddressList(v))
        .map((a) => (a.name ? `${a.name.toLowerCase()} <${a.address}>` : a.address));

    const bodyText = searchableText(mime).slice(0, MAX_BODY_TEXT_CACHE);
    const filenames = attachmentFilenames(mime);
    const msgIdHeader = getHeader(mime.headers, "Message-ID") ?? getHeader(mime.headers, "Message-Id") ?? "";

    const doc: MessageDoc = {
      id,
      threadId,
      labelIds: [...new Set(labelIds)],
      internalDate,
      historyId: "0", // set below
      sizeEstimate: raw.length,
      snippet: makeSnippet(mime),
      hFrom: addrs("From"),
      hTo: addrs("To"),
      hCc: addrs("Cc"),
      hBcc: addrs("Bcc"),
      hDeliveredTo: addrs("Delivered-To"),
      hListId: getHeaderAll(mime.headers, "List-ID").map((v) => v.toLowerCase()),
      hSubject: subject,
      hMsgId: msgIdHeader.trim(),
      hInReplyTo: (getHeader(mime.headers, "In-Reply-To") ?? "").trim(),
      hReferences: (getHeader(mime.headers, "References") ?? "").split(/\s+/).filter(Boolean),
      filenames,
      hasAttachment: filenames.length > 0,
      bodyText,
    };

    await this.store.putBlob(this.mailbox, id, raw);

    // Thread doc
    const thread = ((await this.store.get(this.mailbox, "threads", threadId)) as ThreadDoc | null) ?? {
      id: threadId,
      messageIds: [],
      historyId: "0",
    };
    thread.messageIds = [...thread.messageIds, id];

    doc.historyId = await this.record("messageAdded", doc);
    thread.historyId = doc.historyId;
    await this.store.put(this.mailbox, "messages", id, doc);
    await this.store.put(this.mailbox, "threads", threadId, thread);
    if (doc.hMsgId) {
      await this.store.put(this.mailbox, "msgids", encodeURIComponent(doc.hMsgId), {
        id: encodeURIComponent(doc.hMsgId),
        messageId: id,
        threadId,
      });
    }
    return doc;
  }

  // -- message rendering ---------------------------------------------------------

  async getMessageDoc(id: string): Promise<MessageDoc> {
    const doc = (await this.store.get(this.mailbox, "messages", id)) as MessageDoc | null;
    if (!doc) throw err.notFound();
    return doc;
  }

  async getRaw(id: string): Promise<Uint8Array> {
    const raw = await this.store.getBlob(this.mailbox, id);
    if (!raw) throw err.notFound();
    return raw;
  }

  async renderMessage(
    doc: MessageDoc,
    format: string,
    metadataHeaders?: string[],
  ): Promise<Message> {
    const base: Message = {
      id: doc.id,
      threadId: doc.threadId,
      labelIds: [...doc.labelIds],
      snippet: doc.snippet,
      historyId: doc.historyId,
      internalDate: String(doc.internalDate),
      sizeEstimate: doc.sizeEstimate,
    };
    switch (format) {
      case "minimal":
        return base;
      case "raw": {
        const raw = await this.getRaw(doc.id);
        return { ...base, raw: encodeBase64Url(raw) };
      }
      case "metadata": {
        const raw = await this.getRaw(doc.id);
        const mime = parseMime(raw);
        return { ...base, payload: toMetadataPart(mime, metadataHeaders) };
      }
      case "full":
      default: {
        const raw = await this.getRaw(doc.id);
        const mime = parseMime(raw);
        return { ...base, payload: toMessagePart(mime, doc.id) };
      }
    }
  }

  // -- message listing / search ---------------------------------------------------

  private async labelNameMap(): Promise<Map<string, string>> {
    const map = new Map<string, string>();
    for (const l of await this.listLabels()) map.set(l.id!, l.name!);
    return map;
  }

  private toSearchable(doc: MessageDoc, labelNames: Map<string, string>): SearchableMessage {
    return {
      from: doc.hFrom,
      to: doc.hTo,
      cc: doc.hCc,
      bcc: doc.hBcc,
      deliveredTo: doc.hDeliveredTo,
      listId: doc.hListId,
      subject: doc.hSubject,
      bodyText: doc.bodyText,
      labelIds: doc.labelIds,
      labelNamesLower: doc.labelIds.map((id) => (labelNames.get(id) ?? id).toLowerCase()),
      filenames: doc.filenames,
      hasAttachment: doc.hasAttachment,
      rfc822MsgId: doc.hMsgId,
      internalDate: doc.internalDate,
      sizeEstimate: doc.sizeEstimate,
    };
  }

  async queryMessages(opts: {
    q?: string;
    labelIds?: string[];
    includeSpamTrash?: boolean;
  }): Promise<MessageDoc[]> {
    const all = (await this.store.list(this.mailbox, "messages")) as MessageDoc[];
    const labelNames = await this.labelNameMap();
    const queryAst = opts.q ? parseQuery(opts.q) : null;
    const explicitlyWantsSpamTrash =
      opts.includeSpamTrash ||
      opts.labelIds?.some((l) => l === "SPAM" || l === "TRASH") ||
      (opts.q ? /in:\s*(spam|trash|anywhere)|label:\s*(spam|trash)/i.test(opts.q) : false);

    const out = all.filter((doc) => {
      if (
        !explicitlyWantsSpamTrash &&
        (doc.labelIds.includes("SPAM") || doc.labelIds.includes("TRASH"))
      ) {
        return false;
      }
      if (opts.labelIds && !opts.labelIds.every((l) => doc.labelIds.includes(l))) return false;
      if (queryAst && !matchQuery(queryAst, this.toSearchable(doc, labelNames))) return false;
      return true;
    });
    // Newest first, matching Gmail.
    out.sort((a, b) => b.internalDate - a.internalDate || (a.id < b.id ? 1 : -1));
    return out;
  }

  private decodePageToken(token: string | undefined): number {
    if (!token) return 0;
    try {
      const obj = JSON.parse(new TextDecoder().decode(decodeBase64Url(token)));
      if (typeof obj.o === "number" && obj.o >= 0) return obj.o;
    } catch {
      // fallthrough
    }
    throw err.invalidArgument("Invalid pageToken");
  }

  private encodePageToken(offset: number): string {
    return encodeBase64Url(utf8Encode(JSON.stringify({ o: offset })));
  }

  async listMessages(opts: {
    q?: string;
    labelIds?: string[];
    includeSpamTrash?: boolean;
    maxResults?: number;
    pageToken?: string;
  }): Promise<ListMessagesResponse> {
    for (const l of opts.labelIds ?? []) {
      if (!(await this.labelExists(l))) throw err.invalidArgument(`Invalid label: ${l}`);
    }
    const matched = await this.queryMessages(opts);
    const offset = this.decodePageToken(opts.pageToken);
    const max = Math.min(Math.max(opts.maxResults ?? 100, 1), 500);
    const page = matched.slice(offset, offset + max);
    const res: ListMessagesResponse = {
      messages: page.map((m) => ({ id: m.id, threadId: m.threadId })),
      resultSizeEstimate: matched.length,
    };
    if (offset + max < matched.length) res.nextPageToken = this.encodePageToken(offset + max);
    if (page.length === 0) delete res.messages;
    return res;
  }

  async listThreads(opts: {
    q?: string;
    labelIds?: string[];
    includeSpamTrash?: boolean;
    maxResults?: number;
    pageToken?: string;
  }): Promise<ListThreadsResponse> {
    for (const l of opts.labelIds ?? []) {
      if (!(await this.labelExists(l))) throw err.invalidArgument(`Invalid label: ${l}`);
    }
    const matched = await this.queryMessages(opts);
    const seen = new Set<string>();
    const threads: { id: string; snippet: string; historyId: string }[] = [];
    for (const m of matched) {
      if (seen.has(m.threadId)) continue;
      seen.add(m.threadId);
      threads.push({ id: m.threadId, snippet: m.snippet, historyId: m.historyId });
    }
    const offset = this.decodePageToken(opts.pageToken);
    const max = Math.min(Math.max(opts.maxResults ?? 100, 1), 500);
    const page = threads.slice(offset, offset + max);
    const res: ListThreadsResponse = {
      threads: page,
      resultSizeEstimate: threads.length,
    };
    if (offset + max < threads.length) res.nextPageToken = this.encodePageToken(offset + max);
    if (page.length === 0) delete res.threads;
    return res;
  }

  // -- message mutations -----------------------------------------------------------

  private async validateModifyLabels(add: string[], remove: string[]): Promise<void> {
    for (const id of [...add, ...remove]) {
      if (IMMUTABLE_LABEL_IDS.has(id)) throw err.invalidArgument(`Invalid label: ${id}`);
      if (!(await this.labelExists(id))) throw err.invalidArgument(`Invalid label: ${id}`);
    }
  }

  async modifyMessage(id: string, add: string[], remove: string[]): Promise<MessageDoc> {
    await this.validateModifyLabels(add, remove);
    const doc = await this.getMessageDoc(id);
    const removed = doc.labelIds.filter((l) => remove.includes(l));
    const before = new Set(doc.labelIds);
    const added = add.filter((l) => !before.has(l));
    doc.labelIds = [...new Set([...doc.labelIds.filter((l) => !remove.includes(l)), ...add])];
    if (added.length > 0) doc.historyId = await this.record("labelAdded", doc, added);
    if (removed.length > 0) doc.historyId = await this.record("labelRemoved", doc, removed);
    await this.store.put(this.mailbox, "messages", id, doc);
    return doc;
  }

  async trashMessage(id: string): Promise<MessageDoc> {
    const doc = await this.getMessageDoc(id);
    const add = doc.labelIds.includes("TRASH") ? [] : ["TRASH"];
    const remove = doc.labelIds.includes("INBOX") ? ["INBOX"] : [];
    if (add.length === 0 && remove.length === 0) return doc;
    return this.applyLabelChange(doc, add, remove);
  }

  async untrashMessage(id: string): Promise<MessageDoc> {
    const doc = await this.getMessageDoc(id);
    if (!doc.labelIds.includes("TRASH")) return doc;
    return this.applyLabelChange(doc, [], ["TRASH"]);
  }

  private async applyLabelChange(
    doc: MessageDoc,
    add: string[],
    remove: string[],
  ): Promise<MessageDoc> {
    doc.labelIds = [...new Set([...doc.labelIds.filter((l) => !remove.includes(l)), ...add])];
    if (add.length > 0) doc.historyId = await this.record("labelAdded", doc, add);
    if (remove.length > 0) doc.historyId = await this.record("labelRemoved", doc, remove);
    await this.store.put(this.mailbox, "messages", doc.id, doc);
    return doc;
  }

  async deleteMessage(id: string): Promise<void> {
    const doc = await this.getMessageDoc(id);
    await this.record("messageDeleted", doc);
    await this.store.delete(this.mailbox, "messages", id);
    await this.store.deleteBlob(this.mailbox, id);
    if (doc.hMsgId) await this.store.delete(this.mailbox, "msgids", encodeURIComponent(doc.hMsgId));
    const thread = (await this.store.get(this.mailbox, "threads", doc.threadId)) as ThreadDoc | null;
    if (thread) {
      thread.messageIds = thread.messageIds.filter((m) => m !== id);
      if (thread.messageIds.length === 0) {
        await this.store.delete(this.mailbox, "threads", doc.threadId);
      } else {
        await this.store.put(this.mailbox, "threads", doc.threadId, thread);
      }
    }
    // Delete any draft pointing at this message.
    const drafts = (await this.store.list(this.mailbox, "drafts")) as DraftDoc[];
    for (const d of drafts) {
      if (d.messageId === id) await this.store.delete(this.mailbox, "drafts", d.id);
    }
  }

  // -- threads -------------------------------------------------------------------

  async getThreadDoc(id: string): Promise<ThreadDoc> {
    const doc = (await this.store.get(this.mailbox, "threads", id)) as ThreadDoc | null;
    if (!doc) throw err.notFound();
    return doc;
  }

  async threadMessageDocs(thread: ThreadDoc): Promise<MessageDoc[]> {
    const docs: MessageDoc[] = [];
    for (const id of thread.messageIds) {
      const d = (await this.store.get(this.mailbox, "messages", id)) as MessageDoc | null;
      if (d) docs.push(d);
    }
    docs.sort((a, b) => a.internalDate - b.internalDate || (a.id < b.id ? -1 : 1));
    return docs;
  }

  async renderThread(id: string, format: string, metadataHeaders?: string[]): Promise<Thread> {
    const thread = await this.getThreadDoc(id);
    const docs = await this.threadMessageDocs(thread);
    if (docs.length === 0) throw err.notFound();
    const messages: Message[] = [];
    for (const d of docs) messages.push(await this.renderMessage(d, format, metadataHeaders));
    return {
      id: thread.id,
      historyId: thread.historyId,
      snippet: docs[docs.length - 1]!.snippet,
      messages,
    };
  }

  async modifyThread(id: string, add: string[], remove: string[]): Promise<void> {
    await this.validateModifyLabels(add, remove);
    const thread = await this.getThreadDoc(id);
    for (const mid of thread.messageIds) {
      const doc = (await this.store.get(this.mailbox, "messages", mid)) as MessageDoc | null;
      if (doc) await this.applyLabelChange(doc, add, remove);
    }
  }

  async trashThread(id: string): Promise<void> {
    const thread = await this.getThreadDoc(id);
    for (const mid of thread.messageIds) {
      await this.trashMessage(mid).catch(() => {});
    }
  }

  async untrashThread(id: string): Promise<void> {
    const thread = await this.getThreadDoc(id);
    for (const mid of thread.messageIds) {
      await this.untrashMessage(mid).catch(() => {});
    }
  }

  async deleteThread(id: string): Promise<void> {
    const thread = await this.getThreadDoc(id);
    for (const mid of [...thread.messageIds]) {
      await this.deleteMessage(mid).catch(() => {});
    }
  }

  async renderThreadStub(id: string): Promise<Thread> {
    const thread = await this.getThreadDoc(id);
    const docs = await this.threadMessageDocs(thread);
    return { id: thread.id, historyId: thread.historyId, snippet: docs[docs.length - 1]?.snippet };
  }

  // -- sending ---------------------------------------------------------------------

  /** Ensure a Message-ID and Date header; returns possibly rewritten raw. */
  private finalizeOutgoing(raw: Uint8Array): { raw: Uint8Array; messageId: string; mime: MimeNode } {
    let mime = parseMime(raw);
    const headers: string[] = [];
    let messageId = getHeader(mime.headers, "Message-ID") ?? "";
    if (!messageId) {
      const from = parseAddressList(getHeader(mime.headers, "From"))[0]?.address ?? this.mailbox;
      const domain = from.split("@")[1] ?? "localhost";
      messageId = newRfcMessageId(domain, this.now());
      headers.push(`Message-ID: ${messageId}`);
    }
    if (!getHeader(mime.headers, "Date")) {
      headers.push(`Date: ${new Date(this.now()).toUTCString().replace("GMT", "+0000")}`);
    }
    if (headers.length > 0) {
      const prefix = utf8Encode(headers.join("\r\n") + "\r\n");
      const combined = new Uint8Array(prefix.length + raw.length);
      combined.set(prefix, 0);
      combined.set(raw, prefix.length);
      raw = combined;
      mime = parseMime(raw);
    }
    return { raw, messageId, mime };
  }

  async sendMessage(rawB64: string | undefined, threadId?: string): Promise<MessageDoc> {
    if (!this.driver.transport) throw err.notImplemented("Sending mail");
    if (!rawB64) throw err.invalidArgument("'raw' RFC822 payload message string or uploading message via /upload/* URL required");
    let rawBytes: Uint8Array;
    try {
      rawBytes = decodeBase64Url(rawB64);
    } catch {
      throw err.invalidArgument("Invalid value for ByteString: " + rawB64.slice(0, 32));
    }
    const { raw, messageId, mime } = this.finalizeOutgoing(rawBytes);

    const from = parseAddressList(getHeader(mime.headers, "From"))[0]?.address ?? this.mailbox;
    const recipients = [
      ...parseAddressList(getHeader(mime.headers, "To")),
      ...parseAddressList(getHeader(mime.headers, "Cc")),
      ...parseAddressList(getHeader(mime.headers, "Bcc")),
    ].map((a) => a.address);
    if (recipients.length === 0) throw err.invalidArgument("Recipient address required");

    await this.driver.transport.send({
      mailbox: this.mailbox,
      raw,
      from,
      to: recipients,
      messageId,
    });

    return this.ingestMessage(raw, ["SENT"], {
      threadId,
      internalDateSource: "receivedTime",
    });
  }

  // -- drafts ------------------------------------------------------------------------

  async createDraft(rawB64: string | undefined, threadId?: string): Promise<Draft> {
    let raw: Uint8Array;
    if (rawB64) {
      try {
        raw = decodeBase64Url(rawB64);
      } catch {
        throw err.invalidArgument("Invalid value for ByteString: " + rawB64.slice(0, 32));
      }
    } else {
      raw = new Uint8Array(0);
    }
    const msg = await this.ingestMessage(raw, ["DRAFT"], { threadId });
    const draft: DraftDoc = { id: newDraftId(this.now()), messageId: msg.id };
    await this.store.put(this.mailbox, "drafts", draft.id, draft);
    return { id: draft.id, message: { id: msg.id, threadId: msg.threadId } };
  }

  async getDraftDoc(id: string): Promise<DraftDoc> {
    const doc = (await this.store.get(this.mailbox, "drafts", id)) as DraftDoc | null;
    if (!doc) throw err.notFound();
    return doc;
  }

  async renderDraft(id: string, format: string, metadataHeaders?: string[]): Promise<Draft> {
    const doc = await this.getDraftDoc(id);
    const msg = await this.getMessageDoc(doc.messageId);
    return { id: doc.id, message: await this.renderMessage(msg, format, metadataHeaders) };
  }

  async listDrafts(opts: {
    q?: string;
    includeSpamTrash?: boolean;
    maxResults?: number;
    pageToken?: string;
  }): Promise<ListDraftsResponse> {
    const draftDocs = (await this.store.list(this.mailbox, "drafts")) as DraftDoc[];
    const byMessageId = new Map(draftDocs.map((d) => [d.messageId, d]));
    const matched = (
      await this.queryMessages({
        q: opts.q,
        labelIds: ["DRAFT"],
        includeSpamTrash: opts.includeSpamTrash,
      })
    ).filter((m) => byMessageId.has(m.id));
    const offset = this.decodePageToken(opts.pageToken);
    const max = Math.min(Math.max(opts.maxResults ?? 100, 1), 500);
    const page = matched.slice(offset, offset + max);
    const res: ListDraftsResponse = {
      drafts: page.map((m) => ({
        id: byMessageId.get(m.id)!.id,
        message: { id: m.id, threadId: m.threadId },
      })),
      resultSizeEstimate: matched.length,
    };
    if (offset + max < matched.length) res.nextPageToken = this.encodePageToken(offset + max);
    if (page.length === 0) delete res.drafts;
    return res;
  }

  async updateDraft(id: string, rawB64: string | undefined, threadId?: string): Promise<Draft> {
    const doc = await this.getDraftDoc(id);
    // Replace the underlying message (Gmail gives the draft's message a new id).
    const old = await this.getMessageDoc(doc.messageId).catch(() => null);
    if (old) await this.deleteMessage(old.id);
    let raw: Uint8Array;
    try {
      raw = rawB64 ? decodeBase64Url(rawB64) : new Uint8Array(0);
    } catch {
      throw err.invalidArgument("Invalid value for ByteString: " + (rawB64 ?? "").slice(0, 32));
    }
    const msg = await this.ingestMessage(raw, ["DRAFT"], { threadId });
    doc.messageId = msg.id;
    await this.store.put(this.mailbox, "drafts", id, doc);
    return { id, message: { id: msg.id, threadId: msg.threadId } };
  }

  async deleteDraft(id: string): Promise<void> {
    const doc = await this.getDraftDoc(id);
    await this.store.delete(this.mailbox, "drafts", id);
    await this.deleteMessage(doc.messageId).catch(() => {});
  }

  async sendDraft(id: string): Promise<MessageDoc> {
    const doc = await this.getDraftDoc(id);
    const msg = await this.getMessageDoc(doc.messageId);
    const raw = await this.getRaw(msg.id);
    const threadId = msg.threadId !== msg.id ? msg.threadId : undefined;
    const sent = await this.sendMessage(encodeBase64Url(raw), threadId);
    await this.store.delete(this.mailbox, "drafts", id);
    await this.deleteMessage(msg.id).catch(() => {});
    return sent;
  }

  // -- history ------------------------------------------------------------------------

  async listHistory(opts: {
    startHistoryId?: string;
    historyTypes?: string[];
    labelId?: string;
    maxResults?: number;
    pageToken?: string;
  }): Promise<ListHistoryResponse> {
    const current = await this.currentHistoryId();
    if (!opts.startHistoryId) {
      throw err.invalidArgument("Missing required parameter: startHistoryId");
    }
    const start = Number(opts.startHistoryId);
    if (!Number.isFinite(start) || start < 0) {
      throw err.invalidArgument(`Invalid startHistoryId: ${opts.startHistoryId}`);
    }
    if (start > Number(current)) throw err.notFound();

    const typeFilter = new Set(
      (opts.historyTypes ?? []).map((t) => t.toLowerCase()),
    );
    const wantKind = (kind: HistoryKind) =>
      typeFilter.size === 0 || typeFilter.has(kind.toLowerCase());

    const docs = (await this.store.list(this.mailbox, "history")) as HistoryDoc[];
    const filtered = docs.filter((d) => {
      if (Number(d.historyId) <= start) return false;
      if (!wantKind(d.kind)) return false;
      if (opts.labelId && !d.labelIds.includes(opts.labelId) && !d.changedLabelIds?.includes(opts.labelId)) {
        return false;
      }
      return true;
    });

    const offset = this.decodePageToken(opts.pageToken);
    const max = Math.min(Math.max(opts.maxResults ?? 100, 1), 500);
    const page = filtered.slice(offset, offset + max);

    const history: History[] = page.map((d) => {
      const stub = { id: d.messageId, threadId: d.threadId };
      const full = { ...stub, labelIds: d.labelIds };
      const item: History = { id: d.historyId, messages: [stub] };
      switch (d.kind) {
        case "messageAdded":
          item.messagesAdded = [{ message: full }];
          break;
        case "messageDeleted":
          item.messagesDeleted = [{ message: full }];
          break;
        case "labelAdded":
          item.labelsAdded = [{ message: full, labelIds: d.changedLabelIds ?? [] }];
          break;
        case "labelRemoved":
          item.labelsRemoved = [{ message: full, labelIds: d.changedLabelIds ?? [] }];
          break;
      }
      return item;
    });

    const res: ListHistoryResponse = { historyId: current };
    if (history.length > 0) res.history = history;
    if (offset + max < filtered.length) res.nextPageToken = this.encodePageToken(offset + max);
    return res;
  }

  // -- profile & watch -----------------------------------------------------------------

  async getProfile(): Promise<Profile> {
    return {
      emailAddress: this.mailbox,
      messagesTotal: await this.store.count(this.mailbox, "messages"),
      threadsTotal: await this.store.count(this.mailbox, "threads"),
      historyId: await this.currentHistoryId(),
    };
  }

  async watch(body: {
    topicName?: string;
    labelIds?: string[];
    labelFilterAction?: string;
    labelFilterBehavior?: string;
  }): Promise<WatchResponse> {
    if (!this.driver.notifications) throw err.notImplemented("users.watch");
    if (!body.topicName) throw err.invalidArgument("Invalid topicName does not match projects/*/topics/*");
    const historyId = await this.currentHistoryId();
    const expiration = this.now() + 7 * 24 * 3600 * 1000;
    await this.store.put(this.mailbox, "watch", "current", {
      id: "current",
      topicName: body.topicName,
      labelIds: body.labelIds ?? [],
      labelFilterAction: body.labelFilterAction ?? body.labelFilterBehavior ?? "include",
      expiration,
    });
    return { historyId, expiration: String(expiration) };
  }

  async stop(): Promise<void> {
    await this.store.delete(this.mailbox, "watch", "current");
  }

  // -- delivery (called by the host when inbound mail arrives) ---------------------------

  async deliver(
    raw: Uint8Array,
    opts: { labelIds?: string[]; internalDate?: number } = {},
  ): Promise<MessageDoc> {
    const labelIds = opts.labelIds ?? ["INBOX", "UNREAD"];
    let doc = await this.ingestMessage(raw, labelIds, {
      internalDateSource: "receivedTime",
      internalDateOverride: opts.internalDate,
    });
    doc = await this.applyFilters(doc);
    return doc;
  }

  private async applyFilters(doc: MessageDoc): Promise<MessageDoc> {
    const filters = await this.store.list(this.mailbox, "filters");
    if (filters.length === 0) return doc;
    const labelNames = await this.labelNameMap();
    const searchable = this.toSearchable(doc, labelNames);
    for (const f of filters) {
      const criteria = (f.criteria ?? {}) as Record<string, unknown>;
      const action = (f.action ?? {}) as Record<string, unknown>;
      if (!this.filterMatches(criteria, searchable)) continue;
      const add = (action.addLabelIds as string[] | undefined) ?? [];
      const remove = (action.removeLabelIds as string[] | undefined) ?? [];
      if (add.length > 0 || remove.length > 0) {
        doc = await this.applyLabelChange(doc, add, remove);
      }
      const forward = action.forward as string | undefined;
      if (forward && this.driver.transport) {
        const raw = await this.getRaw(doc.id);
        await this.driver.transport
          .send({
            mailbox: this.mailbox,
            raw,
            from: this.mailbox,
            to: [forward],
            messageId: doc.hMsgId || `<fwd-${doc.id}@${this.mailbox.split("@")[1] ?? "localhost"}>`,
          })
          .catch(() => {});
      }
    }
    return doc;
  }

  private filterMatches(criteria: Record<string, unknown>, msg: SearchableMessage): boolean {
    const inc = (hay: string[], needle: unknown) =>
      typeof needle !== "string" || hay.some((h) => h.includes(needle.toLowerCase()));
    if (!inc(msg.from, criteria.from)) return false;
    if (!inc(msg.to, criteria.to)) return false;
    if (
      typeof criteria.subject === "string" &&
      !msg.subject.toLowerCase().includes(criteria.subject.toLowerCase())
    ) {
      return false;
    }
    if (typeof criteria.query === "string" && !matchQuery(parseQuery(criteria.query), msg)) {
      return false;
    }
    if (
      typeof criteria.negatedQuery === "string" &&
      matchQuery(parseQuery(criteria.negatedQuery), msg)
    ) {
      return false;
    }
    if (criteria.hasAttachment === true && !msg.hasAttachment) return false;
    if (typeof criteria.size === "number" && criteria.size > 0) {
      const cmp = criteria.sizeComparison;
      if (cmp === "larger" && !(msg.sizeEstimate > criteria.size)) return false;
      if (cmp === "smaller" && !(msg.sizeEstimate < criteria.size)) return false;
    }
    return true;
  }
}
