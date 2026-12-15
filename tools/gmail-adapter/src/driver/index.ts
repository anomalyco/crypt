/**
 * The provider driver contract.
 *
 * The adapter core implements ALL Gmail semantics (labels, threads, history,
 * search, drafts, settings, pagination, MIME) on top of this deliberately
 * small interface. A provider (Inbound, Cloudflare Email, Resend, SES, ...)
 * only supplies:
 *
 *   1. Store     - durable document + blob storage, scoped per mailbox
 *   2. Transport - outbound mail submission
 *
 * and calls `adapter.deliver()` when inbound mail arrives (webhook, SES
 * event, Cloudflare Email Worker, ...). Everything else is generic.
 */

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

/** JSON-serializable document. The engine owns all document schemas. */
export type Doc = Record<string, unknown>;

export interface ListOptions {
  /** Return docs with id > afterId (lexicographic). */
  afterId?: string;
  limit?: number;
  /** Reverse (descending id) order. */
  descending?: boolean;
}

/**
 * Durable storage scoped by mailbox (the account email address).
 *
 * Requirements:
 * - `list` MUST return documents ordered by id (ascending unless descending).
 * - `increment` MUST be atomic per (mailbox, key).
 * - Writes SHOULD be read-your-own-writes consistent.
 *
 * Collections used by the engine: "messages", "threads", "labels", "drafts",
 * "history", "settings", "watch". Ids are engine-generated and sortable.
 */
export interface Store {
  get(mailbox: string, collection: string, id: string): Promise<Doc | null>;
  put(mailbox: string, collection: string, id: string, doc: Doc): Promise<void>;
  delete(mailbox: string, collection: string, id: string): Promise<void>;
  list(mailbox: string, collection: string, opts?: ListOptions): Promise<Doc[]>;
  /** Number of docs in a collection (used by getProfile). */
  count(mailbox: string, collection: string): Promise<number>;
  /** Atomically add `by` (default 1) to a named counter and return the new value. */
  increment(mailbox: string, key: string, by?: number): Promise<number>;

  /** Raw MIME blobs (can be large). */
  putBlob(mailbox: string, id: string, bytes: Uint8Array): Promise<void>;
  getBlob(mailbox: string, id: string): Promise<Uint8Array | null>;
  deleteBlob(mailbox: string, id: string): Promise<void>;
}

// ---------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------

export interface SendInput {
  /** Mailbox (account email) sending the message. */
  mailbox: string;
  /** Complete RFC 5322 message. */
  raw: Uint8Array;
  /** Envelope sender. */
  from: string;
  /** Envelope recipients (To + Cc + Bcc). */
  to: string[];
  /** RFC Message-ID assigned to the outgoing message. */
  messageId: string;
}

export interface Transport {
  /** Submit a message for delivery. Throw to fail the API call. */
  send(input: SendInput): Promise<{ providerMessageId?: string } | void>;
}

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------

export interface AuthContext {
  /** The authenticated account's primary email address ("me"). */
  emailAddress: string;
  /** Granted OAuth scopes (Gmail scope URLs). */
  scopes: string[];
}

/** Resolve a request to an authenticated principal, or null for 401. */
export type Authenticator = (req: Request) => Promise<AuthContext | null> | AuthContext | null;

// ---------------------------------------------------------------------------
// Notifications (users.watch)
// ---------------------------------------------------------------------------

export interface WatchNotification {
  emailAddress: string;
  historyId: string;
}

export interface NotificationSink {
  /** Deliver a change notification for an active watch (Pub/Sub equivalent). */
  publish(topicName: string, notification: WatchNotification): Promise<void>;
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

export interface Driver {
  store: Store;
  /** Absent transport => send/drafts.send return 501. */
  transport?: Transport;
  /** Absent sink => users.watch returns 501. */
  notifications?: NotificationSink;
}

export interface AdapterConfig {
  driver: Driver;
  authenticate: Authenticator;
  /**
   * Domain used when generating RFC Message-IDs for sent mail
   * (default: the sender's domain).
   */
  messageIdDomain?: string;
  /** Clock override for tests. */
  now?: () => number;
}
