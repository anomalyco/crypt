import type { Actions } from "../actions"
import { el, keycaps, modSymbol } from "../dom"
import { fmtCount, fmtRowTime, fmtUnread } from "../format"
import { icon } from "../icons"
import type { AccountTrouble, AppState, ViewClock } from "../types"
import { populateFolderNav } from "../views/folders"

export function troubleLabel(t: AccountTrouble): string {
  if (t.reason === "keychainWouldAsk" || t.kind === "Keychain") return "Keychain locked"
  switch (t.kind) {
    case "SignIn":
      return "Sign in again"
    case "Certificate":
      return "Certificate error"
    case "ServerRefusing":
      return "Server refused"
    case "RateLimited":
      return "Rate limited"
    case "Storage":
      return "Couldn’t save"
    case "Offline":
      return "Offline"
    default:
      return "Couldn’t check mail"
  }
}

export function troubleDetail(t: AccountTrouble): string {
  switch (t.reason) {
    case "authRefused":
      return t.kind === "SignIn"
        ? "The server refused your saved sign-in."
        : "Sign-in refused. Crypt will try again."
    case "sessionExpired":
      return "Your sign-in session expired."
    case "permissionDenied":
      return "The server denied access to this mailbox."
    case "apiNotEnabled":
      return "Gmail API isn’t enabled for this app."
    case "keychainWouldAsk":
      return "Unlock your keychain to resume syncing."
    case "certificateUntrusted":
      return "Server certificate couldn’t be verified."
    case "timeout":
      return "The server took too long to answer."
    case "transportFailed":
      return "Connection to the server was interrupted."
    case "serverUnavailable":
      return "The mail server is temporarily unavailable."
    case "serverRefused":
      return "The mail server refused the request."
    case "rateLimited":
      return "The server asked Crypt to slow down."
    case "invalidResponse":
      return "The server sent an unexpected reply."
    case "invalidEndpoint":
      return "The saved server address isn’t valid."
    case "mailboxMissing":
      return "Mailbox folder wasn’t found on the server."
    case "checkpointExpired":
      return "Sync progress expired. Retry to refresh."
    case "limitExceeded":
      return "Server reply exceeded the size limit."
    case "unsupported":
      return "Server doesn’t support this sync step."
    case "storageFailed":
      return "Couldn’t save mail. Check free disk space."
    default:
      switch (t.kind) {
        case "SignIn":
          return "Sign in again to keep checking mail."
        case "Certificate":
          return "Server certificate couldn’t be verified."
        case "ServerRefusing":
          return "The mail server refused the request."
        case "RateLimited":
          return "The server asked Crypt to slow down."
        case "Storage":
          return "Couldn’t save mail. Check free disk space."
        case "Offline":
          return "Couldn’t reach the server. Check network."
        case "Keychain":
          return "Unlock your keychain to resume syncing."
        default:
          return "Couldn’t check mail for this account."
      }
  }
}

export function troubleMeta(t: AccountTrouble, clock: ViewClock | null): string {
  const parts: string[] = []
  if (t.since_ms > 0) {
    const when = fmtRowTime(t.since_ms, clock)
    if (when) parts.push(`Since ${when}`)
  }
  if (t.attempts === 1) parts.push("1 try")
  else if (t.attempts > 1) parts.push(`${fmtCount(t.attempts)} tries`)
  return parts.join(" · ")
}

export function troubleCanRetry(t: AccountTrouble): boolean {
  if (t.reason === "keychainWouldAsk" || t.kind === "Keychain") return false
  return t.kind !== "SignIn" && t.kind !== "Certificate"
}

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
  const trouble = state.dir?.accounts.find((a) => a.trouble)?.trouble
  const issue = state.offline
    ? "Offline"
    : state.checking
      ? "Checking…"
      : trouble
        ? troubleLabel(trouble)
        : ""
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