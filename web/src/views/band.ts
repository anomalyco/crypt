import type { Actions } from "../actions"
import { el } from "../dom"
import { fmtUnread } from "../format"
import { icon } from "../icons"
import type { AppState, DraftMode } from "../types"

const COMPOSE_TITLES: Record<DraftMode, string> = {
  New: "New message",
  Reply: "Reply",
  ReplyAll: "Reply all",
  Forward: "Forward",
}

export function composeTitle(mode: DraftMode): string {
  return COMPOSE_TITLES[mode]
}

export function renderReaderActions(
  state: AppState,
  actions: Actions,
  opts: { showPos?: boolean } = {},
): HTMLElement[] {
  const r = state.reader
  if (!r) return []
  const lastMsg = r.page?.messages[r.page.messages.length - 1]
  const anyUnread = r.page ? r.page.messages.some((m) => m.header.unread) : false
  const anyStarred = r.page ? r.page.messages.some((m) => m.header.starred) : false
  const key = r.key

  const inSpam =
    state.scope === "@junk" ||
    state.dir?.boxes.some((b) => b.id === state.scope && b.role === "junk") === true

  const items: HTMLElement[] = [
    inSpam
      ? el(
          "button",
          {
            class: "icon-btn",
            type: "button",
            title: "Not spam (!)",
            "aria-label": "Not spam",
            onClick: () => actions.spamKey(key, false, true),
          },
          icon("inbox", 16),
        )
      : el(
          "button",
          {
            class: "icon-btn",
            type: "button",
            title: "Mark done (E)",
            "aria-label": "Mark done",
            onClick: () => actions.archiveKey(key, true),
          },
          icon("check", 17),
        ),
    el(
      "button",
      {
        class: "icon-btn",
        type: "button",
        title: "Delete (#)",
        "aria-label": "Delete",
        onClick: () => actions.trashKey(key, true),
      },
      icon("trash", 16),
    ),
    el(
      "button",
      {
        class: `icon-btn${anyStarred ? " is-active" : ""}`,
        type: "button",
        title: anyStarred ? "Unstar (S)" : "Star (S)",
        "aria-label": anyStarred ? "Unstar" : "Star",
        "aria-pressed": anyStarred ? "true" : "false",
        onClick: () => actions.toggleStar(key, anyStarred),
      },
      icon(anyStarred ? "starFilled" : "star", 16),
    ),
    el(
      "button",
      {
        class: "icon-btn",
        type: "button",
        title: anyUnread ? "Mark read (U)" : "Mark unread (U)",
        "aria-label": anyUnread ? "Mark read" : "Mark unread",
        disabled: !lastMsg && !r.page,
        onClick: () => actions.toggleRead(key, anyUnread),
      },
      icon(anyUnread ? "mailOpen" : "mailUnread", 16),
    ),
  ]

  if (opts.showPos && r.index > 0 && r.total > 0) {
    items.push(el("span", { class: "band-pos" }, `${r.index} of ${r.total}`))
  }
  return items
}

function scopeTitle(state: AppState): { label: string; named: boolean } {
  if (state.scope === "@inboxes") {
    const activeTab = state.view?.tabs?.find((t) => t.id === (state.tab || state.view?.active_tab))
    const unread = activeTab ? activeTab.unread : (state.view?.count.unread ?? state.dir?.inbox.unread ?? 0)
    return { label: fmtUnread(unread, window.innerWidth <= 680), named: false }
  }
  const unified = state.dir?.unified.find((b) => b.id === state.scope)
  if (unified) return { label: unified.name, named: true }
  const box = state.dir?.boxes.find((b) => b.id === state.scope)
  if (box) {
    if (box.role === "inbox") {
      const acct = state.dir?.accounts.find((a) => a.info.id === box.account)
      return { label: acct?.info.name || acct?.info.address || box.name, named: true }
    }
    return { label: box.leaf || box.name, named: true }
  }
  return { label: state.view?.title || "Mail", named: true }
}

export function renderBand(state: AppState, actions: Actions): HTMLElement {
  const settingsBtn = el(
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

  if (state.screen === "compose" && state.compose) {
    const back = el(
      "button",
      {
        class: "band-back-btn",
        type: "button",
        onClick: () => actions.closeCompose(),
      },
      icon("chevronLeft", 16),
      el("span", null, composeTitle(state.compose.draft.mode)),
    )
    return el(
      "header",
      { class: "band" },
      el("div", { class: "band-left" }, back),
      el("div", { class: "band-center" }),
      el("div", { class: "band-right" }, settingsBtn),
    )
  }

  if (state.screen === "reader" && state.reader) {
    const back = el(
      "button",
      {
        class: "band-back-btn",
        type: "button",
        onClick: () => actions.backFromReader(),
      },
      icon("chevronLeft", 16),
      el("span", null, state.reader.backLabel),
    )

    return el(
      "header",
      { class: "band" },
      el("div", { class: "band-left" }, back),
      el("div", { class: "band-center" }),
      el("div", { class: "band-right" }, ...renderReaderActions(state, actions, { showPos: true }), settingsBtn),
    )
  }

  // List screen: search mode
  if (state.searchQuery !== null) {
    const back = el(
      "button",
      {
        class: "band-back-btn",
        type: "button",
        onClick: () => actions.exitSearch(),
      },
      icon("chevronLeft", 16),
      el("span", null, "Back"),
    )
    return el(
      "header",
      { class: "band" },
      el("div", { class: "band-left" }, back),
      el("div", { class: "band-center" }),
      el("div", { class: "band-right" }, settingsBtn),
    )
  }

  // List screen: normal inbox / mailbox
  const { label, named } = scopeTitle(state)
  const suffix = state.offline ? "Offline" : state.checking ? "Checking…" : ""

  const leadBtn = el(
    "button",
    {
      class: `band-lead-btn${named ? " is-named" : ""}`,
      type: "button",
      "aria-haspopup": "menu",
      "aria-expanded": state.foldersOpen ? "true" : "false",
      title: "Switch mailbox",
      onClick: () => actions.toggleFolders(),
    },
    el("span", { class: "band-lead-label" }, label),
    named ? icon("chevronDown", 13) : null,
    suffix ? el("span", { class: "band-lead-sub" }, `· ${suffix}`) : null,
  )

  const tabs = state.view?.tabs ?? []
  const activeTabId = state.tab ?? state.view?.active_tab ?? tabs[0]?.id ?? null
  let tabsEl: HTMLElement | null = null
  if (tabs.length > 0) {
    tabsEl = el(
      "nav",
      { class: "tabs-track", role: "tablist", "aria-label": "Inbox sections" },
      ...tabs.map((t) =>
        el(
          "button",
          {
            class: `tab-btn${t.id === activeTabId ? " is-active" : ""}`,
            type: "button",
            role: "tab",
            "aria-selected": t.id === activeTabId ? "true" : "false",
            onClick: () => actions.selectTab(t.id),
          },
          t.name,
        ),
      ),
    )
  }

  return el(
    "header",
    { class: "band" },
    el("div", { class: "band-left" }, leadBtn),
    el("div", { class: "band-center" }, tabsEl),
    el("div", { class: "band-right" }, settingsBtn),
  )
}
