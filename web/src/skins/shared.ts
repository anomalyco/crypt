import type { Actions } from "../actions"
import { el, keycaps, modSymbol } from "../dom"
import { fmtCount, fmtUnread } from "../format"
import { icon } from "../icons"
import type { AppState } from "../types"
import { populateFolderNav } from "../views/folders"

export function canCompose(state: AppState): boolean {
  const accounts = state.dir?.accounts
  if (!accounts || accounts.length === 0) return false
  return accounts.some((a) => a.rights.can_draft)
}

export function activePlaceTitle(state: AppState): string {
  if (state.searchQuery !== null) return "Search"
  const dir = state.dir
  if (state.scope === "@inboxes") {
    return (dir?.accounts.length ?? 0) > 1 ? "All inboxes" : "Inbox"
  }
  const unified = dir?.unified.find((b) => b.id === state.scope)
  if (unified) return unified.name
  const box = dir?.boxes.find((b) => b.id === state.scope)
  if (box) {
    if (box.role === "inbox") {
      const acct = dir?.accounts.find((a) => a.info.id === box.account)
      return acct?.info.name || acct?.info.address || box.name
    }
    return box.leaf || box.name
  }
  return state.view?.title || "Mail"
}

export function unreadSummary(state: AppState, compact = false): string {
  if (state.searchQuery !== null) {
    if (state.loadingList) return "Searching…"
    return `${fmtCount(state.searchTotal)} ${state.searchTotal === 1 ? "result" : "results"}`
  }
  const tabs = state.view?.tabs ?? []
  const activeTabId = state.tab ?? state.view?.active_tab
  const activeTab = state.scope === "@inboxes" ? tabs.find((t) => t.id === activeTabId) : undefined
  const unread = activeTab ? activeTab.unread : (state.view?.count.unread ?? state.dir?.inbox.unread ?? 0)
  const base = fmtUnread(unread, compact)
  const issue = state.offline
    ? "Offline"
    : state.checking
      ? "Checking…"
      : (state.dir?.accounts.find((a) => a.trouble)?.trouble ?? "")
  return issue ? `${base} · ${issue}` : base
}

export function renderSearchTrigger(
  label: string,
  actions: Actions,
  className = "",
): HTMLElement {
  return el(
    "button",
    {
      class: `skin-search-btn ${className}`.trim(),
      type: "button",
      "aria-label": label,
      onClick: () => actions.openPalette({ kind: "commands" }),
    },
    icon("search", 15),
    el("span", { class: "skin-search-label" }, label),
    keycaps([modSymbol(), "K"]),
  )
}

export function renderSettingsButton(state: AppState, actions: Actions): HTMLElement {
  return el(
    "button",
    {
      class: `icon-btn${state.settingsOpen ? " is-active" : ""}`,
      type: "button",
      title: "Settings",
      "aria-label": "Settings",
      onClick: () => actions.openSettings(),
    },
    icon("settings", 17),
  )
}

export function renderFoldersToggle(
  state: AppState,
  actions: Actions,
  className = "",
): HTMLElement {
  return el(
    "button",
    {
      class: `icon-btn ${className}`.trim(),
      type: "button",
      title: "Mailboxes",
      "aria-label": "Mailboxes",
      "aria-haspopup": "menu",
      "aria-expanded": state.foldersOpen ? "true" : "false",
      onClick: () => actions.toggleFolders(),
    },
    icon("menu", 17),
  )
}

export function renderSidebar(
  state: AppState,
  actions: Actions,
  opts: { className?: string; header?: HTMLElement | null } = {},
): HTMLElement {
  const nav = el("nav", { class: "skin-sidebar-scroll", "aria-label": "Mailboxes" })
  populateFolderNav(nav, state, actions)
  return el(
    "aside",
    { class: `skin-sidebar ${opts.className ?? ""}`.trim() },
    opts.header ?? null,
    nav,
  )
}