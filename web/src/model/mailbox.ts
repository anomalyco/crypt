import type { Mailbox, MailData, Thread } from "./types";
import type { Query } from "./views";

/** Which mail the list is scoped to when a navigator is in play. */
export type Scope = { kind: "inboxes" } | { kind: "starred" } | { kind: "mailbox"; id: string };

export class MailIndex {
  readonly mailboxById: Map<string, Mailbox>;
  readonly accountById: Map<string, MailData["accounts"][number]>;

  constructor(readonly data: MailData) {
    this.mailboxById = new Map(data.mailboxes.map((m) => [m.id, m]));
    this.accountById = new Map(data.accounts.map((a) => [a.id, a]));
  }

  role(id: string): Mailbox["role"] | undefined {
    return this.mailboxById.get(id)?.role;
  }

  inInbox(t: Thread): boolean {
    return t.mailboxIds.some((id) => this.role(id) === "inbox");
  }

  inTrash(t: Thread): boolean {
    return t.mailboxIds.some((id) => this.role(id) === "trash");
  }

  inScope(t: Thread, scope: Scope): boolean {
    if (scope.kind === "inboxes") return this.inInbox(t);
    if (scope.kind === "starred") return t.starred && !this.inTrash(t);
    const box = this.mailboxById.get(scope.id);
    if (!box || box.accountId !== t.accountId) return false;
    const account = this.accountById.get(t.accountId);
    // A label account's archive is "All mail": everything not in the trash.
    if (box.role === "archive" && account?.filing === "labels") return !this.inTrash(t);
    return t.mailboxIds.includes(box.id);
  }

  archived(t: Thread): string[] {
    const account = this.accountById.get(t.accountId)!;
    if (account.filing === "folders") return [`${account.id}:archive`];
    return t.mailboxIds.filter((id) => this.role(id) === "custom");
  }

  trashed(t: Thread): string[] {
    return [`${t.accountId}:trash`];
  }

  /** Chips for a row: labels on label accounts, the folder outside its own folder. */
  private chipCache = new WeakMap<string[], Map<string, Mailbox[]>>();

  chips(t: Thread, scope: Scope): Mailbox[] {
    let byScope = this.chipCache.get(t.mailboxIds);
    if (!byScope) {
      byScope = new Map();
      this.chipCache.set(t.mailboxIds, byScope);
    }
    const key = scopeKey(scope);
    const cached = byScope.get(key);
    if (cached) return cached;
    const shown = this.computeChips(t, scope);
    byScope.set(key, shown);
    return shown;
  }

  private computeChips(t: Thread, scope: Scope): Mailbox[] {
    const shown: Mailbox[] = [];
    for (const id of t.mailboxIds) {
      const box = this.mailboxById.get(id);
      if (!box || box.role !== "custom") continue;
      if (scope.kind === "mailbox" && scope.id === id) continue;
      shown.push(box);
    }
    return shown;
  }
}

export function matches(t: Thread, q: Query): boolean {
  if (q.categories && !q.categories.includes(t.category)) return false;
  if (q.team !== undefined && t.team !== q.team) return false;
  if (q.invite !== undefined && t.hasInvite !== q.invite) return false;
  return true;
}

export function scopeKey(scope: Scope): string {
  return scope.kind === "mailbox" ? scope.id : scope.kind;
}
