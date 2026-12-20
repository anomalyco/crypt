import { el } from "../dom"
import { renderBand } from "../views/band"
import { renderCompose } from "../views/compose"
import { renderList } from "../views/list"
import { renderReader } from "../views/reader"
import type { UiSkin } from "./types"

export const zenSkin: UiSkin = {
  id: "zen",
  name: "Crypt",
  summary: "Full-width list, centered tabs, floating bar",
  keywords: "layout ui skin default minimal zen floating",
  preset: "splits",
  hasSidebar: false,
  hasSplitPane: false,
  hasFloatingDock: true,
  renderShell({ state, actions }) {
    const shell = el("div", { class: "shell skin-zen" }, renderBand(state, actions))
    if (state.screen === "list") {
      shell.appendChild(renderList(state, actions))
    } else if (state.screen === "reader" && state.reader) {
      shell.appendChild(renderReader(state, actions))
    } else if (state.screen === "compose" && state.compose) {
      shell.appendChild(renderCompose(state, actions))
    }
    return shell
  },
}