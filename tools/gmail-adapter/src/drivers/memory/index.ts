/**
 * In-memory reference driver. Used by the conformance test suite and as the
 * template for real providers (Inbound, Cloudflare Email, Resend, SES...).
 */

import type {
  Doc,
  Driver,
  ListOptions,
  NotificationSink,
  SendInput,
  Store,
  Transport,
  WatchNotification,
} from "../../driver";

export class MemoryStore implements Store {
  private collections = new Map<string, Map<string, Doc>>();
  private counters = new Map<string, number>();
  private blobs = new Map<string, Uint8Array>();

  private col(mailbox: string, collection: string): Map<string, Doc> {
    const key = `${mailbox}\u0000${collection}`;
    let map = this.collections.get(key);
    if (!map) {
      map = new Map();
      this.collections.set(key, map);
    }
    return map;
  }

  async get(mailbox: string, collection: string, id: string): Promise<Doc | null> {
    const doc = this.col(mailbox, collection).get(id);
    return doc ? structuredClone(doc) : null;
  }

  async put(mailbox: string, collection: string, id: string, doc: Doc): Promise<void> {
    this.col(mailbox, collection).set(id, structuredClone(doc));
  }

  async delete(mailbox: string, collection: string, id: string): Promise<void> {
    this.col(mailbox, collection).delete(id);
  }

  async list(mailbox: string, collection: string, opts: ListOptions = {}): Promise<Doc[]> {
    let ids = [...this.col(mailbox, collection).keys()].sort();
    if (opts.descending) ids = ids.reverse();
    if (opts.afterId !== undefined) {
      ids = ids.filter((id) => (opts.descending ? id < opts.afterId! : id > opts.afterId!));
    }
    if (opts.limit !== undefined) ids = ids.slice(0, opts.limit);
    return ids.map((id) => structuredClone(this.col(mailbox, collection).get(id)!));
  }

  async count(mailbox: string, collection: string): Promise<number> {
    return this.col(mailbox, collection).size;
  }

  async increment(mailbox: string, key: string, by = 1): Promise<number> {
    const k = `${mailbox}\u0000${key}`;
    const next = (this.counters.get(k) ?? 0) + by;
    this.counters.set(k, next);
    return next;
  }

  async putBlob(mailbox: string, id: string, bytes: Uint8Array): Promise<void> {
    this.blobs.set(`${mailbox}\u0000${id}`, bytes.slice());
  }

  async getBlob(mailbox: string, id: string): Promise<Uint8Array | null> {
    const b = this.blobs.get(`${mailbox}\u0000${id}`);
    return b ? b.slice() : null;
  }

  async deleteBlob(mailbox: string, id: string): Promise<void> {
    this.blobs.delete(`${mailbox}\u0000${id}`);
  }
}

/** Transport that records sends (tests) instead of delivering them. */
export class MemoryTransport implements Transport {
  readonly sent: SendInput[] = [];
  async send(input: SendInput): Promise<{ providerMessageId: string }> {
    this.sent.push(input);
    return { providerMessageId: `mem-${this.sent.length}` };
  }
}

/** Notification sink that records published watch notifications. */
export class MemoryNotifications implements NotificationSink {
  readonly published: { topicName: string; notification: WatchNotification }[] = [];
  async publish(topicName: string, notification: WatchNotification): Promise<void> {
    this.published.push({ topicName, notification });
  }
}

export function createMemoryDriver(): Driver & {
  store: MemoryStore;
  transport: MemoryTransport;
  notifications: MemoryNotifications;
} {
  return {
    store: new MemoryStore(),
    transport: new MemoryTransport(),
    notifications: new MemoryNotifications(),
  };
}
