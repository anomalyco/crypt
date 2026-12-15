/** System label catalog, mirroring live Gmail `labels.list` output. */

import type { Label } from "../../generated/types";

interface SystemLabelSpec {
  id: string;
  hidden?: boolean; // messageListVisibility: "hide" + labelListVisibility: "labelHide"
}

const SYSTEM_LABEL_SPECS: SystemLabelSpec[] = [
  { id: "CHAT", hidden: true },
  { id: "SENT" },
  { id: "INBOX" },
  { id: "IMPORTANT", hidden: true },
  { id: "TRASH", hidden: true },
  { id: "DRAFT" },
  { id: "SPAM", hidden: true },
  { id: "CATEGORY_FORUMS", hidden: true },
  { id: "CATEGORY_UPDATES", hidden: true },
  { id: "CATEGORY_PERSONAL", hidden: true },
  { id: "CATEGORY_PROMOTIONS", hidden: true },
  { id: "CATEGORY_SOCIAL", hidden: true },
  { id: "STARRED", hidden: true },
  { id: "UNREAD", hidden: true },
];

export const SYSTEM_LABEL_IDS = new Set(SYSTEM_LABEL_SPECS.map((s) => s.id));

/** Labels that cannot be added/removed via messages.modify (Gmail rejects them). */
export const IMMUTABLE_LABEL_IDS = new Set(["SENT", "DRAFT", "CHAT"]);

/** Labels valid on messages but not modifiable on threads. */
export function systemLabels(): Label[] {
  return SYSTEM_LABEL_SPECS.map((s) => ({
    id: s.id,
    name: s.id,
    ...(s.hidden
      ? { messageListVisibility: "hide" as const, labelListVisibility: "labelHide" as const }
      : {}),
    type: "system" as const,
  }));
}

export function isSystemLabelId(id: string): boolean {
  return SYSTEM_LABEL_IDS.has(id);
}
