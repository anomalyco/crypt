/**
 * MimeNode -> Gmail `MessagePart` payload, snippet generation, and header
 * extraction helpers that mirror Gmail v1 semantics.
 */

import type { MessagePart, MessagePartHeader } from "../../generated/types";
import { decodeBase64Url, encodeBase64Url, utf8Encode } from "../base64url";
import {
  decodeTextBody,
  decodedBody,
  getHeader,
  type MimeNode,
} from "./parse";
import { decodeEncodedWords } from "./rfc2047";

/** Encode/decode opaque attachment ids (Gmail's are opaque tokens too). */
export function makeAttachmentId(messageId: string, partId: string): string {
  return encodeBase64Url(utf8Encode(JSON.stringify({ m: messageId, p: partId })));
}

export function parseAttachmentId(attachmentId: string): { m: string; p: string } | null {
  try {
    const json = new TextDecoder().decode(decodeBase64Url(attachmentId));
    const obj = JSON.parse(json);
    if (typeof obj.m === "string" && typeof obj.p === "string") return obj;
    return null;
  } catch {
    return null;
  }
}

function toGmailHeaders(node: MimeNode): MessagePartHeader[] {
  return node.headers.map((h) => ({ name: h.name, value: decodeEncodedWords(h.value) }));
}

function partFilename(node: MimeNode): string {
  const name = node.dispositionParams["filename"] ?? node.params["name"] ?? "";
  return decodeEncodedWords(name);
}

/**
 * Convert a parsed MIME tree into Gmail's MessagePart.
 *
 * Rules (mirroring live Gmail):
 * - top-level partId is "", children are "0", "1", nested "0.0"...
 * - multipart nodes: body = { size: 0 }, children in `parts`
 * - text/* leaf without filename: body.data = base64url(decoded utf-8 text)
 * - anything else (or has filename): body.attachmentId + size, no inline data
 */
export function toMessagePart(node: MimeNode, messageId: string, partId = ""): MessagePart {
  const filename = partFilename(node);
  const base: MessagePart = {
    partId,
    mimeType: node.mimeType,
    filename,
    headers: toGmailHeaders(node),
  };

  if (node.children.length > 0) {
    return {
      ...base,
      body: { size: 0 },
      parts: node.children.map((child, i) =>
        toMessagePart(child, messageId, partId === "" ? String(i) : `${partId}.${i}`),
      ),
    };
  }

  const isInlineText = node.mimeType.startsWith("text/") && filename === "";
  if (isInlineText) {
    const text = decodeTextBody(node);
    const bytes = utf8Encode(text);
    return { ...base, body: { size: bytes.length, data: encodeBase64Url(bytes) } };
  }

  const decoded = decodedBody(node);
  return {
    ...base,
    body: {
      size: decoded.length,
      attachmentId: makeAttachmentId(messageId, partId === "" ? "0" : partId),
    },
  };
}

/** Metadata-format payload: headers only, optionally filtered. */
export function toMetadataPart(node: MimeNode, metadataHeaders?: string[]): MessagePart {
  let headers = toGmailHeaders(node);
  if (metadataHeaders && metadataHeaders.length > 0) {
    const wanted = new Set(metadataHeaders.map((h) => h.toLowerCase()));
    headers = headers.filter((h) => wanted.has((h.name ?? "").toLowerCase()));
  }
  return { partId: "", mimeType: node.mimeType, filename: "", headers, body: { size: 0 } };
}

/** Find a leaf part by Gmail partId ("" or "0", "1.0", ...). */
export function findPart(node: MimeNode, partId: string): MimeNode | null {
  if (partId === "" || partId === "0" && node.children.length === 0) return node;
  if (partId === "") return node;
  const path = partId.split(".").map((n) => parseInt(n, 10));
  let cur: MimeNode = node;
  for (const idx of path) {
    if (cur.children.length === 0) {
      // A leaf addressed as "0" refers to the node itself (single-part message).
      if (idx === 0 && cur === node) return node;
      return null;
    }
    const next = cur.children[idx];
    if (!next) return null;
    cur = next;
  }
  return cur;
}

// ---------------------------------------------------------------------------
// Snippet
// ---------------------------------------------------------------------------

function firstTextContent(node: MimeNode): { text: string; html: boolean } | null {
  if (node.children.length > 0) {
    // Prefer text/plain anywhere in the tree, then text/html.
    for (const want of ["text/plain", "text/html"]) {
      const found = findFirst(node, want);
      if (found) return { text: decodeTextBody(found), html: want === "text/html" };
    }
    return null;
  }
  if (node.mimeType === "text/plain") return { text: decodeTextBody(node), html: false };
  if (node.mimeType === "text/html") return { text: decodeTextBody(node), html: true };
  return null;
}

function findFirst(node: MimeNode, mimeType: string): MimeNode | null {
  if (node.children.length === 0) {
    return node.mimeType === mimeType && partFilename(node) === "" ? node : null;
  }
  for (const child of node.children) {
    const found = findFirst(child, mimeType);
    if (found) return found;
  }
  return null;
}

export function stripHtml(html: string): string {
  return html
    .replace(/<(style|script)[\s\S]*?<\/\1>/gi, " ")
    .replace(/<!--[\s\S]*?-->/g, " ")
    .replace(/<[^>]+>/g, " ")
    .replace(/&nbsp;/gi, " ")
    .replace(/&amp;/gi, "&")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#0*39;/g, "'");
}

/** Gmail-style snippet: ~200 chars, whitespace collapsed, HTML-entity escaped. */
export function makeSnippet(node: MimeNode): string {
  const content = firstTextContent(node);
  if (!content) return "";
  let text = content.html ? stripHtml(content.text) : content.text;
  text = text.replace(/\s+/g, " ").trim().slice(0, 200).trim();
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/** Plain-text-ish content of the whole message, for q= body search. */
export function searchableText(node: MimeNode): string {
  const chunks: string[] = [];
  const visit = (n: MimeNode) => {
    if (n.children.length > 0) {
      n.children.forEach(visit);
      return;
    }
    if (n.mimeType === "text/plain" && partFilename(n) === "") chunks.push(decodeTextBody(n));
    else if (n.mimeType === "text/html" && partFilename(n) === "")
      chunks.push(stripHtml(decodeTextBody(n)));
  };
  visit(node);
  return chunks.join("\n");
}

/** All attachment filenames in the tree, for has:attachment / filename: search. */
export function attachmentFilenames(node: MimeNode): string[] {
  const names: string[] = [];
  const visit = (n: MimeNode) => {
    if (n.children.length > 0) {
      n.children.forEach(visit);
      return;
    }
    const f = partFilename(n);
    if (f) names.push(f);
  };
  visit(node);
  return names;
}

// ---------------------------------------------------------------------------
// Address & date helpers
// ---------------------------------------------------------------------------

export interface ParsedAddress {
  name: string;
  address: string;
}

/** Lenient RFC 5322 address-list parser (covers the shapes seen in practice). */
export function parseAddressList(value: string | undefined): ParsedAddress[] {
  if (!value) return [];
  const decoded = decodeEncodedWords(value);
  const out: ParsedAddress[] = [];
  // Split on commas not inside quotes or angle brackets.
  const items: string[] = [];
  let cur = "";
  let inQuotes = false;
  let depth = 0;
  for (const c of decoded) {
    if (c === '"') inQuotes = !inQuotes;
    else if (c === "<" && !inQuotes) depth++;
    else if (c === ">" && !inQuotes) depth = Math.max(0, depth - 1);
    if (c === "," && !inQuotes && depth === 0) {
      items.push(cur);
      cur = "";
    } else cur += c;
  }
  items.push(cur);

  for (const item of items) {
    const trimmed = item.trim();
    if (!trimmed) continue;
    const angle = trimmed.match(/^(.*?)<([^<>]*)>\s*$/);
    if (angle) {
      let name = angle[1]!.trim();
      if (name.startsWith('"') && name.endsWith('"')) name = name.slice(1, -1).replace(/\\(.)/g, "$1");
      out.push({ name, address: angle[2]!.trim().toLowerCase() });
    } else {
      out.push({ name: "", address: trimmed.replace(/^<|>$/g, "").toLowerCase() });
    }
  }
  return out;
}

/** internalDate from the Date header (ms since epoch), fallback to now. */
export function internalDateFromHeaders(node: MimeNode, fallback: number = Date.now()): number {
  const date = getHeader(node.headers, "Date");
  if (date) {
    const t = Date.parse(date);
    if (!Number.isNaN(t)) return t;
  }
  return fallback;
}
