import type { Actions } from "../actions"
import { el, keycaps, modSymbol } from "../dom"
import { fmtCount, fmtRowTime } from "../format"
import { icon } from "../icons"
import type { AppState, ConvKey, DirectoryData, DraftRowData, ThreadRow } from "../types"

export function threadCursorId(key: ConvKey): string {
  return `${key.account}\x1f${key.id}`
}

export function draftCursorId(id: string): string {
  return `draft:${id}`
}

let lastPointerX = -1
let lastPointerY = -1
let searchDraftQuery: string | null = null
let searchDraftText = ""

function onRowPointerMove(ev: PointerEvent, id: string, actions: Actions): void {
  if (ev.clientX === lastPointerX && ev.clientY === lastPointerY) return
  lastPointerX = ev.clientX
  lastPointerY = ev.clientY
  actions.setCursor(id)
}

export interface RenderListOptions {
  showDock?: boolean
  activeKey?: string | null
  tag?: "main" | "section" | "div"
}

// Only the multi-account unified inbox shows account context, when opted in (#53).
export function inboxAccountLabel(
  state: Pick<AppState, "scope" | "searchQuery"> & {
    prefs: { showAccountLabels: boolean }
    dir: Pick<DirectoryData, "accounts"> | null
  },
  id: string,
): string {
  if (!state.prefs.showAccountLabels) return ""
  const accounts = state.dir?.accounts ?? []
  if (state.scope !== "@inboxes" || state.searchQuery !== null || accounts.length < 2) return ""
  const account = accounts.find((a) => a.info.id === id)?.info
  if (!account) return ""
  const duplicate = accounts.some((a) => a.info.id !== id && a.info.name === account.name)
  return (!account.name || duplicate ? account.address || account.name : account.name) || ""
}

function buildThreadRow(
  thread: ThreadRow,
  state: AppState,
  actions: Actions,
  activeKey: string | null,
): HTMLElement {
  const id = threadCursorId(thread.key)
  const f = thread.facts
  const senderLabel = thread.participants || f.sender || f.sender_address || "(No sender)"
  const subjectLabel = f.subject || "(No subject)"
  const previewLabel = f.preview || ""
  const isCursor = state.cursorKey === id
  const isReading = activeKey !== null && activeKey === id

  const flags: Node[] = []
  if (f.attachment) flags.push(icon("paperclip", 13))
  if (f.starred) flags.push(icon("starFilled", 13))

  const row = el(
    "div",
    {
      class: `mail-row${f.unread ? " is-unread" : ""}${isCursor ? " is-cursor" : ""}${isReading ? " is-reading" : ""}`,
      role: "option",
      "aria-selected": isCursor ? "true" : "false",
      "aria-current": isReading ? "true" : undefined,
      dataset: { cursorId: id },
      onPointermove: (ev: PointerEvent) => onRowPointerMove(ev, id, actions),
      onClick: () => actions.openThread(thread),
    },
    f.unread ? el("span", { class: "unread-dot", "aria-label": "Unread" }) : null,
    el(
      "div",
      { class: "row-sender" },
      el("span", { class: "row-sender-name" }, senderLabel),
      f.messages > 1 ? el("span", { class: "row-count" }, String(f.messages)) : null,
    ),
    el(
      "div",
      { class: "row-main" },
      el("span", { class: "row-subject" }, subjectLabel),
      previewLabel ? el("span", { class: "row-preview" }, previewLabel) : null,
      (() => {
        const acct = inboxAccountLabel(state, thread.key.account)
        return acct ? el("span", { class: "row-account", title: `Account: ${acct}`, "aria-label": `Account: ${acct}` }, acct) : null
      })(),
    ),
    el("div", { class: "row-flags" }, ...flags),
    el("div", { class: "row-time" }, fmtRowTime(f.date, state.view?.clock ?? null)),
  )
  return row
}

function buildDraftRow(
  draft: DraftRowData,
  state: AppState,
  actions: Actions,
  activeKey: string | null,
): HTMLElement {
  const id = draftCursorId(draft.id)
  const isCursor = state.cursorKey === id
  const isReading = activeKey !== null && activeKey === id
  const toLabel = draft.to.length > 0 ? draft.to.join(", ") : "Draft"
  const subjectLabel = draft.subject || "(No subject)"

  return el(
    "div",
    {
      class: `mail-row${isCursor ? " is-cursor" : ""}${isReading ? " is-reading" : ""}`,
      role: "option",
      "aria-selected": isCursor ? "true" : "false",
      "aria-current": isReading ? "true" : undefined,
      dataset: { cursorId: id },
      onPointermove: (ev: PointerEvent) => onRowPointerMove(ev, id, actions),
      onClick: () => actions.openDraftRow(draft),
    },
    el(
      "div",
      { class: "row-sender" },
      el("span", { class: "row-sender-name" }, toLabel),
    ),
    el(
      "div",
      { class: "row-main" },
      el("span", { class: "row-subject" }, subjectLabel),
      draft.preview ? el("span", { class: "row-preview" }, draft.preview) : null,
    ),
    el("div", { class: "row-flags" }),
    el("div", { class: "row-time" }, fmtRowTime(draft.date, state.view?.clock ?? null)),
  )
}

/** DraftRows for the active Drafts scope plus indexed threads not already covered by a draft. */
export function draftScopeRows(
  state: Pick<AppState, "scope" | "dir" | "draftRows" | "rows">,
): { drafts: DraftRowData[]; threads: ThreadRow[] } {
  const scopeAccount = state.dir?.boxes.find((b) => b.id === state.scope)?.account ?? ""
  const drafts = state.draftRows.filter((d) => !scopeAccount || d.account === scopeAccount)
  const covered = new Set<string>()
  for (const d of drafts) {
    if (d.conversation) covered.add(threadCursorId({ account: d.account, id: d.conversation }))
  }
  const threads: ThreadRow[] = []
  for (const r of state.rows) {
    if ("Thread" in r && !covered.has(threadCursorId(r.Thread.key))) {
      threads.push(r.Thread)
    }
  }
  return { drafts, threads }
}

export function isDraftsScope(state: AppState): boolean {
  if (state.scope === "@drafts") return true
  const box = state.dir?.boxes.find((b) => b.id === state.scope)
  return box?.role === "drafts"
}

export function renderList(
  state: AppState,
  actions: Actions,
  opts: RenderListOptions = {},
): HTMLElement {
  const { showDock = true, activeKey = null, tag = "main" } = opts
  const tray = el(tag, { class: "tray" })

  if (state.searchQuery === null) {
    searchDraftQuery = null
    searchDraftText = ""
  } else if (searchDraftQuery !== state.searchQuery) {
    searchDraftQuery = state.searchQuery
    searchDraftText = state.searchQuery
  }

  // Search header bar
  if (state.searchQuery !== null) {
    const input = el("input", {
      class: "search-bar-input",
      type: "search",
      value: searchDraftText,
      placeholder: "Search mail",
      "aria-label": "Search mail",
      onInput: () => {
        searchDraftText = input.value
      },
      onKeydown: (ev: KeyboardEvent) => {
        if (ev.key === "Enter") {
          ev.preventDefault()
          actions.runSearch(input.value)
        } else if (ev.key === "Escape") {
          if (state.palette.kind !== "closed" || state.settingsOpen || state.foldersOpen) return
          ev.preventDefault()
          ev.stopPropagation()
          actions.exitSearch()
        }
      },
    })
    const countText = state.loadingList
      ? "Searching…"
      : `${fmtCount(state.searchTotal)} ${state.searchTotal === 1 ? "result" : "results"}`

    tray.appendChild(
      el(
        "div",
        { class: "search-bar" },
        icon("search", 15),
        input,
        el("span", { class: "search-bar-count" }, countText),
        el(
          "button",
          {
            class: "icon-btn",
            type: "button",
            title: "Clear search",
            "aria-label": "Clear search",
            onClick: () => actions.exitSearch(),
          },
          icon("close", 15),
        ),
      ),
    )
  }

  // Error state
  if (state.listError && !state.loadingList) {
    tray.appendChild(
      el(
        "div",
        { class: "empty-state" },
        el("p", { class: "empty-title" }, "Couldn't load mail"),
        el("p", { class: "empty-sub" }, state.listError),
        el(
          "button",
          {
            class: "key-btn",
            type: "button",
            onClick: () => {
              if (state.searchQuery !== null) actions.runSearch(state.searchQuery)
              else actions.openScope(state.scope, state.tab)
            },
          },
          "Try again",
        ),
      ),
    )
    return tray
  }

  // Initial loading
  const isEmptyForMode =
    state.searchQuery !== null
      ? state.searchHits.length === 0
      : isDraftsScope(state)
        ? (() => { const d = draftScopeRows(state); return d.drafts.length === 0 && d.threads.length === 0 })()
        : state.rows.length === 0
  if (state.loadingList && isEmptyForMode) {
    tray.appendChild(
      el(
        "div",
        { class: "empty-state" },
        el("p", { class: "empty-sub" }, state.searchQuery !== null ? "Searching…" : "Loading…"),
      ),
    )
    return tray
  }

  const scroll = el("div", {
    class: "list-scroll",
    role: "listbox",
    "aria-label": "Conversations",
    onClick: (ev: MouseEvent) => {
      if (ev.target === scroll) actions.setCursor(null)
    },
  })

  if (state.searchQuery !== null) {
    if (state.searchHits.length === 0) {
      tray.appendChild(
        el(
          "div",
          { class: "empty-state" },
          el("p", { class: "empty-title" }, "No matching mail"),
          el("p", { class: "empty-sub" }, `Nothing matched “${state.searchQuery}”.`),
        ),
      )
      return tray
    }
    for (const hit of state.searchHits) {
      scroll.appendChild(buildThreadRow(hit.row, state, actions, activeKey))
    }
    if (state.searchNext) {
      scroll.appendChild(
        el(
          "div",
          { class: "list-footer" },
          el(
            "button",
            {
              class: "key-btn",
              type: "button",
              disabled: state.loadingMore,
              onClick: () => actions.loadMore(),
            },
            state.loadingMore ? "Loading…" : "Load more",
          ),
        ),
      )
    }
  } else if (isDraftsScope(state)) {
    const { drafts: localDrafts, threads: indexedThreads } = draftScopeRows(state)
    if (localDrafts.length === 0 && indexedThreads.length === 0) {
      tray.appendChild(
        el(
          "div",
          { class: "empty-state" },
          el("p", { class: "empty-title" }, "No drafts"),
          el("p", { class: "empty-sub" }, "Messages you start and save appear here."),
        ),
      )
    } else {
      if (localDrafts.length > 0) {
        scroll.appendChild(el("div", { class: "day-heading" }, "Saved drafts"))
        for (const d of localDrafts) scroll.appendChild(buildDraftRow(d, state, actions, activeKey))
      }
      if (indexedThreads.length > 0) {
        if (localDrafts.length > 0) scroll.appendChild(el("div", { class: "day-heading" }, "Synced drafts"))
        for (const t of indexedThreads) scroll.appendChild(buildThreadRow(t, state, actions, activeKey))
      }
      tray.appendChild(scroll)
    }
  } else {
    if (state.rows.length === 0) {
      const noAccounts = (state.dir?.accounts.length ?? 0) === 0
      tray.appendChild(
        el(
          "div",
          { class: "empty-state" },
          el("p", { class: "empty-title" }, noAccounts ? "No accounts connected" : "All clear"),
          el(
            "p",
            { class: "empty-sub" },
            noAccounts
              ? "Add an email account in the Crypt desktop app."
              : "Nothing here right now.",
          ),
        ),
      )
    } else {
      for (const row of state.rows) {
        if ("Heading" in row) {
          scroll.appendChild(el("div", { class: "day-heading" }, row.Heading.label))
        } else if ("Thread" in row) {
          scroll.appendChild(buildThreadRow(row.Thread, state, actions, activeKey))
        }
      }
      if (state.nextCursor) {
        scroll.appendChild(
          el(
            "div",
            { class: "list-footer" },
            el(
              "button",
              {
                class: "key-btn",
                type: "button",
                disabled: state.loadingMore,
                onClick: () => actions.loadMore(),
              },
              state.loadingMore ? "Loading…" : "Load more",
            ),
          ),
        )
      }
      tray.appendChild(scroll)
    }
  }

  if (state.searchQuery !== null) {
    tray.appendChild(scroll)
  }

  // Floating ⌘K command bar (hidden during search; CSS hides during overlay)
  const hasAccounts = (state.dir?.accounts.length ?? 0) > 0
  if (showDock && state.searchQuery === null && hasAccounts) {
    const dock = el(
      "div",
      { class: "dock" },
      el(
        "button",
        {
          class: "dock-btn",
          type: "button",
          "aria-label": "Search or run a command",
          onClick: () => actions.openPalette({ kind: "commands" }),
        },
        icon("search", 15),
        el("span", { class: "dock-label" }, "Search or run a command"),
        keycaps([modSymbol(), "K"]),
      ),
    )
    tray.appendChild(dock)
  }

  return tray
}
