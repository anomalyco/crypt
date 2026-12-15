import { useSyncExternalStore } from "react";
import { generateMail } from "../data/generate";
import { buildList, type BuiltList, type ListItem, type ListRoute } from "../model/list";
import { MailIndex, type Scope } from "../model/mailbox";
import type { Thread } from "../model/types";
import { presets, resolveView, type PresetChanges, type PresetId, type ViewSpec } from "../model/views";
import { loadPrefs, savePrefs, withChange, type Appearance, type Prefs } from "./prefs";

export interface Route extends ListRoute {
  thread: string | null;
  /** On narrow screens with a navigator, whether the navigator is the visible page. */
  navPage: boolean;
}

export interface Toast {
  id: number;
  text: string;
  /** Previous versions of the threads the action changed. */
  undo?: Thread[];
  cursor?: string | null;
}

export type Overlay = "none" | "command" | "settings";
export type ReplyMode = "reply" | "replyAll" | "forward";

export interface Composer {
  thread: string;
  mode: ReplyMode;
}

export interface AppState {
  index: MailIndex;
  threads: Thread[];
  prefs: Prefs;
  route: Route;
  cursor: string | null;
  narrow: boolean;
  overlay: Overlay;
  toast: Toast | null;
  drafts: Record<string, string>;
  composer: Composer | null;
  /** Bumped to ask the list to take keyboard focus. */
  focusList: number;
  focusReader: number;
  now: number;
}

const NARROW = "(max-width: 699px)";

function initialState(): AppState {
  const now = Date.now();
  const data = generateMail(now);
  return {
    index: new MailIndex(data),
    threads: data.threads,
    prefs: loadPrefs(),
    route: { scope: { kind: "inboxes" }, stack: null, all: false, tab: null, thread: null, navPage: false },
    cursor: null,
    narrow: typeof matchMedia === "function" && matchMedia(NARROW).matches,
    overlay: "none",
    toast: null,
    drafts: {},
    composer: null,
    focusList: 0,
    focusReader: 0,
    now,
  };
}

type Listener = () => void;
let state = initialState();
const listeners = new Set<Listener>();

export function getState(): AppState {
  return state;
}

function setState(next: AppState): void {
  if (next === state) return;
  const prefsChanged = next.prefs !== state.prefs;
  state = next;
  if (prefsChanged) savePrefs(next.prefs);
  for (const l of listeners) l();
}

function subscribe(l: Listener): () => void {
  listeners.add(l);
  return () => listeners.delete(l);
}

export function useApp<T>(selector: (s: AppState) => T): T {
  return useSyncExternalStore(subscribe, () => selector(state));
}

if (typeof matchMedia === "function") {
  matchMedia(NARROW).addEventListener("change", (e) => setState({ ...state, narrow: e.matches }));
}

// Derived values, memoised on the exact inputs so selectors stay stable.

let viewMemo: { preset: PresetId; changes: PresetChanges | undefined; view: ViewSpec } | null = null;
export function selectView(s: AppState): ViewSpec {
  const changes = s.prefs.changes[s.prefs.preset];
  if (viewMemo && viewMemo.preset === s.prefs.preset && viewMemo.changes === changes) return viewMemo.view;
  const view = resolveView(s.prefs.preset, changes);
  viewMemo = { preset: s.prefs.preset, changes, view };
  return view;
}

let listMemo: { threads: Thread[]; view: ViewSpec; route: ListRoute; list: BuiltList } | null = null;
export function selectList(s: AppState): BuiltList {
  const view = selectView(s);
  const r = s.route;
  const m = listMemo;
  if (m && m.threads === s.threads && m.view === view && m.route.scope === r.scope && m.route.stack === r.stack && m.route.all === r.all && m.route.tab === r.tab) {
    return m.list;
  }
  const list = buildList(s.index, s.threads, view, r, s.now);
  listMemo = { threads: s.threads, view, route: { scope: r.scope, stack: r.stack, all: r.all, tab: r.tab }, list };
  return list;
}

export type Layout = { navigator: boolean; reader: "right" | "bottom" | "replace" };

const narrowLayouts = new WeakMap<ViewSpec, Layout>();
export function selectLayout(s: AppState): Layout {
  const view = selectView(s);
  if (!s.narrow) return view.panes;
  let layout = narrowLayouts.get(view);
  if (!layout) {
    layout = { navigator: view.panes.navigator, reader: "replace" };
    narrowLayouts.set(view, layout);
  }
  return layout;
}

export function selectThread(s: AppState): Thread | null {
  return s.route.thread ? (s.threads.find((t) => t.id === s.route.thread) ?? null) : null;
}

const selectable = (item: ListItem) => item.type !== "header";

// Actions

function replaceThreads(s: AppState, changed: Thread[]): Thread[] {
  const byId = new Map(changed.map((t) => [t.id, t]));
  return s.threads.map((t) => byId.get(t.id) ?? t);
}

function sideReader(s: AppState): boolean {
  return selectLayout(s).reader !== "replace";
}

function markRead(s: AppState, id: string): Thread[] {
  const t = s.threads.find((x) => x.id === id);
  if (!t || !t.unread) return s.threads;
  return replaceThreads(s, [{ ...t, unread: false }]);
}

export function moveCursor(delta: number): void {
  const s = state;
  const items = selectList(s).items.filter(selectable);
  if (items.length === 0) return;
  const at = items.findIndex((i) => i.key === s.cursor);
  const nextIndex = at === -1 ? (delta > 0 ? 0 : items.length - 1) : Math.max(0, Math.min(items.length - 1, at + delta));
  const item = items[nextIndex]!;
  const replaceOpen = !sideReader(s) && s.route.thread;
  if (item.type === "thread" && (sideReader(s) || replaceOpen)) {
    // With a reader beside the list, or while reading, the reader follows the cursor.
    setState({
      ...s,
      cursor: item.key,
      route: { ...s.route, thread: item.thread.id },
      threads: markRead(s, item.thread.id),
      composer: null,
    });
    return;
  }
  setState({ ...s, cursor: item.key });
}

export function setCursor(key: string | null): void {
  if (state.cursor !== key) setState({ ...state, cursor: key });
}

export function openItem(key: string): void {
  const s = state;
  const item = selectList(s).items.find((i) => i.key === key);
  if (!item || item.type === "header") return;
  if (item.type === "stack") {
    const first = item.threads[0];
    setState({ ...s, route: { ...s.route, stack: item.section.id, thread: null }, cursor: first?.id ?? null, focusList: s.focusList + 1 });
    return;
  }
  const opening = s.route.thread !== item.thread.id;
  setState({
    ...s,
    cursor: key,
    route: { ...s.route, thread: item.thread.id },
    threads: markRead(s, item.thread.id),
    composer: opening ? null : s.composer,
    focusReader: sideReader(s) ? s.focusReader : s.focusReader + 1,
  });
}

/** Opens a thread found outside the current list, e.g. from search. */
export function openThread(id: string): void {
  const s = state;
  const inList = selectList(s).items.some((i) => i.key === id);
  setState({
    ...s,
    cursor: inList ? id : s.cursor,
    route: { ...s.route, thread: id },
    threads: markRead(s, id),
    composer: null,
    focusReader: s.focusReader + 1,
  });
}

/** Steps back one level: thread, then stack or All, then the narrow navigator. */
export function back(): void {
  const s = state;
  if (s.overlay !== "none") return setState({ ...s, overlay: "none" });
  if (s.route.thread && !sideReader(s)) {
    return setState({ ...s, route: { ...s.route, thread: null }, cursor: s.route.thread, composer: null, focusList: s.focusList + 1 });
  }
  if (s.route.thread && sideReader(s)) {
    return setState({ ...s, focusList: s.focusList + 1 });
  }
  if (s.route.stack) {
    return setState({ ...s, route: { ...s.route, stack: null }, cursor: `stack:${s.route.stack}`, focusList: s.focusList + 1 });
  }
  if (s.route.all) {
    return setState({ ...s, route: { ...s.route, all: false }, cursor: null, focusList: s.focusList + 1 });
  }
}

function nextCursorAfter(s: AppState, removed: Set<string>): string | null {
  const items = selectList(s).items.filter(selectable);
  const at = items.findIndex((i) => i.key === s.cursor);
  const rest = (i: ListItem) => !(i.type === "thread" && removed.has(i.thread.id));
  for (let k = at + 1; k < items.length; k++) if (rest(items[k]!)) return items[k]!.key;
  for (let k = at - 1; k >= 0; k--) if (rest(items[k]!)) return items[k]!.key;
  return null;
}

let toastId = 0;

function moveThreads(ids: string[], verb: "archive" | "trash"): void {
  const s = state;
  const targets = s.threads.filter((t) => ids.includes(t.id));
  if (targets.length === 0) return;
  const removed = new Set(ids);
  const changed = targets.map((t) => ({
    ...t,
    mailboxIds: verb === "archive" ? s.index.archived(t) : s.index.trashed(t),
  }));
  const cursorIsTarget = s.cursor !== null && (removed.has(s.cursor) || targets.some((t) => s.cursor === t.id));
  const nextCursor = cursorIsTarget ? nextCursorAfter(s, removed) : s.cursor;
  const openRemoved = s.route.thread !== null && removed.has(s.route.thread);
  const side = sideReader(s);
  let thread = s.route.thread;
  let threads = replaceThreads(s, changed);
  if (openRemoved) {
    // Beside the list, the reader moves on to the next conversation; full width, it returns to the list.
    thread = side && nextCursor && !nextCursor.startsWith("stack:") ? nextCursor : null;
    if (thread) {
      const next = threads.find((t) => t.id === thread);
      if (next?.unread) threads = threads.map((t) => (t.id === thread ? { ...t, unread: false } : t));
    }
  }
  const n = targets.length;
  const noun = n === 1 ? "" : ` ${n} conversations`;
  setState({
    ...s,
    threads,
    cursor: nextCursor,
    route: { ...s.route, thread },
    composer: openRemoved ? null : s.composer,
    toast: { id: ++toastId, text: verb === "archive" ? `Archived${noun}` : `Deleted${noun}`, undo: targets, cursor: s.cursor },
    focusList: openRemoved && !thread ? s.focusList + 1 : s.focusList,
  });
}

export function archive(ids: string[]): void {
  moveThreads(ids, "archive");
}

export function trash(ids: string[]): void {
  moveThreads(ids, "trash");
}

export function archiveStack(sectionId: string): void {
  const s = state;
  const view = selectView(s);
  const section = view.sections.find((x) => x.id === sectionId);
  if (!section) return;
  const top = buildList(s.index, s.threads, view, { ...s.route, stack: null, all: false }, s.now).items.filter(selectable);
  const at = top.findIndex((i) => i.key === `stack:${sectionId}`);
  const item = top[at];
  if (!item || item.type !== "stack") return;
  const ids = new Set(item.threads.map((t) => t.id));
  const next = top[at + 1] ?? top[at - 1];
  const changed = item.threads.map((t) => ({ ...t, mailboxIds: s.index.archived(t) }));
  setState({
    ...s,
    threads: replaceThreads(s, changed),
    route: { ...s.route, stack: null, thread: s.route.thread && ids.has(s.route.thread) ? null : s.route.thread },
    cursor: next?.key ?? null,
    composer: null,
    toast: { id: ++toastId, text: `Archived ${ids.size} from ${section.name}`, undo: item.threads, cursor: item.key },
    focusList: s.focusList + 1,
  });
}

export function undo(): void {
  const s = state;
  if (!s.toast?.undo) return;
  setState({ ...s, threads: replaceThreads(s, s.toast.undo), cursor: s.toast.cursor ?? s.cursor, toast: null });
}

export function dismissToast(id: number): void {
  if (state.toast?.id === id) setState({ ...state, toast: null });
}

export function showToast(text: string): void {
  setState({ ...state, toast: { id: ++toastId, text } });
}

export function toggleStar(id: string): void {
  const t = state.threads.find((x) => x.id === id);
  if (t) setState({ ...state, threads: replaceThreads(state, [{ ...t, starred: !t.starred }]) });
}

export function markUnread(id: string): void {
  const s = state;
  const t = s.threads.find((x) => x.id === id);
  if (!t) return;
  const threads = replaceThreads(s, [{ ...t, unread: !t.unread }]);
  if (!t.unread && s.route.thread === id && !sideReader(s)) {
    return setState({ ...s, threads, route: { ...s.route, thread: null }, cursor: id, composer: null, focusList: s.focusList + 1 });
  }
  setState({ ...s, threads });
}

export function setPreset(id: PresetId): void {
  const s = state;
  if (s.prefs.preset === id) return;
  setState({ ...s, prefs: { ...s.prefs, preset: id }, route: { ...s.route, stack: null, all: false, tab: null, navPage: false } });
}

export function setChange<K extends keyof PresetChanges>(key: K, value: PresetChanges[K]): void {
  setState({ ...state, prefs: withChange(state.prefs, key, value) });
}

export function resetPreset(): void {
  const changes = { ...state.prefs.changes };
  delete changes[state.prefs.preset];
  setState({ ...state, prefs: { ...state.prefs, changes } });
}

export function setAppearance(appearance: Appearance): void {
  setState({ ...state, prefs: { ...state.prefs, appearance } });
}

export function toggleOriginal(sender: string): void {
  const set = new Set(state.prefs.original);
  if (set.has(sender)) set.delete(sender);
  else set.add(sender);
  setState({ ...state, prefs: { ...state.prefs, original: [...set] } });
}

export function setOverlay(overlay: Overlay): void {
  setState({ ...state, overlay });
}

export function setTab(tab: string): void {
  const s = state;
  if (s.route.tab === tab) return;
  setState({ ...s, route: { ...s.route, tab }, cursor: null });
}

export function setAll(all: boolean): void {
  const s = state;
  setState({ ...s, route: { ...s.route, all, stack: null }, cursor: null });
}

export function setScope(scope: Scope): void {
  const s = state;
  setState({ ...s, route: { ...s.route, scope, navPage: false, thread: sideReader(s) ? null : s.route.thread }, cursor: null, focusList: s.focusList + 1 });
}

export function setNavPage(navPage: boolean): void {
  setState({ ...state, route: { ...state.route, navPage } });
}

export function openComposer(thread: string, mode: ReplyMode): void {
  setState({ ...state, composer: { thread, mode } });
}

export function closeComposer(): void {
  setState({ ...state, composer: null });
}

export function setDraft(thread: string, text: string): void {
  const drafts = { ...state.drafts };
  if (text.trim()) drafts[thread] = text;
  else delete drafts[thread];
  setState({ ...state, drafts });
}

export function discardDraft(thread: string): void {
  const drafts = { ...state.drafts };
  delete drafts[thread];
  setState({ ...state, drafts, composer: null });
}

export function isPresetDefault(s: AppState): boolean {
  return !s.prefs.changes[s.prefs.preset];
}

export { presets };
