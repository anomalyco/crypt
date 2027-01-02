import type { Actions } from "../actions"
import { el, enterSymbol, keycaps, modSymbol } from "../dom"
import { isAccountGoogle } from "../format"
import { UI_SKINS } from "../skins"
import {
  fuzzyScore,
  isValidMailbox,
  keywordScore,
  normalizeSenderAlias,
  senderAliasKind,
  senderAliasMatches,
} from "../sanitize"
import type { AppState, ConvKey } from "../types"
import { draftScopeRows, isDraftsScope } from "./list"

export interface PaletteItem {
  title: string
  detail?: string
  keys?: string[]
  keywords?: string
  run: () => void
  keepOpen?: boolean
}

function activeThreadTarget(state: AppState): {
  key: ConvKey
  lastMsgId?: string
  unread: boolean
  starred: boolean
  inReader: boolean
} | null {
  if (state.screen === "reader" && state.reader?.page) {
    const p = state.reader.page
    const last = p.messages[p.messages.length - 1]
    return {
      key: p.key,
      lastMsgId: last?.header.id,
      unread: p.messages.some((m) => m.header.unread),
      starred: p.messages.some((m) => m.header.starred),
      inReader: true,
    }
  }
  if (state.screen === "list" && state.cursorKey && !state.cursorKey.startsWith("draft:")) {
    const pool =
      state.searchQuery !== null
        ? state.searchHits.map((h) => h.row)
        : isDraftsScope(state)
          ? draftScopeRows(state).threads
          : state.rows.filter((r) => "Thread" in r).map((r) => r.Thread)
    const found = pool.find((t) => `${t.key.account}\x1f${t.key.id}` === state.cursorKey)
    if (found) {
      return {
        key: found.key,
        unread: found.facts.unread,
        starred: found.facts.starred,
        inReader: false,
      }
    }
  }
  return null
}

function archiveScopeId(state: AppState): string {
  const unifiedArch = state.dir?.unified.find((b) => b.role === "archive")
  if (unifiedArch) return unifiedArch.id
  const boxArch = state.dir?.boxes.find((b) => b.role === "archive")
  if (boxArch) return boxArch.id
  return "@live"
}

export function buildPaletteItems(state: AppState, actions: Actions): {
  placeholder: string
  empty: string
  items: PaletteItem[]
} {
  const mode = state.palette
  const q = state.paletteQuery.trim()

  if (mode.kind === "fromDraft" || mode.kind === "fromDefault") {
    const editing = mode.kind === "fromDraft"
    const acct = state.dir?.accounts.find((a) => a.info.id === mode.account)
    const verified = (acct?.identities ?? []).filter((i) => i.verified)
    const aliases = (acct?.sender_aliases ?? []).map((a) => a.pattern)
    const currentFrom = editing ? (state.compose?.from ?? "") : ""
    const hasAliases = aliases.length > 0
    const nonGoogle = acct ? !isAccountGoogle(acct.info.kind) : false

    const raw: Array<{ score: number; item: PaletteItem }> = []

    if (q && isValidMailbox(q)) {
      const typed = q.toLowerCase()
      const matchedPat = aliases.find((p) => senderAliasMatches(p, typed))
      if (matchedPat) {
        const listed =
          (editing && currentFrom.toLowerCase() === typed) ||
          verified.some((s) => s.address.toLowerCase() === typed)
        if (!listed) {
          raw.push({
            score: -10,
            item: {
              title: `Use ${typed}`,
              detail: `Matches ${matchedPat}`,
              keys: [enterSymbol()],
              run: () => {
                if (editing) actions.pickDraftFrom(typed)
                else void actions.setDefaultFrom(mode.account, typed)
              },
            },
          })
        }
      }
    }

    if (editing && currentFrom && !verified.some((s) => s.address.toLowerCase() === currentFrom.toLowerCase())) {
      const sc = fuzzyScore(q, `${currentFrom} alias`)
      if (sc !== null) {
        raw.push({
          score: sc,
          item: {
            title: currentFrom,
            detail: "Current",
            run: () => actions.pickDraftFrom(currentFrom),
          },
        })
      }
    }

    for (const sender of verified) {
      const sc = fuzzyScore(q, `${sender.address} ${sender.name}`)
      if (sc === null) continue
      const chosen = editing ? currentFrom.toLowerCase() === sender.address.toLowerCase() : sender.default
      raw.push({
        score: sc + (chosen ? -0.5 : 0),
        item: {
          title: sender.address,
          detail: chosen ? "Current" : sender.name,
          run: () => {
            if (editing) actions.pickDraftFrom(sender.address)
            else void actions.setDefaultFrom(mode.account, sender.address)
          },
        },
      })
    }

    if (!editing && acct) {
      const sc = fuzzyScore(q, `Use provider default reset ${acct.info.name}`)
      if (sc !== null) {
        raw.push({
          score: sc + 20,
          item: {
            title: "Use provider default",
            detail: acct.info.name || acct.info.address || undefined,
            run: () => void actions.setDefaultFrom(mode.account, null),
          },
        })
      }
    }

    if (editing && nonGoogle && (!q || fuzzyScore(q, "Manage sender aliases") !== null)) {
      const summary =
        aliases.length === 0
          ? "Add alias or wildcard"
          : aliases.length === 1
            ? aliases[0]
            : `${aliases[0]} + ${aliases.length - 1} more`
      raw.push({
        score: 50,
        item: {
          title: "Manage sender aliases",
          detail: summary,
          keepOpen: true,
          run: () => actions.openPalette({ kind: "aliases", account: mode.account }),
        },
      })
    }

    raw.sort((a, b) => a.score - b.score)
    const empty =
      hasAliases && q && isValidMailbox(q)
        ? "Doesn't match a saved alias for this account"
        : hasAliases && q
          ? "Type an address matching a saved alias"
          : "No addresses match"

    return {
      placeholder: editing
        ? hasAliases
          ? "From — pick or type an alias"
          : "From"
        : hasAliases
          ? "Default sender — pick or type an alias"
          : "Default sender",
      empty,
      items: raw.map((r) => r.item),
    }
  }

  if (mode.kind === "aliasAccount") {
    const accounts = (state.dir?.accounts ?? []).filter((a) => !isAccountGoogle(a.info.kind))
    const raw: Array<{ score: number; item: PaletteItem }> = []
    for (const a of accounts) {
      const address = a.info.address || ""
      const sc = fuzzyScore(q, `${a.info.name} ${address}`)
      if (sc === null) continue
      const n = a.sender_aliases.length
      raw.push({
        score: sc,
        item: {
          title: a.info.name || address,
          detail: n === 0 ? address : `${address} · ${n} ${n === 1 ? "alias" : "aliases"}`,
          keepOpen: true,
          run: () => actions.openPalette({ kind: "aliases", account: a.info.id }),
        },
      })
    }
    raw.sort((a, b) => a.score - b.score)
    return {
      placeholder: "Choose account for sender aliases",
      empty: "No eligible accounts (Gmail aliases are managed in Google).",
      items: raw.map((r) => r.item),
    }
  }

  if (mode.kind === "aliases") {
    const acct = state.dir?.accounts.find((a) => a.info.id === mode.account)
    const aliases = (acct?.sender_aliases ?? []).map((a) => a.pattern)
    const items: PaletteItem[] = []
    const norm = q ? normalizeSenderAlias(q) : null
    if (norm && !aliases.some((p) => p.toLowerCase() === norm)) {
      items.push({
        title: `Add ${norm}`,
        detail: senderAliasKind(norm),
        keys: [enterSymbol()],
        keepOpen: true,
        run: () => void actions.addSenderAlias(mode.account, norm),
      })
    }
    for (const pat of aliases) {
      const kind = senderAliasKind(pat)
      if (!q || fuzzyScore(q, `${pat} ${kind}`) !== null) {
        items.push({
          title: pat,
          detail: `${kind} · Remove`,
          keepOpen: true,
          run: () => void actions.removeSenderAlias(mode.account, pat),
        })
      }
    }
    const acctAddress = acct?.info.address || ""
    return {
      placeholder: `Sender aliases${acct && acctAddress ? ` — ${acctAddress}` : ""}`,
      empty: q
        ? "Use name@domain.com, *@domain.com, or *@*.domain.com"
        : "Type an alias or wildcard, like *@*.domain.com",
      items,
    }
  }

  // Default: global command palette
  const target = activeThreadTarget(state)
  const hasAccounts = (state.dir?.accounts.length ?? 0) > 0
  const hasAliasAccount = (state.dir?.accounts ?? []).some((a) => !isAccountGoogle(a.info.kind))
  const commands: PaletteItem[] = []

  if (hasAccounts) {
    commands.push({
      title: "New message",
      keys: ["C"],
      keywords: "compose write email",
      run: () => actions.startDraft("New"),
    })
  }
  if (target?.inReader && target.lastMsgId) {
    commands.push(
      {
        title: "Reply",
        keys: ["R"],
        keywords: "respond",
        run: () => actions.startDraft("Reply", target.key.account, target.lastMsgId),
      },
      {
        title: "Reply all",
        keys: ["A"],
        keywords: "respond everyone",
        run: () => actions.startDraft("ReplyAll", target.key.account, target.lastMsgId),
      },
      {
        title: "Forward",
        keys: ["F"],
        keywords: "send pass on",
        run: () => actions.startDraft("Forward", target.key.account, target.lastMsgId),
      },
    )
  } else if (hasAccounts) {
    commands.push(
      {
        title: "Reply",
        keys: ["R"],
        keywords: "respond",
        run: () => actions.startDraft("Reply"),
      },
      {
        title: "Reply all",
        keys: ["A"],
        keywords: "respond everyone",
        run: () => actions.startDraft("ReplyAll"),
      },
      {
        title: "Forward",
        keys: ["F"],
        keywords: "send pass on",
        run: () => actions.startDraft("Forward"),
      },
    )
  }

  if (target) {
    commands.push(
      {
        title: "Mark done",
        keys: ["E"],
        keywords: "archive",
        run: () => actions.archiveKey(target.key, target.inReader),
      },
      {
        title: "Delete",
        keys: ["#"],
        keywords: "trash remove bin",
        run: () => actions.trashKey(target.key, target.inReader),
      },
      {
        title: target.starred ? "Remove star" : "Star or unstar",
        keys: ["S"],
        keywords: "flag favorite",
        run: () => actions.toggleStar(target.key, target.starred),
      },
      {
        title: target.unread ? "Mark read" : "Mark read or unread",
        keys: ["U"],
        keywords: "unread seen",
        run: () => actions.toggleRead(target.key, target.unread),
      },
    )
  }

  commands.push(
    { title: "Inbox", keywords: "important mail home", run: () => actions.openScope("@inboxes", null) },
    { title: "Starred", keywords: "flagged favorites", run: () => actions.openScope("@starred") },
    { title: "Sent", keywords: "outbox", run: () => actions.openScope("@sent") },
    { title: "Drafts", keywords: "saved unsent", run: () => actions.openScope("@drafts") },
    { title: "Archive", keywords: "done all mail", run: () => actions.openScope(archiveScopeId(state)) },
    { title: "Trash", keywords: "deleted bin", run: () => actions.openScope("@trash") },
    { title: "All Mail", keywords: "everything live", run: () => actions.openScope("@live") },
  )

  if (hasAliasAccount) {
    commands.push({
      title: "Sender aliases",
      keywords: "from wildcard catch-all domain custom",
      keepOpen: true,
      run: () => actions.openAliases(),
    })
  }

  for (const skin of UI_SKINS) {
    commands.push({
      title: `Layout: ${skin.name}`,
      detail: state.prefs.layout === skin.id ? "Current" : skin.summary,
      keywords: skin.keywords,
      run: () => actions.setLayout(skin.id),
    })
  }

  commands.push(
    { title: "Check mail", keywords: "sync refresh fetch", run: () => actions.checkNow() },
    { title: "Settings", keys: [modSymbol(), ","], keywords: "preferences theme appearance", run: () => actions.openSettings() },
    { title: "Sign out", keywords: "logout exit", run: () => void actions.logout() },
  )

  const scored: Array<{ score: number; order: number; item: PaletteItem }> = []
  commands.forEach((item, order) => {
    const titleSc = fuzzyScore(q, item.title)
    const kwSc = q ? keywordScore(q, item.keywords ?? "") : null
    const sc = titleSc !== null && kwSc !== null ? Math.min(titleSc, kwSc) : (titleSc ?? kwSc)
    if (sc !== null) scored.push({ score: sc, order, item })
  })
  scored.sort((a, b) => a.score - b.score || a.order - b.order)

  const items = scored.map((s) => s.item)
  if (q) {
    const searchItem: PaletteItem = {
      title: `Search mail for “${q}”`,
      keys: [enterSymbol()],
      run: () => actions.runSearch(q),
    }
    if (scored.length === 0 || scored[0].score >= 6) items.unshift(searchItem)
    else items.push(searchItem)
  }

  return {
    placeholder: "Search or run a command",
    empty: "No matching commands",
    items,
  }
}

export function renderPaletteList(
  listEl: HTMLElement,
  state: AppState,
  actions: Actions,
): PaletteItem[] {
  const { items, empty } = buildPaletteItems(state, actions)
  while (listEl.firstChild) listEl.removeChild(listEl.firstChild)

  if (items.length === 0) {
    listEl.appendChild(el("div", { class: "palette-empty" }, empty))
    return items
  }

  const active = Math.max(0, Math.min(state.paletteIndex, items.length - 1))
  items.forEach((item, idx) => {
    const row = el(
      "button",
      {
        class: `palette-row${idx === active ? " is-active" : ""}`,
        type: "button",
        role: "option",
        "aria-selected": idx === active ? "true" : "false",
        onMouseenter: () => {
          if (state.paletteIndex !== idx) actions.setPaletteIndex(idx)
        },
        onClick: () => {
          if (!item.keepOpen) actions.closePalette()
          item.run()
        },
      },
      el(
        "span",
        { class: "palette-row-main" },
        el("span", { class: "palette-row-title" }, item.title),
        item.detail ? el("span", { class: "palette-row-detail" }, item.detail) : null,
      ),
      item.keys ? keycaps(item.keys) : null,
    )
    listEl.appendChild(row)
  })
  return items
}

export function renderPalette(state: AppState, actions: Actions): HTMLElement {
  const { placeholder } = buildPaletteItems(state, actions)
  const listEl = el("div", { class: "palette-list", role: "listbox", id: "palette-list" })
  renderPaletteList(listEl, state, actions)

  const input = el("input", {
    class: "palette-input",
    id: "palette-input",
    type: "text",
    value: state.paletteQuery,
    placeholder,
    autocomplete: "off",
    spellcheck: "false",
    "aria-label": placeholder,
    onInput: () => actions.setPaletteQuery(input.value),
    onKeydown: (ev: KeyboardEvent) => {
      const { items } = buildPaletteItems(state, actions)
      if (ev.key === "ArrowDown") {
        ev.preventDefault()
        ev.stopPropagation()
        if (items.length > 0) actions.setPaletteIndex((state.paletteIndex + 1) % items.length)
      } else if (ev.key === "ArrowUp") {
        ev.preventDefault()
        ev.stopPropagation()
        if (items.length > 0) actions.setPaletteIndex((state.paletteIndex - 1 + items.length) % items.length)
      } else if (ev.key === "Enter") {
        ev.preventDefault()
        ev.stopPropagation()
        if (items.length > 0) {
          const picked = items[Math.max(0, Math.min(state.paletteIndex, items.length - 1))]
          if (!picked.keepOpen) actions.closePalette()
          picked.run()
        }
      } else if (ev.key === "Escape") {
        ev.preventDefault()
        ev.stopPropagation()
        actions.closePalette()
      }
    },
  })

  const sheet = el(
    "div",
    { class: "palette", role: "dialog", "aria-modal": "true", "aria-label": placeholder },
    el(
      "div",
      { class: "palette-head" },
      input,
      el(
        "button",
        { type: "button", title: "Close", "aria-label": "Close", onClick: () => actions.closePalette() },
        keycaps(["Esc"]),
      ),
    ),
    listEl,
  )

  const scrim = el(
    "div",
    {
      class: "scrim",
      onMouseDown: (ev: MouseEvent) => {
        if (ev.target === scrim) actions.closePalette()
      },
    },
    sheet,
  )

  queueMicrotask(() => {
    input.focus()
    input.setSelectionRange(input.value.length, input.value.length)
  })

  return scrim
}
