import type { Category } from "./types";

// A view spec is plain data: what the list holds, how it is sectioned, what a
// row shows and where the panes sit. Presets are instances of it, and the
// person's changes are stored as a small diff on top.

export type PresetId = "calm" | "triage" | "list" | "classic";
export type Density = "compact" | "default" | "roomy";
export type RowTemplate = 1 | 2 | 3;
/** "replace" is the reader shown in place of the list ("off" in settings). */
export type ReaderPosition = "right" | "bottom" | "replace";
export type ActionLabels = "beside" | "icons" | "below";

/** All fields are ANDed; an empty query matches everything. */
export interface Query {
  categories?: Category[];
  team?: boolean;
  invite?: boolean;
}

export interface SectionSpec {
  id: string;
  name: string;
  query: Query;
  /** "stack" collapses the section to one row that opens in place of the list. */
  as: "rows" | "stack";
  /** Consecutive sections with the same heading share one header. */
  heading?: string;
}

export interface ViewSpec {
  id: PresetId;
  name: string;
  /** "inbox": every account's inbox. "navigator": whatever the navigator selects. */
  scope: "inbox" | "navigator";
  presentation: "stacked" | "tabs" | "single";
  sections: SectionSpec[];
  groupBy: "none" | "date";
  order: "newest";
  /** A chronological "All" view one step away. */
  allView: boolean;
  row: { template: RowTemplate; density: Density };
  panes: { navigator: boolean; reader: ReaderPosition };
  variants: { actionLabels: ActionLabels };
  constraints: {
    readers: ReaderPosition[];
    navigator: "never" | "optional" | "always";
  };
}

export interface PresetChanges {
  density?: Density;
  reader?: ReaderPosition;
  navigator?: boolean;
}

const stacks: SectionSpec[] = [
  { id: "receipts", name: "Receipts", query: { categories: ["receipts"] }, as: "stack", heading: "Stacks" },
  { id: "deliveries", name: "Deliveries", query: { categories: ["deliveries"] }, as: "stack", heading: "Stacks" },
  { id: "newsletters", name: "Newsletters", query: { categories: ["newsletters"] }, as: "stack", heading: "Stacks" },
  { id: "notifications", name: "Notifications", query: { categories: ["notifications"] }, as: "stack", heading: "Stacks" },
  { id: "promotions", name: "Promotions", query: { categories: ["promotions"] }, as: "stack", heading: "Stacks" },
  { id: "social", name: "Social", query: { categories: ["social"] }, as: "stack", heading: "Stacks" },
];

export const presets: Record<PresetId, ViewSpec> = {
  calm: {
    id: "calm",
    name: "Calm",
    scope: "inbox",
    presentation: "stacked",
    sections: [
      {
        id: "attention",
        name: "Needs your attention",
        query: { categories: ["people"] },
        as: "rows",
        heading: "Needs your attention",
      },
      ...stacks,
    ],
    groupBy: "none",
    order: "newest",
    allView: true,
    row: { template: 2, density: "default" },
    panes: { navigator: false, reader: "replace" },
    variants: { actionLabels: "beside" },
    constraints: { readers: ["replace"], navigator: "never" },
  },
  triage: {
    id: "triage",
    name: "Triage",
    scope: "inbox",
    presentation: "tabs",
    sections: [
      { id: "important", name: "Important", query: { categories: ["people"], team: false, invite: false }, as: "rows" },
      { id: "team", name: "Team", query: { categories: ["people"], team: true, invite: false }, as: "rows" },
      { id: "calendar", name: "Calendar", query: { invite: true }, as: "rows" },
      { id: "updates", name: "Updates", query: { categories: ["notifications"] }, as: "rows" },
      { id: "receipts", name: "Receipts", query: { categories: ["receipts", "deliveries"] }, as: "rows" },
      { id: "news", name: "News", query: { categories: ["newsletters"] }, as: "rows" },
      { id: "other", name: "Other", query: {}, as: "rows" },
    ],
    groupBy: "none",
    order: "newest",
    allView: false,
    row: { template: 1, density: "compact" },
    panes: { navigator: false, reader: "replace" },
    variants: { actionLabels: "icons" },
    constraints: { readers: ["replace"], navigator: "never" },
  },
  list: {
    id: "list",
    name: "List",
    scope: "navigator",
    presentation: "single",
    sections: [],
    groupBy: "date",
    order: "newest",
    allView: false,
    row: { template: 3, density: "default" },
    panes: { navigator: false, reader: "right" },
    variants: { actionLabels: "beside" },
    constraints: { readers: ["right", "replace"], navigator: "optional" },
  },
  classic: {
    id: "classic",
    name: "Classic",
    scope: "navigator",
    presentation: "single",
    sections: [],
    groupBy: "none",
    order: "newest",
    allView: false,
    row: { template: 1, density: "compact" },
    panes: { navigator: true, reader: "right" },
    variants: { actionLabels: "below" },
    constraints: { readers: ["right", "bottom"], navigator: "always" },
  },
};

export const presetOrder: PresetId[] = ["calm", "triage", "list", "classic"];

export function resolveView(id: PresetId, changes: PresetChanges | undefined): ViewSpec {
  const base = presets[id];
  const c = changes ?? {};
  const reader = c.reader && base.constraints.readers.includes(c.reader) ? c.reader : base.panes.reader;
  const navigator =
    base.constraints.navigator === "never"
      ? false
      : base.constraints.navigator === "always"
        ? true
        : (c.navigator ?? base.panes.navigator);
  return {
    ...base,
    row: { ...base.row, density: c.density ?? base.row.density },
    panes: { navigator, reader },
  };
}

export function readerLabel(position: ReaderPosition): string {
  return position === "right" ? "Right" : position === "bottom" ? "Bottom" : "Off";
}
