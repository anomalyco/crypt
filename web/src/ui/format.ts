import type { Address, Thread } from "../model/types";

const DAY = 86_400_000;

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat(undefined, { weekday: "short" });
const dayMonth = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });
const dayMonthYear = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
const full = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
const inviteDay = new Intl.DateTimeFormat(undefined, { weekday: "long", day: "numeric", month: "long" });

function startOfDay(t: number): number {
  const d = new Date(t);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** Short list date: time today, weekday this week, day and month after. */
export function listDate(date: number, now: number): string {
  const today = startOfDay(now);
  if (date >= today) return time.format(date);
  if (date >= today - 6 * DAY) return weekday.format(date);
  if (new Date(date).getFullYear() === new Date(now).getFullYear()) return dayMonth.format(date);
  return dayMonthYear.format(date);
}

export function fullDate(date: number): string {
  return full.format(date);
}

export function inviteWhen(start: number, end: number): string {
  return `${inviteDay.format(start)}, ${time.format(start)}–${time.format(end)}`;
}

export function fileSize(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const first = (name: string) => name.split(" ")[0] ?? name;

const participantCache = new WeakMap<Thread["messages"], { label: string; count: number }>();

/** "Marcus, Tomás, me" for conversations; the full name for a single sender. */
export function participants(thread: Thread, mine: Set<string>): { label: string; count: number } {
  const cached = participantCache.get(thread.messages);
  if (cached) return cached;
  const names: string[] = [];
  const seen = new Set<string>();
  for (const m of thread.messages) {
    const key = m.from.email;
    if (seen.has(key)) continue;
    seen.add(key);
    names.push(mine.has(key) ? "me" : m.from.name);
  }
  const count = thread.messages.length;
  const label = names.length === 1 ? names[0]! : names.map((n) => (n === "me" ? n : first(n))).join(", ");
  const result = { label, count };
  participantCache.set(thread.messages, result);
  return result;
}

export function names(list: Address[], mine: Set<string>): string {
  return list.map((a) => (mine.has(a.email) ? "me" : a.name)).join(", ");
}

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
export const modKey = isMac ? "⌘" : "Ctrl";
