import { MailIndex, matches, type Scope } from "./mailbox";
import type { Thread } from "./types";
import type { SectionSpec, ViewSpec } from "./views";

export type ListItem =
  | { type: "header"; key: string; label: string }
  | { type: "thread"; key: string; thread: Thread }
  | { type: "stack"; key: string; section: SectionSpec; threads: Thread[]; unread: number };

export interface ListRoute {
  scope: Scope;
  stack: string | null;
  all: boolean;
  tab: string | null;
}

export interface Tab {
  id: string;
  name: string;
  unread: number;
}

export interface BuiltList {
  items: ListItem[];
  tabs: Tab[];
  activeTab: string | null;
  title: string;
}

const DAY = 86_400_000;

function startOfDay(t: number): number {
  const d = new Date(t);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

function dateBucket(date: number, now: number): string {
  const today = startOfDay(now);
  if (date >= today) return "Today";
  if (date >= today - DAY) return "Yesterday";
  const weekday = (new Date(now).getDay() + 6) % 7;
  if (date >= today - weekday * DAY) return "Earlier this week";
  const d = new Date(date);
  const n = new Date(now);
  if (d.getMonth() === n.getMonth() && d.getFullYear() === n.getFullYear()) return "Earlier this month";
  return d.toLocaleDateString(undefined, d.getFullYear() === n.getFullYear() ? { month: "long" } : { month: "long", year: "numeric" });
}

function withDates(threads: Thread[], now: number, prefix: string): ListItem[] {
  const out: ListItem[] = [];
  let last = "";
  for (const t of threads) {
    const label = dateBucket(t.lastDate, now);
    if (label !== last) {
      out.push({ type: "header", key: `${prefix}h:${label}`, label });
      last = label;
    }
    out.push({ type: "thread", key: t.id, thread: t });
  }
  return out;
}

/** Assigns each thread to the first section whose query it matches. */
function partition(threads: Thread[], sections: SectionSpec[]): Map<string, Thread[]> {
  const out = new Map<string, Thread[]>(sections.map((s) => [s.id, []]));
  for (const t of threads) {
    const section = sections.find((s) => matches(t, s.query));
    if (section) out.get(section.id)!.push(t);
  }
  return out;
}

export function scopeTitle(index: MailIndex, scope: Scope): string {
  if (scope.kind === "inboxes") return "All inboxes";
  if (scope.kind === "starred") return "Starred";
  const box = index.mailboxById.get(scope.id);
  if (!box) return "Inbox";
  const account = index.accountById.get(box.accountId);
  return box.role === "inbox" ? `${account?.name ?? ""} inbox` : box.name;
}

export function buildList(index: MailIndex, threads: Thread[], view: ViewSpec, route: ListRoute, now: number): BuiltList {
  const scope: Scope = view.scope === "inbox" ? { kind: "inboxes" } : route.scope;
  const inScope = threads.filter((t) => index.inScope(t, scope));

  if (view.presentation === "tabs") {
    const groups = partition(inScope, view.sections);
    const tabs = view.sections.map((s) => ({
      id: s.id,
      name: s.name,
      unread: groups.get(s.id)!.filter((t) => t.unread).length,
    }));
    const activeTab = route.tab && groups.has(route.tab) ? route.tab : view.sections[0]!.id;
    const rows = groups.get(activeTab) ?? [];
    return { items: rows.map((t) => ({ type: "thread", key: t.id, thread: t })), tabs, activeTab, title: "Inbox" };
  }

  if (view.presentation === "stacked") {
    const groups = partition(inScope, view.sections);
    if (route.stack) {
      const section = view.sections.find((s) => s.id === route.stack);
      if (section) return { items: withDates(groups.get(section.id) ?? [], now, ""), tabs: [], activeTab: null, title: section.name };
    }
    if (route.all) return { items: withDates(inScope, now, ""), tabs: [], activeTab: null, title: "All" };
    const items: ListItem[] = [];
    let heading = "";
    for (const section of view.sections) {
      const members = groups.get(section.id) ?? [];
      if (members.length === 0) continue;
      const label = section.heading ?? section.name;
      if (label !== heading) {
        items.push({ type: "header", key: `h:${label}`, label });
        heading = label;
      }
      if (section.as === "stack") {
        items.push({
          type: "stack",
          key: `stack:${section.id}`,
          section,
          threads: members,
          unread: members.filter((t) => t.unread).length,
        });
      } else {
        for (const t of members) items.push({ type: "thread", key: t.id, thread: t });
      }
    }
    return { items, tabs: [], activeTab: null, title: "Inbox" };
  }

  const title = scopeTitle(index, scope);
  const items: ListItem[] =
    view.groupBy === "date" ? withDates(inScope, now, "") : inScope.map((t) => ({ type: "thread", key: t.id, thread: t }));
  return { items, tabs: [], activeTab: null, title };
}
