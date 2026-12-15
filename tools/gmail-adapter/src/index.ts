/**
 * gmail-adapter: a provider-agnostic, Gmail-API-compatible mail layer.
 *
 * Usage:
 *   const adapter = createGmailAdapter({ driver, authenticate });
 *   export default { fetch: adapter.fetch };          // Bun / Workers / Deno
 *   await adapter.deliver("user@host.com", rawMime);  // on inbound mail
 */

import type { AdapterConfig, AuthContext } from "./driver";
import { GmailRouter } from "./core/router";
import type { Message } from "./generated/types";

export type {
  AdapterConfig,
  AuthContext,
  Authenticator,
  Driver,
  NotificationSink,
  SendInput,
  Store,
  Transport,
} from "./driver";
export * as gmail from "./generated/types";
export { ROUTES, SCOPES, DISCOVERY_REVISION } from "./generated/routes";
export { GmailApiError } from "./core/errors";
export { MailboxEngine } from "./core/engine/mailbox";
export { composeMime } from "./core/mime/build";

export interface GmailAdapter {
  /** Fetch-style HTTP handler serving the Gmail v1 REST surface. */
  fetch(req: Request): Promise<Response>;
  /**
   * Ingest an inbound message for a mailbox (call from your webhook / SES
   * event / Cloudflare Email Worker). Applies the user's filters, threads the
   * message, records history and fires watch notifications.
   */
  deliver(
    mailbox: string,
    raw: Uint8Array,
    opts?: { labelIds?: string[]; internalDate?: number },
  ): Promise<Message>;
}

export function createGmailAdapter(config: AdapterConfig): GmailAdapter {
  const router = new GmailRouter(config);
  return {
    fetch: (req: Request) => router.fetch(req),
    deliver: async (mailbox, raw, opts) => {
      const doc = await router.engineFor(mailbox).deliver(raw, opts);
      return { id: doc.id, threadId: doc.threadId, labelIds: [...doc.labelIds] };
    },
  };
}

/**
 * Simple bearer-token authenticator for development and tests:
 * `staticTokens({ "token123": { emailAddress, scopes } })`.
 */
export function staticTokens(tokens: Record<string, AuthContext>) {
  return (req: Request): AuthContext | null => {
    const header = req.headers.get("authorization") ?? "";
    const m = header.match(/^Bearer\s+(.+)$/i);
    if (!m) return null;
    return tokens[m[1]!] ?? null;
  };
}
