import { el } from "../dom"
import { icon } from "../icons"
import { composeTitle, renderReaderActions } from "../views/band"
import { renderCompose } from "../views/compose"
import { renderList } from "../views/list"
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
import type { UiSkin } from "./types"

export const mailSkin: UiSkin = {
  id: "mail",
  name: "Wide",
  summary: "Sidebar, top search bar, and underline tabs",
  keywords: "layout ui skin gmail fastmail underline",
  preset: "splits",
  hasSidebar: true,
  hasSplitPane: false,
  hasFloatingDock: false,
  renderShell({ state, actions }) {
    const writable = canCompose(state)
    const isReading = state.screen === "reader" && state.reader !== null
    const isComposing = state.screen === "compose" && state.compose !== null

    const brand = el(
      "button",
      {
        class: "mail-brand",
        type: "button",
        title: "Inbox",
        onClick: () => actions.openScope("@inboxes", null),
      },
      el("img", { class: "mail-brand-icon", src: "./icon.png", alt: "", width: 22, height: 22 }),
      el("span", { class: "mail-brand-name" }, "Crypt"),
    )

    const barCompose = writable
      ? el(
          "button",
          {
            class: "key-btn is-primary is-sm mail-bar-compose",
            type: "button",
            title: "Compose (C)",
            "aria-label": "Compose",
            onClick: () => actions.startDraft("New"),
          },
          icon("compose", 14),
          el("span", { class: "mail-bar-compose-label" }, "Compose"),
        )
      : null

    const header = el(
      "header",
      { class: "mail-bar" },
      renderFoldersToggle(state, actions, "mail-menu-btn"),
      brand,
      el("div", { class: "mail-search-wrap" }, renderSearchTrigger("Search mail…", actions, "mail-search-btn")),
      el("div", { class: "mail-bar-right" }, barCompose, renderSettingsButton(state, actions)),
    )

    const sidebarHeader = writable
      ? el(
          "div",
          { class: "mail-sidebar-head" },
          el(
            "button",
            {
              class: "key-btn is-primary mail-compose-btn",
              type: "button",
              title: "New message (C)",
              onClick: () => actions.startDraft("New"),
            },
            icon("compose", 15),
            el("span", null, "Compose"),
          ),
        )
      : null

    const surface = el("div", { class: "mail-surface" })

    if (isReading) {
      const detailBar = el(
        "div",
        { class: "mail-detail-bar" },
        el(
          "button",
          {
            class: "band-back-btn",
            type: "button",
            onClick: () => actions.backFromReader(),
          },
          icon("chevronLeft", 16),
          el("span", null, state.reader!.backLabel),
        ),
        el("div", { class: "mail-detail-actions" }, ...renderReaderActions(state, actions, { showPos: true })),
      )
      surface.appendChild(detailBar)
      surface.appendChild(renderReader(state, actions))
    } else if (isComposing) {
      const detailBar = el(
        "div",
        { class: "mail-detail-bar" },
        el(
          "button",
          {
            class: "band-back-btn",
            type: "button",
            onClick: () => actions.closeCompose(),
          },
          icon("chevronLeft", 16),
          el("span", null, composeTitle(state.compose!.draft.mode)),
        ),
      )
      surface.appendChild(detailBar)
      surface.appendChild(renderCompose(state, actions))
    } else {
      if (state.searchQuery === null) {
        const tabs = state.view?.tabs ?? []
        const activeTabId = state.tab ?? state.view?.active_tab ?? tabs[0]?.id ?? null
        const left =
          tabs.length > 0
            ? el(
                "nav",
                { class: "mail-tabs", role: "tablist", "aria-label": "Inbox sections" },
                ...tabs.map((t) =>
                  el(
                    "button",
                    {
                      class: `mail-tab${t.id === activeTabId ? " is-active" : ""}`,
                      type: "button",
                      role: "tab",
                      "aria-selected": t.id === activeTabId ? "true" : "false",
                      onClick: () => actions.selectTab(t.id),
                    },
                    t.name,
                  ),
                ),
              )
            : el("span", { class: "mail-strip-title" }, activePlaceTitle(state))

        surface.appendChild(
          el(
            "div",
            { class: "mail-tabstrip" },
            left,
            el(
              "span",
              { class: "mail-unread", dataset: { statusSummary: "1" } },
              unreadSummary(state, window.innerWidth < 680),
            ),
          ),
        )
      }
      surface.appendChild(renderList(state, actions, { showDock: false, tag: "main" }))
    }

    const body = el(
      "div",
      { class: "mail-body" },
      renderSidebar(state, actions, { className: "mail-sidebar", header: sidebarHeader }),
      el("div", { class: "mail-main" }, surface),
    )

    return el("div", { class: "shell skin-mail" }, header, body)
  },
}