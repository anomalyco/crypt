/**
 * Compose an RFC 5322 message from structured input. Used by provider drivers
 * that receive structured send requests, and by tests.
 */

import { encodeBase64Url, utf8Encode } from "../base64url";
import { encodeHeaderValue } from "./rfc2047";

export interface ComposeAttachment {
  filename: string;
  contentType?: string;
  /** Raw bytes or base64 string. */
  content: Uint8Array | string;
  contentId?: string;
  inline?: boolean;
}

export interface ComposeInput {
  from: string;
  to?: string | string[];
  cc?: string | string[];
  bcc?: string | string[];
  replyTo?: string | string[];
  subject?: string;
  text?: string;
  html?: string;
  headers?: Record<string, string>;
  attachments?: ComposeAttachment[];
  date?: Date;
  messageId?: string;
  inReplyTo?: string;
  references?: string[];
}

function list(v: string | string[] | undefined): string {
  if (!v) return "";
  return Array.isArray(v) ? v.join(", ") : v;
}

function foldBase64(b64: string): string {
  return b64.replace(/(.{76})/g, "$1\r\n");
}

function qpEncode(text: string): string {
  const bytes = utf8Encode(text);
  let out = "";
  let lineLen = 0;
  for (const b of bytes) {
    let chunk: string;
    if (b === 0x0a) {
      out += "\r\n";
      lineLen = 0;
      continue;
    }
    if (b === 0x0d) continue;
    if ((b >= 33 && b <= 126 && b !== 61) || b === 32 || b === 9) {
      chunk = String.fromCharCode(b);
    } else {
      chunk = `=${b.toString(16).toUpperCase().padStart(2, "0")}`;
    }
    if (lineLen + chunk.length > 75) {
      out += "=\r\n";
      lineLen = 0;
    }
    out += chunk;
    lineLen += chunk.length;
  }
  return out;
}

function toBase64(content: Uint8Array | string): string {
  if (typeof content === "string") return content.replace(/\s/g, "");
  let bin = "";
  for (const b of content) bin += String.fromCharCode(b);
  return btoa(bin);
}

let boundarySeq = 0;
function newBoundary(): string {
  return `----=_gma_${Date.now().toString(36)}_${(boundarySeq++).toString(36)}`;
}

export function composeMime(input: ComposeInput): Uint8Array {
  const headers: string[] = [];
  const push = (name: string, value: string | undefined) => {
    if (value) headers.push(`${name}: ${encodeHeaderValue(value)}`);
  };

  push("From", input.from);
  push("To", list(input.to));
  push("Cc", list(input.cc));
  push("Bcc", list(input.bcc));
  push("Reply-To", list(input.replyTo));
  push("Subject", input.subject ?? "");
  headers.push(`Date: ${(input.date ?? new Date()).toUTCString().replace("GMT", "+0000")}`);
  if (input.messageId) push("Message-ID", input.messageId);
  if (input.inReplyTo) push("In-Reply-To", input.inReplyTo);
  if (input.references?.length) push("References", input.references.join(" "));
  headers.push("MIME-Version: 1.0");
  for (const [k, v] of Object.entries(input.headers ?? {})) {
    if (/^(from|to|cc|bcc|subject|date|mime-version|content-type)$/i.test(k)) continue;
    push(k, v);
  }

  const textPart = (type: string, content: string) =>
    [
      `Content-Type: ${type}; charset=UTF-8`,
      "Content-Transfer-Encoding: quoted-printable",
      "",
      qpEncode(content),
    ].join("\r\n");

  const attachmentPart = (a: ComposeAttachment) => {
    const type = a.contentType ?? "application/octet-stream";
    const disposition = a.inline ? "inline" : "attachment";
    const lines = [
      `Content-Type: ${type}; name="${a.filename}"`,
      "Content-Transfer-Encoding: base64",
      `Content-Disposition: ${disposition}; filename="${a.filename}"`,
    ];
    if (a.contentId) lines.push(`Content-ID: <${a.contentId.replace(/^<|>$/g, "")}>`);
    lines.push("", foldBase64(toBase64(a.content)));
    return lines.join("\r\n");
  };

  const multipart = (type: string, parts: string[]): string => {
    const boundary = newBoundary();
    const head = `Content-Type: multipart/${type}; boundary="${boundary}"`;
    const body = parts.map((p) => `--${boundary}\r\n${p}`).join("\r\n") + `\r\n--${boundary}--`;
    return `${head}\r\n\r\n${body}`;
  };

  // Build the body structure.
  let structure: string;
  const hasText = input.text !== undefined;
  const hasHtml = input.html !== undefined;
  const attachments = input.attachments ?? [];

  let contentSection: string;
  if (hasText && hasHtml) {
    contentSection = multipart("alternative", [
      textPart("text/plain", input.text!),
      textPart("text/html", input.html!),
    ]);
  } else if (hasHtml) {
    contentSection = textPart("text/html", input.html!);
  } else {
    contentSection = textPart("text/plain", input.text ?? "");
  }

  if (attachments.length > 0) {
    structure = multipart("mixed", [contentSection, ...attachments.map(attachmentPart)]);
  } else {
    structure = contentSection;
  }

  const message = headers.join("\r\n") + "\r\n" + structure + "\r\n";
  return utf8Encode(message);
}

/** Convenience: compose directly to the base64url `raw` field. */
export function composeRaw(input: ComposeInput): string {
  return encodeBase64Url(composeMime(input));
}
