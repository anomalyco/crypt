import type { Actions } from "../actions"
import { el } from "../dom"
import { icon } from "../icons"
import { composeTitle, renderReaderActions } from "../views/band"
import { renderCompose } from "../views/compose"
import { draftCursorId, renderList, threadCursorId } from "../views/list"
import { renderReader } from "../views/reader"
import {
  activePlaceTitle,
  canCompose,
  renderFoldersToggle,
  renderSearchTrigger,
  renderSettingsButton,
  renderSidebar,
  unreadSummary,
} from "./shared"
import type { AppState } from "../types"
import type { UiSkin } from "./types"

function renderCompactTabs(
  state: AppState,
  actions: Actions,
  className: string,
): HTMLElement | null {
  if (state.searchQuery !== null) return null
  const tabs = state.view?.tabs ?? []
  if (tabs.length === 0) return null
  const activeTabId = state.tab ?? state.view?.active_tab ?? tabs[0]?.id ?? null
  return el(
    "nav",
    { class: `classic-tabs ${className}`.trim(), role: "tablist", "aria-label": "Inbox sections" },
    ...tabs.map((t) =>
      el(
        "button",
        {
          class: `classic-tab${t.id === activeTabId ? " is-active" : ""}`,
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

export const classicSkin: UiSkin = {
  id: "classic",
  name: "Classic",
  summary: "Three panes: folders, list, and reading pane",
  keywords: "layout ui skin three pane split apple outlook",
  preset: "splits",
  hasSidebar: true,
  hasSplitPane: true,
  hasFloatingDock: false,
  renderShell({ state, actions }) {
    const isReading = state.screen === "reader" && state.reader !== null
    const isComposing = state.screen === "compose" && state.compose !== null
    const isDetail = isReading || isComposing
    const isSearch = state.searchQuery !== null

    const backLabel = isReading
      ? state.reader!.backLabel
      : isComposing
        ? composeTitle(state.compose!.draft.mode)
        : "Back"
    const mobileBack = el(
      "button",
      {
        class: "band-back-btn classic-mobile-back",
        type: "button",
        onClick: () => {
          if (isReading) actions.backFromReader()
          else if (isComposing) actions.closeCompose()
          else if (isSearch) actions.exitSearch()
        },
      },
      icon("chevronLeft", 16),
      el("span", null, backLabel),
    )

    const place = el(
      "div",
      { class: "classic-place" },
      el("span", { class: "classic-title" }, activePlaceTitle(state)),
      el(
        "span",
        { class: "classic-unread", dataset: { statusSummary: "1" } },
        unreadSummary(state, window.innerWidth < 1120),
      ),
    )

    const desktopTabs = renderCompactTabs(state, actions, "")
    const mobileTabs = renderCompactTabs(state, actions, "is-compact")

    const newBtn = canCompose(state)
      ? el(
          "button",
          {
            class: "key-btn is-sm classic-new-btn",
            type: "button",
            title: "New message (C)",
            "aria-label": "New message",
            onClick: () => actions.startDraft("New"),
          },
          icon("compose", 14),
          el("span", { class: "classic-new-label" }, "New"),
        )
      : null

    const tools = el(
      "div",
      { class: "classic-bar-tools" },
      renderSearchTrigger("Search", actions, "classic-search-btn"),
      newBtn,
    )

    const mobileReaderActs = isReading
      ? el(
          "div",
          { class: "classic-mobile-acts" },
          ...renderReaderActions(state, actions, { showPos: false }),
        )
      : null

    const toolbar = el(
      "header",
      { class: "classic-bar" },
      el(
        "div",
        { class: "classic-bar-left" },
        renderFoldersToggle(state, actions, "classic-menu-btn"),
        mobileBack,
        place,
      ),
      el("div", { class: "classic-bar-center" }, desktopTabs),
      el(
        "div",
        { class: "classic-bar-right" },
        mobileReaderActs,
        tools,
        renderSettingsButton(state, actions),
      ),
    )

    const activeKey = isReading
      ? threadCursorId(state.reader!.key)
      : isComposing
        ? draftCursorId(state.compose!.draft.id)
        : null

    const listCol = el(
      "section",
      { class: "classic-list-col", "aria-label": "Message list" },
      mobileTabs ? el("div", { class: "classic-subtabs" }, mobileTabs) : null,
      renderList(state, actions, { showDock: false, activeKey, tag: "div" }),
    )

    let readingBody: HTMLElement
    if (isReading) {
      const paneBar = el(
        "div",
        { class: "classic-pane-bar" },
        el("div", { class: "classic-pane-actions" }, ...renderReaderActions(state, actions, { showPos: true })),
        el(
          "button",
          {
            class: "icon-btn",
            type: "button",
            title: "Close message (Esc)",
            "aria-label": "Close message",
            onClick: () => actions.backFromReader(),
          },
          icon("close", 16),
        ),
      )
      readingBody = el("div", { class: "classic-reading" }, paneBar, renderReader(state, actions))
    } else if (isComposing) {
      const paneBar = el(
        "div",
        { class: "classic-pane-bar" },
        el("span", { class: "classic-pane-title" }, composeTitle(state.compose!.draft.mode)),
        el(
          "button",
          {
            class: "icon-btn",
            type: "button",
            title: "Close draft (Esc)",
            "aria-label": "Close draft",
            onClick: () => actions.closeCompose(),
          },
          icon("close", 16),
        ),
      )
      readingBody = el("div", { class: "classic-reading" }, paneBar, renderCompose(state, actions))
    } else {
      readingBody = el(
        "div",
        { class: "classic-reading" },
        el(
          "main",
          { class: "tray" },
          el(
            "div",
            { class: "empty-state" },
            el("p", { class: "empty-sub" }, "Select a message to read"),
          ),
        ),
      )
    }

    const body = el(
      "div",
      { class: "classic-body" },
      renderSidebar(state, actions, { className: "classic-sidebar" }),
      listCol,
      readingBody,
    )

    const cls = [
      "shell",
      "skin-classic",
      isDetail ? "is-detail" : "",
      isSearch ? "is-search" : "",
    ]
      .filter(Boolean)
      .join(" ")

    return el("div", { class: cls }, toolbar, body)
  },
}