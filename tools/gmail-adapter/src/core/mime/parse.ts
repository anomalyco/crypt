/**
 * Minimal-but-correct MIME parser producing a full part tree, sufficient to
 * reconstruct Gmail's `MessagePart` payload exactly.
 */

import { utf8Decode } from "../base64url";
import { decoderFor } from "../charset";

export interface RawHeader {
  /** Header name with original casing. */
  name: string;
  /** Unfolded header value (RFC 2047 words NOT yet decoded). */
  value: string;
}

export interface MimeNode {
  headers: RawHeader[];
  /** Lowercased mime type, e.g. "text/plain". Defaults per RFC 2045. */
  mimeType: string;
  /** Content-Type parameters, lowercased keys. */
  params: Record<string, string>;
  /** Content-Disposition value ("attachment" | "inline" | ...) if present. */
  disposition?: string;
  /** Content-Disposition parameters. */
  dispositionParams: Record<string, string>;
  /** Lowercased Content-Transfer-Encoding, default "7bit". */
  transferEncoding: string;
  /** Raw (transfer-encoded) body bytes for leaf nodes. */
  rawBody: Uint8Array;
  /** Child parts for multipart/* and message/rfc822. */
  children: MimeNode[];
}

// ---------------------------------------------------------------------------
// Byte helpers
// ---------------------------------------------------------------------------

function indexOfSeq(buf: Uint8Array, seq: number[], from = 0): number {
  outer: for (let i = from; i <= buf.length - seq.length; i++) {
    for (let j = 0; j < seq.length; j++) {
      if (buf[i + j] !== seq[j]) continue outer;
    }
    return i;
  }
  return -1;
}

const CR = 13;
const LF = 10;

/** Find the header/body split. Returns [headerBytes, bodyBytes]. */
function splitHeadersBody(raw: Uint8Array): [Uint8Array, Uint8Array] {
  const crlfcrlf = indexOfSeq(raw, [CR, LF, CR, LF]);
  const lflf = indexOfSeq(raw, [LF, LF]);
  let headerEnd = -1;
  let bodyStart = -1;
  if (crlfcrlf !== -1 && (lflf === -1 || crlfcrlf < lflf)) {
    headerEnd = crlfcrlf;
    bodyStart = crlfcrlf + 4;
  } else if (lflf !== -1) {
    // Make sure this LF LF isn't actually part of CRLF CRLF already handled.
    headerEnd = lflf;
    bodyStart = lflf + 2;
  }
  if (headerEnd === -1) {
    // Headers only (no body).
    return [raw, new Uint8Array(0)];
  }
  return [raw.subarray(0, headerEnd), raw.subarray(bodyStart)];
}

// ---------------------------------------------------------------------------
// Headers
// ---------------------------------------------------------------------------

export function parseHeaderBlock(block: string): RawHeader[] {
  const headers: RawHeader[] = [];
  const lines = block.split(/\r\n|\n|\r/);
  let current: { name: string; value: string } | null = null;
  for (const line of lines) {
    if (line === "") continue;
    if ((line.startsWith(" ") || line.startsWith("\t")) && current) {
      // Folded continuation. Unfold to a single space per RFC 5322.
      current.value += " " + line.trim();
      continue;
    }
    const colon = line.indexOf(":");
    if (colon === -1) {
      // Malformed line; treat as continuation if possible, else skip.
      if (current) current.value += " " + line.trim();
      continue;
    }
    if (current) headers.push(current);
    current = { name: line.slice(0, colon).trim(), value: line.slice(colon + 1).trim() };
  }
  if (current) headers.push(current);
  return headers;
}

export function getHeader(headers: RawHeader[], name: string): string | undefined {
  const lower = name.toLowerCase();
  return headers.find((h) => h.name.toLowerCase() === lower)?.value;
}

export function getHeaderAll(headers: RawHeader[], name: string): string[] {
  const lower = name.toLowerCase();
  return headers.filter((h) => h.name.toLowerCase() === lower).map((h) => h.value);
}

/** Parse a structured header value like `text/plain; charset="utf-8"`. */
export function parseParameterized(value: string): { value: string; params: Record<string, string> } {
  const params: Record<string, string> = {};
  const parts = splitOnSemicolons(value);
  const main = (parts.shift() ?? "").trim().toLowerCase();
  const continuations: Record<string, { encoded: boolean; segments: Map<number, string> }> = {};

  for (const part of parts) {
    const eq = part.indexOf("=");
    if (eq === -1) continue;
    let key = part.slice(0, eq).trim().toLowerCase();
    let val = part.slice(eq + 1).trim();
    if (val.startsWith('"') && val.endsWith('"') && val.length >= 2) {
      val = val.slice(1, -1).replace(/\\(.)/g, "$1");
    }
    // RFC 2231 continuations & extended values: name*0*=utf-8''seg, name*1*=seg
    const contMatch = key.match(/^(.+?)\*(\d+)(\*)?$/);
    const extMatch = key.match(/^(.+?)\*$/);
    if (contMatch) {
      const base = contMatch[1]!;
      const idx = parseInt(contMatch[2]!, 10);
      const encoded = !!contMatch[3];
      continuations[base] ??= { encoded: false, segments: new Map() };
      if (idx === 0 && encoded) continuations[base]!.encoded = true;
      continuations[base]!.segments.set(idx, val);
    } else if (extMatch && !contMatch) {
      key = extMatch[1]!;
      params[key] = decodeRfc2231(val);
    } else {
      if (!(key in params)) params[key] = val;
    }
  }
  for (const [base, cont] of Object.entries(continuations)) {
    const joined = [...cont.segments.entries()]
      .sort((a, b) => a[0] - b[0])
      .map(([, v]) => v)
      .join("");
    params[base] = cont.encoded ? decodeRfc2231(joined) : joined;
  }
  return { value: main, params };
}

function decodeRfc2231(val: string): string {
  // Format: charset'language'percent-encoded
  const m = val.match(/^([^']*)'[^']*'(.*)$/);
  if (!m) return val;
  const charset = m[1] || "utf-8";
  const encoded = m[2]!;
  const bytes: number[] = [];
  for (let i = 0; i < encoded.length; i++) {
    if (encoded[i] === "%" && /^[0-9a-fA-F]{2}$/.test(encoded.slice(i + 1, i + 3))) {
      bytes.push(parseInt(encoded.slice(i + 1, i + 3), 16));
      i += 2;
    } else bytes.push(encoded.charCodeAt(i));
  }
  return decoderFor(charset.toLowerCase()).decode(new Uint8Array(bytes));
}

function splitOnSemicolons(value: string): string[] {
  const out: string[] = [];
  let cur = "";
  let inQuotes = false;
  for (let i = 0; i < value.length; i++) {
    const c = value[i]!;
    if (c === '"' && value[i - 1] !== "\\") inQuotes = !inQuotes;
    if (c === ";" && !inQuotes) {
      out.push(cur);
      cur = "";
    } else cur += c;
  }
  out.push(cur);
  return out;
}

// ---------------------------------------------------------------------------
// Transfer decoding
// ---------------------------------------------------------------------------

export function decodeTransfer(body: Uint8Array, encoding: string): Uint8Array {
  switch (encoding.toLowerCase().trim()) {
    case "base64": {
      const text = utf8Decode(body).replace(/[^A-Za-z0-9+/=]/g, "");
      try {
        const bin = atob(text);
        const out = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
        return out;
      } catch {
        return body;
      }
    }
    case "quoted-printable": {
      const out: number[] = [];
      for (let i = 0; i < body.length; i++) {
        const b = body[i]!;
        if (b === 0x3d /* = */) {
          const c1 = body[i + 1];
          const c2 = body[i + 2];
          // Soft line break: =\r\n or =\n
          if (c1 === CR && c2 === LF) {
            i += 2;
            continue;
          }
          if (c1 === LF) {
            i += 1;
            continue;
          }
          const hex = String.fromCharCode(c1 ?? 0) + String.fromCharCode(c2 ?? 0);
          if (/^[0-9a-fA-F]{2}$/.test(hex)) {
            out.push(parseInt(hex, 16));
            i += 2;
            continue;
          }
          out.push(b);
        } else out.push(b);
      }
      return new Uint8Array(out);
    }
    default:
      return body; // 7bit, 8bit, binary
  }
}

/** Decode a text body to a UTF-8 string honoring the part's charset. */
export function decodeTextBody(node: MimeNode): string {
  const decoded = decodeTransfer(node.rawBody, node.transferEncoding);
  const charset = (node.params["charset"] ?? "utf-8").toLowerCase();
  return decoderFor(charset).decode(decoded);
}

/** Decoded (transfer-decoding applied) binary content of a leaf part. */
export function decodedBody(node: MimeNode): Uint8Array {
  return decodeTransfer(node.rawBody, node.transferEncoding);
}

// ---------------------------------------------------------------------------
// Multipart splitting
// ---------------------------------------------------------------------------

function splitMultipart(body: Uint8Array, boundary: string): Uint8Array[] {
  const text = boundary;
  const dashBoundary = new TextEncoder().encode(`--${text}`);
  const parts: Uint8Array[] = [];
  let pos = 0;
  let currentStart = -1;

  while (pos <= body.length) {
    const idx = indexOfSeq(body, [...dashBoundary], pos);
    if (idx === -1) break;
    // Boundary must be at start of a line.
    const atLineStart = idx === 0 || body[idx - 1] === LF;
    if (!atLineStart) {
      pos = idx + dashBoundary.length;
      continue;
    }
    // End of previous part is just before the boundary line (strip preceding CRLF).
    if (currentStart !== -1) {
      let end = idx;
      if (end > 0 && body[end - 1] === LF) end--;
      if (end > 0 && body[end - 1] === CR) end--;
      parts.push(body.subarray(currentStart, end));
      currentStart = -1;
    }
    let after = idx + dashBoundary.length;
    const isFinal = body[after] === 0x2d && body[after + 1] === 0x2d;
    if (isFinal) break;
    // Skip transport padding + CRLF
    while (after < body.length && (body[after] === 0x20 || body[after] === 0x09)) after++;
    if (body[after] === CR) after++;
    if (body[after] === LF) after++;
    currentStart = after;
    pos = after;
  }
  if (currentStart !== -1) parts.push(body.subarray(currentStart));
  return parts;
}

// ---------------------------------------------------------------------------
// Main parser
// ---------------------------------------------------------------------------

export function parseMime(raw: Uint8Array): MimeNode {
  const [headerBytes, body] = splitHeadersBody(raw);
  const headers = parseHeaderBlock(utf8Decode(headerBytes));

  const ctRaw = getHeader(headers, "Content-Type") ?? "text/plain; charset=us-ascii";
  const { value: mimeType, params } = parseParameterized(ctRaw);
  const cdRaw = getHeader(headers, "Content-Disposition");
  const cd = cdRaw ? parseParameterized(cdRaw) : undefined;
  const transferEncoding = (getHeader(headers, "Content-Transfer-Encoding") ?? "7bit")
    .toLowerCase()
    .trim();

  const node: MimeNode = {
    headers,
    mimeType: mimeType || "text/plain",
    params,
    disposition: cd?.value,
    dispositionParams: cd?.params ?? {},
    transferEncoding,
    rawBody: body,
    children: [],
  };

  if (node.mimeType.startsWith("multipart/") && params["boundary"]) {
    const rawParts = splitMultipart(body, params["boundary"]!);
    node.children = rawParts.map((p) => parseMime(p));
    node.rawBody = new Uint8Array(0);
  } else if (node.mimeType === "message/rfc822" && !node.disposition?.startsWith("attachment")) {
    // Gmail expands inline message/rfc822 into child parts.
    const inner = decodeTransfer(body, transferEncoding);
    node.children = [parseMime(inner)];
  }

  return node;
}
