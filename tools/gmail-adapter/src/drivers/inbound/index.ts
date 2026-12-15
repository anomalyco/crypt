/**
 * Inbound (inbound.new) driver.
 *
 * - Transport: submits outbound mail through Inbound's e2 API
 *   (`POST /api/e2/emails`), decomposing our raw RFC 5322 message into
 *   Inbound's structured send request (headers, bodies, attachments —
 *   including In-Reply-To/References so provider-side threading still works).
 * - Delivery: `handleInboundWebhook()` maps Inbound's `email.received`
 *   webhook payload (which carries the full raw MIME) into `adapter.deliver()`.
 * - Store: bring your own (SqliteStore for single-node, or implement Store
 *   over your own Postgres — see docs/INTEGRATION.md).
 *
 * Deploying inside Inbound itself? Implement `Store` over Drizzle instead and
 * keep this Transport; everything else is identical.
 */

import type { SendInput, Store, Transport, Driver, NotificationSink } from "../../driver";
import type { GmailAdapter } from "../../index";
import type { Message } from "../../generated/types";
import {
  decodeTextBody,
  decodedBody,
  getHeader,
  getHeaderAll,
  parseMime,
  type MimeNode,
} from "../../core/mime/parse";
import { decodeEncodedWords } from "../../core/mime/rfc2047";

export interface InboundDriverOptions {
  /** Inbound API key (Bearer). */
  apiKey: string;
  /** API origin, default https://inbound.new */
  baseUrl?: string;
  /** Durable store for adapter state (labels, threads, history, settings...). */
  store: Store;
  /** Optional pub/sub bridge for users.watch. */
  notifications?: NotificationSink;
  fetchImpl?: typeof fetch;
}

interface InboundSendRequest {
  from: string;
  to: string[];
  cc?: string[];
  bcc?: string[];
  reply_to?: string[];
  subject: string;
  text?: string;
  html?: string;
  headers?: Record<string, string>;
  attachments?: { filename: string; content: string; content_type?: string }[];
}

/** Headers that must not be forwarded as custom headers (Inbound sets them). */
const MANAGED_HEADERS = new Set([
  "from",
  "to",
  "cc",
  "bcc",
  "reply-to",
  "subject",
  "date",
  "mime-version",
  "content-type",
  "content-transfer-encoding",
]);

function collectParts(node: MimeNode): { texts: MimeNode[]; htmls: MimeNode[]; attachments: MimeNode[] } {
  const out = { texts: [] as MimeNode[], htmls: [] as MimeNode[], attachments: [] as MimeNode[] };
  const visit = (n: MimeNode) => {
    if (n.children.length > 0) {
      n.children.forEach(visit);
      return;
    }
    const filename = n.dispositionParams["filename"] ?? n.params["name"] ?? "";
    if (filename) out.attachments.push(n);
    else if (n.mimeType === "text/plain") out.texts.push(n);
    else if (n.mimeType === "text/html") out.htmls.push(n);
    else out.attachments.push(n);
  };
  visit(node);
  return out;
}

function toBase64(bytes: Uint8Array): string {
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin);
}

/** Decompose a raw RFC 5322 message into Inbound's structured send request. */
export function rawToInboundSend(raw: Uint8Array): InboundSendRequest {
  const mime = parseMime(raw);
  const h = (name: string) => getHeader(mime.headers, name);
  const listOf = (name: string): string[] =>
    getHeaderAll(mime.headers, name)
      .flatMap((v) => v.split(","))
      .map((v) => decodeEncodedWords(v.trim()))
      .filter(Boolean);

  const { texts, htmls, attachments } = collectParts(mime);

  const custom: Record<string, string> = {};
  for (const header of mime.headers) {
    const lower = header.name.toLowerCase();
    if (MANAGED_HEADERS.has(lower)) continue;
    if (lower.startsWith("content-")) continue;
    custom[header.name] = header.value;
  }

  return {
    from: decodeEncodedWords(h("From") ?? ""),
    to: listOf("To"),
    ...(listOf("Cc").length ? { cc: listOf("Cc") } : {}),
    ...(listOf("Bcc").length ? { bcc: listOf("Bcc") } : {}),
    ...(listOf("Reply-To").length ? { reply_to: listOf("Reply-To") } : {}),
    subject: decodeEncodedWords(h("Subject") ?? ""),
    ...(texts.length ? { text: texts.map((t) => decodeTextBody(t)).join("\n") } : {}),
    ...(htmls.length ? { html: htmls.map((t) => decodeTextBody(t)).join("\n") } : {}),
    ...(Object.keys(custom).length ? { headers: custom } : {}),
    ...(attachments.length
      ? {
          attachments: attachments.map((a) => ({
            filename: a.dispositionParams["filename"] ?? a.params["name"] ?? "attachment",
            content: toBase64(decodedBody(a)),
            content_type: a.mimeType,
          })),
        }
      : {}),
  };
}

export class InboundTransport implements Transport {
  private readonly baseUrl: string;
  private readonly apiKey: string;
  private readonly fetchImpl: typeof fetch;

  constructor(opts: { apiKey: string; baseUrl?: string; fetchImpl?: typeof fetch }) {
    this.apiKey = opts.apiKey;
    this.baseUrl = (opts.baseUrl ?? "https://inbound.new").replace(/\/$/, "");
    this.fetchImpl = opts.fetchImpl ?? fetch;
  }

  async send(input: SendInput): Promise<{ providerMessageId?: string }> {
    const body = rawToInboundSend(input.raw);
    const res = await this.fetchImpl(`${this.baseUrl}/api/e2/emails`, {
      method: "POST",
      headers: {
        authorization: `Bearer ${this.apiKey}`,
        "content-type": "application/json",
        "idempotency-key": input.messageId,
      },
      body: JSON.stringify(body),
    });
    if (!res.ok) {
      const text = await res.text().catch(() => "");
      throw new Error(`Inbound send failed (${res.status}): ${text.slice(0, 500)}`);
    }
    const json = (await res.json()) as { id?: string; message_id?: string };
    return { providerMessageId: json.id ?? json.message_id };
  }
}

export function createInboundDriver(opts: InboundDriverOptions): Driver {
  return {
    store: opts.store,
    transport: new InboundTransport(opts),
    ...(opts.notifications ? { notifications: opts.notifications } : {}),
  };
}

// ---------------------------------------------------------------------------
// Webhook ingestion
// ---------------------------------------------------------------------------

/** Subset of Inbound's `email.received` webhook payload that we consume. */
export interface InboundWebhookPayloadLite {
  event: string;
  email?: {
    recipient?: string;
    receivedAt?: string;
    parsedData?: { raw?: string };
  };
}

export function isInboundEmailReceived(payload: unknown): payload is InboundWebhookPayloadLite {
  return (
    !!payload &&
    typeof payload === "object" &&
    (payload as InboundWebhookPayloadLite).event === "email.received"
  );
}

/**
 * Feed an Inbound `email.received` webhook into the adapter.
 *
 * @param mailboxFor maps the delivery recipient to the Gmail-adapter mailbox
 *                   (defaults to the recipient address itself).
 */
export async function handleInboundWebhook(
  adapter: GmailAdapter,
  payload: unknown,
  opts: { mailboxFor?: (recipient: string) => string | null } = {},
): Promise<Message | null> {
  if (!isInboundEmailReceived(payload)) return null;
  const email = payload.email;
  const raw = email?.parsedData?.raw;
  const recipient = email?.recipient;
  if (!raw || !recipient) return null;
  const mailbox = opts.mailboxFor ? opts.mailboxFor(recipient) : recipient;
  if (!mailbox) return null;
  const internalDate = email?.receivedAt ? Date.parse(email.receivedAt) : undefined;
  return adapter.deliver(mailbox, new TextEncoder().encode(raw), {
    ...(internalDate && !Number.isNaN(internalDate) ? { internalDate } : {}),
  });
}
