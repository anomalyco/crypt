import type { Actions } from "../actions"
import type { AppState } from "../types"

export type UiKind = "zen" | "classic" | "mail"

export type ViewPreset = "splits" | "column" | "editorial" | "runway" | "shelf"

export interface ShellRenderCtx {
  state: AppState
  actions: Actions
}

export interface UiSkin {
  id: UiKind
  name: string
  summary: string
  keywords: string
  preset: ViewPreset
  hasSidebar: boolean
  hasSplitPane: boolean
  hasFloatingDock: boolean
  renderShell(ctx: ShellRenderCtx): HTMLElement
}