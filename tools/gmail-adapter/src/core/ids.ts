/** Gmail-lookalike identifier generation. All ids are lexicographically sortable. */

let lastMs = 0;
let seq = 0;

/** Hex message/thread id, time-ordered like Gmail's (e.g. "19934bfc8a2b4c01"). */
export function newMessageId(now: number = Date.now()): string {
  if (now === lastMs) seq = (seq + 1) & 0x3ff;
  else {
    lastMs = now;
    seq = 0;
  }
  const n = (BigInt(now) << 20n) | (BigInt(seq) << 10n) | BigInt(Math.floor(Math.random() * 1024));
  return n.toString(16);
}

/** Draft id, Gmail-style ("r" + decimal). */
export function newDraftId(now: number = Date.now()): string {
  const n = (BigInt(now) << 20n) | BigInt(Math.floor(Math.random() * (1 << 20)));
  return `r${n.toString(10)}`;
}

/** Random token-ish id for filters / smime entries. */
export function newOpaqueId(): string {
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** Zero-padded decimal for history doc ids so store ordering is chronological. */
export function padHistoryId(n: number): string {
  return String(n).padStart(12, "0");
}

/** RFC 5322 Message-ID. */
export function newRfcMessageId(domain: string, now: number = Date.now()): string {
  const rand = newOpaqueId();
  return `<${now.toString(36)}.${rand}@${domain}>`;
}
