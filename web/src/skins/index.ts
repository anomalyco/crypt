import { classicSkin } from "./classic"
import { mailSkin } from "./mail"
import type { UiKind, UiSkin } from "./types"
import { zenSkin } from "./zen"

export type { ShellRenderCtx, UiKind, UiSkin, ViewPreset } from "./types"

export const UI_SKINS: readonly UiSkin[] = [zenSkin, classicSkin, mailSkin]

export function isUiKind(value: unknown): value is UiKind {
  return typeof value === "string" && UI_SKINS.some((skin) => skin.id === value)
}

export function getSkin(id: UiKind): UiSkin {
  return UI_SKINS.find((skin) => skin.id === id) ?? zenSkin
}