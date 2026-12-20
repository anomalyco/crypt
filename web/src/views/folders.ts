import type { Actions } from "../actions"
import { el } from "../dom"
import { fmtCount } from "../format"
import { icon, type IconName } from "../icons"
import type { AppState, MailboxEntry } from "../types"

function roleIcon(role: string): IconName {
  switch (role) {
    case "inbox":
      return "inbox"
    case "flagged":
      return "star"
    case "drafts":
      return "file"
    case "sent":
      return "send"
    case "all":
    case "archive":
      return "archive"
    case "junk":
      return "spam"
    case "trash":
      return "trash"
    default:
      return "tag"
  }
}

function boxRow(
  box: MailboxEntry,
  label: string,
  count: number,
  active: boolean,
  iconName: IconName,
  actions: Actions,
): HTMLElement {
  return el(
    "button",
    {
      class: `folders-row${active ? " is-active" : ""}`,
      type: "button",
      onClick: () => {
        actions.closeFolders()
        actions.openScope(box.id, null)
      },
    },
    icon(iconName, 15),
    el("span", { class: "folders-row-name" }, label),
    count > 0 ? el("span", { class: "folders-row-count" }, fmtCount(count)) : null,
  )
}

export function populateFolderNav(container: HTMLElement, state: AppState, actions: Actions): void {
  const dir = state.dir
  if (dir) {
    const many = dir.accounts.length > 1
    const unified = dir.unified.filter((b) => !b.hidden)
    for (const b of unified) {
      const label = many && b.role === "inbox" ? "All inboxes" : b.name
      const count =
        b.role === "inbox"
          ? b.count.unread
          : b.role === "drafts"
            ? Math.max(b.count.total, state.draftRows.length)
            : 0
      container.appendChild(boxRow(b, label, count, state.scope === b.id, roleIcon(b.role), actions))
    }

    // Per-account archive boxes if no unified archive exists
    const archives = dir.boxes.filter((b) => b.role === "archive" && !b.hidden)
    if (archives.length > 0 && !unified.some((u) => u.role === "archive")) {
      for (const a of archives) {
        const acct = dir.accounts.find((x) => x.info.id === a.account)
        const label = many && acct ? `Archive · ${acct.info.name || acct.info.address}` : "Archive"
        container.appendChild(boxRow(a, label, 0, state.scope === a.id, "archive", actions))
      }
    }

    if (many) {
      container.appendChild(el("div", { class: "folders-section" }, "Accounts"))
      for (const acct of dir.accounts) {
        const inbox = dir.boxes.find((b) => b.account === acct.info.id && b.role === "inbox")
        if (!inbox) continue
        const label = acct.info.name || acct.info.address
        container.appendChild(boxRow(inbox, label, inbox.count.unread, state.scope === inbox.id, "inbox", actions))
      }
    }

    const customs = dir.boxes.filter((b) => b.role === "custom" && !b.hidden)
    if (customs.length > 0) {
      const allFolders = dir.accounts.length > 0 && dir.accounts.every((a) => a.info.filing === "folders")
      container.appendChild(el("div", { class: "folders-section" }, allFolders ? "Folders" : "Labels"))
      for (const c of customs) {
        const acct = dir.accounts.find((a) => a.info.id === c.account)
        const ic: IconName = acct?.info.filing === "folders" ? "folder" : "tag"
        container.appendChild(boxRow(c, c.name, c.count.unread, state.scope === c.id, ic, actions))
      }
    }
  }
}

export function renderFolders(state: AppState, actions: Actions): HTMLElement {
  const pop = el("nav", { class: "folders-pop", "aria-label": "Mailboxes" })
  populateFolderNav(pop, state, actions)

  const scrim = el(
    "div",
    {
      class: "scrim is-clear",
      onMouseDown: (ev: MouseEvent) => {
        if (ev.target === scrim) actions.closeFolders()
      },
    },
    pop,
  )
  return scrim
}
