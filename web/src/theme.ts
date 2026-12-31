import { isUiKind } from "./skins"
import type { AccentId, AppearanceMode, DensityId, Prefs, TextSizeId, ThemeId } from "./types"

export type WebPrefs = Prefs

const STORAGE_KEY = "crypt.web.prefs.v1"

export const DEFAULT_PREFS: Prefs = {
  mode: "system",
  theme: "opencode",
  accent: "blue",
  density: "default",
  textSize: 100,
  layout: "zen",
  showAccountLabels: false,
}

export const MODES: Array<{ id: AppearanceMode; name: string }> = [
  { id: "system", name: "System" },
  { id: "light", name: "Light" },
  { id: "dark", name: "Dark" },
]

export const THEMES: Array<{ id: ThemeId; name: string }> = [
  { id: "opencode", name: "OpenCode" },
  { id: "slate", name: "Slate" },
]

export const ACCENTS: Array<{ id: AccentId; name: string }> = [
  { id: "indigo", name: "Indigo" },
  { id: "blue", name: "Blue" },
  { id: "teal", name: "Teal" },
  { id: "green", name: "Green" },
  { id: "amber", name: "Amber" },
  { id: "vermilion", name: "Vermilion" },
  { id: "rose", name: "Rose" },
  { id: "violet", name: "Violet" },
  { id: "ink", name: "Ink" },
]

export const DENSITIES: Array<{ id: DensityId; name: string; rowH: number }> = [
  { id: "compact", name: "Compact", rowH: 32 },
  { id: "default", name: "Default", rowH: 36 },
  { id: "roomy", name: "Roomy", rowH: 42 },
]

export const TEXT_SIZES: TextSizeId[] = [90, 100, 110, 125]

interface Look {
  canvas: string
  tray: string
  trayEdge: string
  float: string
  floatEdge: string
  sheet: string
  sheetEdge: string
  scrim: string
  wellCanvas: string
  wellTray: string
  wellSheet: string
  wellEdge: string
  key: string
  keyEdge: string
  keyHover: string
  keyPress: string
  primary: string
  onPrimary: string
  lift: string
  reading: string
  sheetLift: string
  picked: string
  hair: string
  text: string
  body: string
  muted: string
  faint: string
  warn: string
  bad: string
}

// Exact opaque colors from client/tokens.blood and client/appearance.blood
const LOOKS: Record<ThemeId, { dark: Look; light: Look }> = {
  opencode: {
    dark: {
      canvas: "#090909",
      tray: "#161616",
      trayEdge: "#262626",
      float: "#202020",
      floatEdge: "#3d3d3d",
      sheet: "#252525",
      sheetEdge: "#414141",
      scrim: "rgba(0, 0, 0, 0.5)",
      wellCanvas: "#060606",
      wellTray: "#0e0e0e",
      wellSheet: "#181818",
      wellEdge: "#242424",
      key: "#2f2f2f",
      keyEdge: "#444444",
      keyHover: "#383838",
      keyPress: "#2a2a2a",
      primary: "#434343",
      onPrimary: "#f3f3f3",
      lift: "#303030",
      reading: "#3a3a3a",
      sheetLift: "#383838",
      picked: "#272727",
      hair: "#292929",
      text: "#f3f3f3",
      body: "#e8e8e8",
      muted: "#b7b7b7",
      faint: "#a4a4a4",
      warn: "#e0ae57",
      bad: "#fb9890",
    },
    light: {
      canvas: "#efefef",
      tray: "#fcfcfc",
      trayEdge: "#e6e6e6",
      float: "#ffffff",
      floatEdge: "#e2e2e2",
      sheet: "#ffffff",
      sheetEdge: "#e2e2e2",
      scrim: "rgba(22, 22, 22, 0.16)",
      wellCanvas: "#e3e3e3",
      wellTray: "#f0f0f0",
      wellSheet: "#f3f3f3",
      wellEdge: "#dcdcdc",
      key: "#ffffff",
      keyEdge: "#dedede",
      keyHover: "#f6f6f6",
      keyPress: "#e9e9e9",
      primary: "#161616",
      onPrimary: "#fcfcfc",
      lift: "#e2e2e2",
      reading: "#d8d8d8",
      sheetLift: "#e9e9e9",
      picked: "#eaeaea",
      hair: "#e8e8e8",
      text: "#161616",
      body: "#161616",
      muted: "#5b5b5b",
      faint: "#626262",
      warn: "#7e4f04",
      bad: "#b3261e",
    },
  },
  slate: {
    dark: {
      canvas: "#18191c",
      tray: "#27292d",
      trayEdge: "#36383c",
      float: "#33353b",
      floatEdge: "#4d5054",
      sheet: "#383c42",
      sheetEdge: "#52555b",
      scrim: "rgba(0, 0, 0, 0.5)",
      wellCanvas: "#0f1012",
      wellTray: "#191a1d",
      wellSheet: "#24262a",
      wellEdge: "#2e2f31",
      key: "#3e4044",
      keyEdge: "#515357",
      keyHover: "#46484c",
      keyPress: "#37393d",
      primary: "#484a4f",
      onPrimary: "#eef0f4",
      lift: "#3f4044",
      reading: "#484a4d",
      sheetLift: "#494d52",
      picked: "#37393d",
      hair: "#383a3e",
      text: "#eef0f4",
      body: "#e4e6ea",
      muted: "#ccced2",
      faint: "#bfc1c5",
      warn: "#e0ae57",
      bad: "#fb9890",
    },
    light: {
      canvas: "#eceff3",
      tray: "#fbfcfe",
      trayEdge: "#e6e7e9",
      float: "#ffffff",
      floatEdge: "#e3e4e5",
      sheet: "#ffffff",
      sheetEdge: "#e3e4e5",
      scrim: "rgba(22, 22, 22, 0.16)",
      wellCanvas: "#e2e5e9",
      wellTray: "#f0f1f3",
      wellSheet: "#f3f4f4",
      wellEdge: "#dcdee0",
      key: "#ffffff",
      keyEdge: "#dfe0e1",
      keyHover: "#f6f6f7",
      keyPress: "#eaeaeb",
      primary: "#1e1f22",
      onPrimary: "#fbfcfe",
      lift: "#e2e4e6",
      reading: "#d9dbdd",
      sheetLift: "#eaeaeb",
      picked: "#eaeced",
      hair: "#e8e9eb",
      text: "#1e1f22",
      body: "#202225",
      muted: "#56585b",
      faint: "#606265",
      warn: "#7e4f04",
      bad: "#b3261e",
    },
  },
}

const ACCENT_HEX: Record<ThemeId, { dark: Record<AccentId, string>; light: Record<AccentId, string> }> = {
  opencode: {
    dark: {
      indigo: "#8aa8f7",
      blue: "#a2bcff",
      teal: "#5cc9c5",
      green: "#6ccd83",
      amber: "#f8b656",
      vermilion: "#fb864d",
      rose: "#f786a2",
      violet: "#bf97f7",
      ink: "#dddee1",
    },
    light: {
      indigo: "#3f5bb8",
      blue: "#2f5ae8",
      teal: "#006d6f",
      green: "#117034",
      amber: "#905100",
      vermilion: "#ba3800",
      rose: "#b52754",
      violet: "#7946b5",
      ink: "#2a2a2d",
    },
  },
  slate: {
    dark: {
      indigo: "#99b7ff",
      blue: "#7ac8f5",
      teal: "#6dd9d5",
      green: "#7cdd93",
      amber: "#ffc667",
      vermilion: "#ff965d",
      rose: "#ff95b2",
      violet: "#cfa7ff",
      ink: "#e4e4e7",
    },
    light: {
      indigo: "#3f5bb8",
      blue: "#036ca4",
      teal: "#006d6f",
      green: "#117034",
      amber: "#905100",
      vermilion: "#ba3800",
      rose: "#b52754",
      violet: "#7946b5",
      ink: "#2a2a2d",
    },
  },
}

export function accentHex(theme: ThemeId, accent: AccentId, dark: boolean): string {
  return ACCENT_HEX[theme][dark ? "dark" : "light"][accent]
}

export function resolveDark(mode: AppearanceMode): boolean {
  if (mode === "dark") return true
  if (mode === "light") return false
  return typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches
}

export function loadPrefs(): Prefs {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return { ...DEFAULT_PREFS }
    const p = JSON.parse(raw) as Partial<Prefs>
    const mode = MODES.some((m) => m.id === p.mode) ? p.mode! : DEFAULT_PREFS.mode
    const theme = THEMES.some((t) => t.id === p.theme) ? p.theme! : DEFAULT_PREFS.theme
    const accent = ACCENTS.some((a) => a.id === p.accent) ? p.accent! : DEFAULT_PREFS.accent
    const density = DENSITIES.some((d) => d.id === p.density) ? p.density! : DEFAULT_PREFS.density
    const textSize = TEXT_SIZES.includes(p.textSize as TextSizeId)
      ? (p.textSize as TextSizeId)
      : DEFAULT_PREFS.textSize
    const layout = isUiKind(p.layout) ? p.layout : DEFAULT_PREFS.layout
    const showAccountLabels = p.showAccountLabels === true
    return { mode, theme, accent, density, textSize, layout, showAccountLabels }
  } catch {
    return { ...DEFAULT_PREFS }
  }
}

export function savePrefs(prefs: Prefs): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs))
  } catch {
    // Ignore storage quota / private mode failures
  }
}

export function isDefaultPrefs(p: Prefs): boolean {
  return (
    p.mode === DEFAULT_PREFS.mode &&
    p.theme === DEFAULT_PREFS.theme &&
    p.accent === DEFAULT_PREFS.accent &&
    p.density === DEFAULT_PREFS.density &&
    p.textSize === DEFAULT_PREFS.textSize
  )
}

export function applyPrefs(prefs: Prefs): void {
  const dark = resolveDark(prefs.mode)
  const look = LOOKS[prefs.theme][dark ? "dark" : "light"]
  const accent = accentHex(prefs.theme, prefs.accent, dark)
  const rowH = DENSITIES.find((d) => d.id === prefs.density)?.rowH ?? 36
  const root = document.documentElement

  root.style.colorScheme = dark ? "dark" : "light"
  root.style.setProperty("--canvas", look.canvas)
  root.style.setProperty("--tray", look.tray)
  root.style.setProperty("--tray-edge", look.trayEdge)
  root.style.setProperty("--float", look.float)
  root.style.setProperty("--float-edge", look.floatEdge)
  root.style.setProperty("--sheet", look.sheet)
  root.style.setProperty("--sheet-edge", look.sheetEdge)
  root.style.setProperty("--scrim", look.scrim)
  root.style.setProperty("--well-canvas", look.wellCanvas)
  root.style.setProperty("--well-tray", look.wellTray)
  root.style.setProperty("--well-sheet", look.wellSheet)
  root.style.setProperty("--well-edge", look.wellEdge)
  root.style.setProperty("--key", look.key)
  root.style.setProperty("--key-edge", look.keyEdge)
  root.style.setProperty("--key-hover", look.keyHover)
  root.style.setProperty("--key-press", look.keyPress)
  root.style.setProperty("--primary", look.primary)
  root.style.setProperty("--on-primary", look.onPrimary)
  root.style.setProperty("--lift", look.lift)
  root.style.setProperty("--reading", look.reading)
  root.style.setProperty("--sheet-lift", look.sheetLift)
  root.style.setProperty("--picked", look.picked)
  root.style.setProperty("--hair", look.hair)
  root.style.setProperty("--text", look.text)
  root.style.setProperty("--body", look.body)
  root.style.setProperty("--muted", look.muted)
  root.style.setProperty("--faint", look.faint)
  root.style.setProperty("--accent", accent)
  root.style.setProperty("--warn", look.warn)
  root.style.setProperty("--bad", look.bad)
  root.style.setProperty("--row-h", `${rowH}px`)
  root.style.setProperty("--scale", String(prefs.textSize / 100))
  root.dataset.theme = prefs.theme
  root.dataset.mode = dark ? "dark" : "light"
  root.dataset.skin = prefs.layout
}
