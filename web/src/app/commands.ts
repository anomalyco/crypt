import { scopeKey } from "../model/mailbox";
import { presetOrder, presets, readerLabel, type Density } from "../model/views";
import { modKey } from "../ui/format";
import {
  archive,
  archiveStack,
  back,
  getState,
  isPresetDefault,
  markUnread,
  moveCursor,
  openComposer,
  openItem,
  resetPreset,
  selectLayout,
  selectList,
  selectThread,
  selectView,
  setAll,
  setAppearance,
  setChange,
  setOverlay,
  setPreset,
  setScope,
  setTab,
  toggleStar,
  trash,
  undo,
  type AppState,
} from "./store";

// Every action and its shortcut lives here once. The keyboard handler and
// the command menu both read this list, so a shortcut shown is a shortcut
// that works.

export type Group = "Conversation" | "Move" | "Go to" | "Layout" | "Density" | "Appearance" | "Settings";

export interface Command {
  id: string;
  group: Group;
  label: string;
  /** Normalised hotkeys, e.g. "e", "shift+u", "mod+,", "arrowdown". */
  hotkeys?: string[];
  /** Keycaps shown in the menu. */
  keys?: string[];
  checked?: boolean;
  run: () => void;
}

type Target = { kind: "thread"; id: string } | { kind: "stack"; id: string; name: string } | null;

export function currentTarget(s: AppState, readerFocused: boolean): Target {
  const layout = selectLayout(s);
  if (s.route.thread && (layout.reader === "replace" || readerFocused)) return { kind: "thread", id: s.route.thread };
  const item = selectList(s).items.find((i) => i.key === s.cursor);
  if (item?.type === "thread") return { kind: "thread", id: item.thread.id };
  if (item?.type === "stack") return { kind: "stack", id: item.section.id, name: item.section.name };
  if (s.route.thread) return { kind: "thread", id: s.route.thread };
  return null;
}

export function buildCommands(s: AppState, readerFocused: boolean): Command[] {
  const view = selectView(s);
  const layout = selectLayout(s);
  const list = selectList(s);
  const target = currentTarget(s, readerFocused);
  const out: Command[] = [];
  const add = (c: Command) => out.push(c);

  if (target?.kind === "thread") {
    const t = s.threads.find((x) => x.id === target.id);
    const isOpen = s.route.thread === target.id;
    if (t) {
      if (!isOpen) add({ id: "open", group: "Conversation", label: "Open", hotkeys: ["enter", "o"], keys: ["Enter"], run: () => openItem(target.id) });
      add({ id: "reply", group: "Conversation", label: "Reply", hotkeys: ["r"], keys: ["R"], run: () => replyTo(target.id, "reply") });
      add({ id: "reply-all", group: "Conversation", label: "Reply all", hotkeys: ["a"], keys: ["A"], run: () => replyTo(target.id, "replyAll") });
      add({ id: "forward", group: "Conversation", label: "Forward", hotkeys: ["f"], keys: ["F"], run: () => replyTo(target.id, "forward") });
      add({ id: "archive", group: "Conversation", label: "Archive", hotkeys: ["e"], keys: ["E"], run: () => archive([target.id]) });
      add({ id: "delete", group: "Conversation", label: "Delete", hotkeys: ["#", "delete", "backspace"], keys: ["#"], run: () => trash([target.id]) });
      add({ id: "star", group: "Conversation", label: t.starred ? "Unstar" : "Star", hotkeys: ["s"], keys: ["S"], run: () => toggleStar(target.id) });
      add({
        id: "unread",
        group: "Conversation",
        label: t.unread ? "Mark as read" : "Mark as unread",
        hotkeys: ["shift+u"],
        keys: ["⇧", "U"],
        run: () => markUnread(target.id),
      });
    }
  } else if (target?.kind === "stack") {
    add({ id: "open", group: "Conversation", label: `Open ${target.name}`, hotkeys: ["enter", "o"], keys: ["Enter"], run: () => openItem(`stack:${target.id}`) });
    add({ id: "archive", group: "Conversation", label: `Archive all in ${target.name}`, hotkeys: ["e"], keys: ["E"], run: () => archiveStack(target.id) });
  }
  if (s.toast?.undo) add({ id: "undo", group: "Conversation", label: "Undo", hotkeys: ["z", "mod+z"], keys: ["Z"], run: undo });

  add({ id: "next", group: "Move", label: "Next conversation", hotkeys: ["j", "arrowdown"], keys: ["J"], run: () => moveCursor(1) });
  add({ id: "prev", group: "Move", label: "Previous conversation", hotkeys: ["k", "arrowup"], keys: ["K"], run: () => moveCursor(-1) });
  const canGoBack = (s.route.thread && layout.reader === "replace") || s.route.stack || s.route.all || (s.route.thread && readerFocused);
  if (canGoBack) add({ id: "back", group: "Move", label: "Back to the list", hotkeys: ["u", "escape"], keys: ["U"], run: back });
  if (view.presentation === "tabs") {
    const i = list.tabs.findIndex((t) => t.id === list.activeTab);
    const step = (d: number) => {
      const next = list.tabs[(i + d + list.tabs.length) % list.tabs.length];
      if (next) setTab(next.id);
    };
    add({ id: "next-split", group: "Move", label: "Next split", hotkeys: ["arrowright"], keys: ["→"], run: () => step(1) });
    add({ id: "prev-split", group: "Move", label: "Previous split", hotkeys: ["arrowleft"], keys: ["←"], run: () => step(-1) });
    for (const t of list.tabs) add({ id: `tab-${t.id}`, group: "Go to", label: t.name, checked: t.id === list.activeTab, run: () => setTab(t.id) });
  }
  if (view.allView) {
    add({ id: "go-inbox", group: "Go to", label: "Inbox", checked: !s.route.all && !s.route.stack, run: () => setAll(false) });
    add({ id: "go-all", group: "Go to", label: "All", checked: s.route.all, run: () => setAll(true) });
  }
  if (view.scope === "navigator") {
    const current = scopeKey(s.route.scope);
    add({ id: "go-inboxes", group: "Go to", label: "All inboxes", checked: current === "inboxes", run: () => setScope({ kind: "inboxes" }) });
    add({ id: "go-starred", group: "Go to", label: "Starred", checked: current === "starred", run: () => setScope({ kind: "starred" }) });
    for (const a of s.index.data.accounts) {
      const id = `${a.id}:inbox`;
      add({ id: `go-${id}`, group: "Go to", label: `${a.name} inbox`, checked: current === id, run: () => setScope({ kind: "mailbox", id }) });
    }
  }

  for (const id of presetOrder) {
    add({ id: `preset-${id}`, group: "Layout", label: `${presets[id].name} layout`, checked: view.id === id, run: () => setPreset(id) });
  }
  if (view.constraints.readers.length > 1) {
    for (const r of view.constraints.readers) {
      add({ id: `reader-${r}`, group: "Layout", label: `Reading pane: ${readerLabel(r).toLowerCase()}`, checked: view.panes.reader === r, run: () => setChange("reader", r) });
    }
  }
  if (view.constraints.navigator === "optional") {
    add({
      id: "navigator",
      group: "Layout",
      label: view.panes.navigator ? "Hide mailboxes" : "Show mailboxes",
      run: () => setChange("navigator", !view.panes.navigator),
    });
  }
  const densities: Density[] = ["compact", "default", "roomy"];
  for (const d of densities) {
    add({ id: `density-${d}`, group: "Density", label: d[0]!.toUpperCase() + d.slice(1), checked: view.row.density === d, run: () => setChange("density", d) });
  }
  for (const a of ["system", "light", "dark"] as const) {
    add({ id: `appearance-${a}`, group: "Appearance", label: a[0]!.toUpperCase() + a.slice(1), checked: s.prefs.appearance === a, run: () => setAppearance(a) });
  }
  add({ id: "settings", group: "Settings", label: "Open settings", hotkeys: ["mod+,"], keys: [modKey, ","], run: () => setOverlay("settings") });
  if (!isPresetDefault(s)) add({ id: "reset", group: "Settings", label: `Reset to ${view.name}`, run: resetPreset });
  return out;
}

function replyTo(id: string, mode: "reply" | "replyAll" | "forward") {
  const s = getState();
  if (s.route.thread !== id) openItem(id);
  openComposer(id, mode);
}

export function selectedThreadTitle(s: AppState): string | null {
  return selectThread(s)?.subject ?? null;
}
