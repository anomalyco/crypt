/**
 * Durable Store backed by bun:sqlite. Suitable for single-node deployments
 * and as the default persistence for the Inbound driver.
 */

import { Database } from "bun:sqlite";
import type { Doc, ListOptions, Store } from "../../driver";

export class SqliteStore implements Store {
  private db: Database;

  constructor(path = ":memory:") {
    this.db = new Database(path);
    this.db.exec(`
      PRAGMA journal_mode = WAL;
      CREATE TABLE IF NOT EXISTS docs (
        mailbox TEXT NOT NULL,
        collection TEXT NOT NULL,
        id TEXT NOT NULL,
        doc TEXT NOT NULL,
        PRIMARY KEY (mailbox, collection, id)
      );
      CREATE TABLE IF NOT EXISTS counters (
        mailbox TEXT NOT NULL,
        key TEXT NOT NULL,
        value INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (mailbox, key)
      );
      CREATE TABLE IF NOT EXISTS blobs (
        mailbox TEXT NOT NULL,
        id TEXT NOT NULL,
        bytes BLOB NOT NULL,
        PRIMARY KEY (mailbox, id)
      );
    `);
  }

  async get(mailbox: string, collection: string, id: string): Promise<Doc | null> {
    const row = this.db
      .query<{ doc: string }, [string, string, string]>(
        "SELECT doc FROM docs WHERE mailbox = ? AND collection = ? AND id = ?",
      )
      .get(mailbox, collection, id);
    return row ? (JSON.parse(row.doc) as Doc) : null;
  }

  async put(mailbox: string, collection: string, id: string, doc: Doc): Promise<void> {
    this.db
      .query(
        "INSERT INTO docs (mailbox, collection, id, doc) VALUES (?, ?, ?, ?) ON CONFLICT (mailbox, collection, id) DO UPDATE SET doc = excluded.doc",
      )
      .run(mailbox, collection, id, JSON.stringify(doc));
  }

  async delete(mailbox: string, collection: string, id: string): Promise<void> {
    this.db
      .query("DELETE FROM docs WHERE mailbox = ? AND collection = ? AND id = ?")
      .run(mailbox, collection, id);
  }

  async list(mailbox: string, collection: string, opts: ListOptions = {}): Promise<Doc[]> {
    const dir = opts.descending ? "DESC" : "ASC";
    const cmp = opts.descending ? "<" : ">";
    let sql = "SELECT doc FROM docs WHERE mailbox = ? AND collection = ?";
    const params: (string | number)[] = [mailbox, collection];
    if (opts.afterId !== undefined) {
      sql += ` AND id ${cmp} ?`;
      params.push(opts.afterId);
    }
    sql += ` ORDER BY id ${dir}`;
    if (opts.limit !== undefined) {
      sql += " LIMIT ?";
      params.push(opts.limit);
    }
    const rows = this.db.query<{ doc: string }, (string | number)[]>(sql).all(...params);
    return rows.map((r) => JSON.parse(r.doc) as Doc);
  }

  async count(mailbox: string, collection: string): Promise<number> {
    const row = this.db
      .query<{ n: number }, [string, string]>(
        "SELECT COUNT(*) AS n FROM docs WHERE mailbox = ? AND collection = ?",
      )
      .get(mailbox, collection);
    return row?.n ?? 0;
  }

  async increment(mailbox: string, key: string, by = 1): Promise<number> {
    const row = this.db
      .query<{ value: number }, [string, string, number]>(
        `INSERT INTO counters (mailbox, key, value) VALUES (?, ?, ?)
         ON CONFLICT (mailbox, key) DO UPDATE SET value = value + excluded.value
         RETURNING value`,
      )
      .get(mailbox, key, by);
    return row?.value ?? 0;
  }

  async putBlob(mailbox: string, id: string, bytes: Uint8Array): Promise<void> {
    this.db
      .query(
        "INSERT INTO blobs (mailbox, id, bytes) VALUES (?, ?, ?) ON CONFLICT (mailbox, id) DO UPDATE SET bytes = excluded.bytes",
      )
      .run(mailbox, id, bytes);
  }

  async getBlob(mailbox: string, id: string): Promise<Uint8Array | null> {
    const row = this.db
      .query<{ bytes: Uint8Array }, [string, string]>(
        "SELECT bytes FROM blobs WHERE mailbox = ? AND id = ?",
      )
      .get(mailbox, id);
    return row ? new Uint8Array(row.bytes) : null;
  }

  async deleteBlob(mailbox: string, id: string): Promise<void> {
    this.db.query("DELETE FROM blobs WHERE mailbox = ? AND id = ?").run(mailbox, id);
  }

  close(): void {
    this.db.close();
  }
}
