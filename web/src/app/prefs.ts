import { presetOrder, presets, type Density, type PresetChanges, type PresetId, type ReaderPosition } from "../model/views";

export type Appearance = "system" | "light" | "dark";

/** Stored as the preset id plus the person's changes, per preset. */
export interface Prefs {
  version: 1;
  preset: PresetId;
  changes: Partial<Record<PresetId, PresetChanges>>;
  appearance: Appearance;
  /** Senders whose HTML mail is always shown in its original colours. */
  original: string[];
}

const KEY = "inbox.prefs";

export const defaultPrefs: Prefs = { version: 1, preset: "calm", changes: {}, appearance: "system", original: [] };

const densities: Density[] = ["compact", "default", "roomy"];
const readers: ReaderPosition[] = ["right", "bottom", "replace"];

function cleanChanges(raw: unknown): PresetChanges {
  const out: PresetChanges = {};
  if (!raw || typeof raw !== "object") return out;
  const r = raw as Record<string, unknown>;
  if (densities.includes(r.density as Density)) out.density = r.density as Density;
  if (readers.includes(r.reader as ReaderPosition)) out.reader = r.reader as ReaderPosition;
  if (typeof r.navigator === "boolean") out.navigator = r.navigator;
  return out;
}

export function loadPrefs(): Prefs {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "null") as Record<string, unknown> | null;
    if (!raw || raw.version !== 1) return defaultPrefs;
    const preset = presetOrder.includes(raw.preset as PresetId) ? (raw.preset as PresetId) : "calm";
    const changes: Prefs["changes"] = {};
    const rawChanges = (raw.changes ?? {}) as Record<string, unknown>;
    for (const id of presetOrder) {
      const c = cleanChanges(rawChanges[id]);
      if (Object.keys(c).length) changes[id] = c;
    }
    const appearance = ["system", "light", "dark"].includes(raw.appearance as string) ? (raw.appearance as Appearance) : "system";
    const original = Array.isArray(raw.original) ? raw.original.filter((s): s is string => typeof s === "string") : [];
    return { version: 1, preset, changes, appearance, original };
  } catch {
    return defaultPrefs;
  }
}

export function savePrefs(prefs: Prefs): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch {
    // Storage can be full or blocked; the choice still applies for this session.
  }
}

/** Sets one change, dropping it when it matches the preset so the diff stays minimal. */
export function withChange<K extends keyof PresetChanges>(prefs: Prefs, key: K, value: PresetChanges[K]): Prefs {
  const preset = presets[prefs.preset];
  const current = { ...prefs.changes[prefs.preset] };
  const base: PresetChanges = { density: preset.row.density, reader: preset.panes.reader, navigator: preset.panes.navigator };
  if (base[key] === value) delete current[key];
  else current[key] = value;
  const changes = { ...prefs.changes };
  if (Object.keys(current).length) changes[prefs.preset] = current;
  else delete changes[prefs.preset];
  return { ...prefs, changes };
}
