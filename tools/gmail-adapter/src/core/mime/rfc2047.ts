/** RFC 2047 encoded-word decoding (and minimal encoding), as Gmail's API decodes header values. */

import { decoderFor } from "../charset";

const ENCODED_WORD = /=\?([^?]+)\?([bBqQ])\?([^?]*)\?=/g;

function decodeQ(text: string): Uint8Array {
  const out: number[] = [];
  for (let i = 0; i < text.length; i++) {
    const c = text[i]!;
    if (c === "_") out.push(0x20);
    else if (c === "=" && i + 2 < text.length + 1) {
      const hex = text.slice(i + 1, i + 3);
      if (/^[0-9a-fA-F]{2}$/.test(hex)) {
        out.push(parseInt(hex, 16));
        i += 2;
      } else out.push(c.charCodeAt(0));
    } else out.push(c.charCodeAt(0));
  }
  return new Uint8Array(out);
}

function decodeB(text: string): Uint8Array {
  try {
    const bin = atob(text.replace(/\s/g, ""));
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  } catch {
    return new TextEncoder().encode(text);
  }
}

function decodeCharset(bytes: Uint8Array, charset: string): string {
  const cs = charset.toLowerCase().replace(/\*.*$/, ""); // strip RFC 2231 language tag
  return decoderFor(cs).decode(bytes);
}

/** Decode all RFC 2047 encoded-words in a header value. */
export function decodeEncodedWords(value: string): string {
  if (!value.includes("=?")) return value;
  // Whitespace between two adjacent encoded words is removed (RFC 2047 §6.2).
  const collapsed = value.replace(/(\?=)\s+(=\?)/g, "$1$2");
  return collapsed.replace(ENCODED_WORD, (_m, charset: string, enc: string, text: string) => {
    const bytes = enc.toLowerCase() === "b" ? decodeB(text) : decodeQ(text);
    return decodeCharset(bytes, charset);
  });
}

/** Encode a header value as UTF-8 base64 encoded-word when it contains non-ASCII. */
export function encodeHeaderValue(value: string): string {
  // eslint-disable-next-line no-control-regex
  if (/^[\x00-\x7F]*$/.test(value)) return value;
  const bytes = new TextEncoder().encode(value);
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return `=?UTF-8?B?${btoa(bin)}?=`;
}
