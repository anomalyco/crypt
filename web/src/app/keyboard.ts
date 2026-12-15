import { buildCommands } from "./commands";
import { getState, setOverlay } from "./store";

export function normalise(e: KeyboardEvent): string {
  const key = e.key.toLowerCase();
  const mod = e.metaKey || e.ctrlKey;
  const letter = key.length === 1 && key >= "a" && key <= "z";
  return `${mod ? "mod+" : ""}${e.shiftKey && (letter || key.length > 1) ? "shift+" : ""}${key}`;
}

function inReader(el: Element | null): boolean {
  return !!el?.closest(".pane-reader");
}

export function installKeyboard(): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || e.isComposing) return;
    const s = getState();
    const combo = normalise(e);
    if (combo === "mod+k") {
      e.preventDefault();
      setOverlay(s.overlay === "command" ? "none" : "command");
      return;
    }
    if (s.overlay === "command") return;
    const active = document.activeElement;
    if (s.overlay === "settings") {
      if (combo === "escape") {
        e.preventDefault();
        setOverlay("none");
        return;
      }
      if (active?.closest(".settings")) return;
    }
    const target = e.target as HTMLElement | null;
    if (target?.closest("input, textarea, select, [contenteditable='true']")) return;
    if (e.altKey) return;
    if ((combo === "enter" || combo === " ") && target?.closest("button, a")) return;
    // Arrows scroll the conversation when it has focus; J and K always move.
    if ((combo === "arrowup" || combo === "arrowdown") && inReader(active)) return;
    if ((combo === "arrowleft" || combo === "arrowright") && target?.closest("[role='tablist']")) return;
    if (combo === "/") {
      e.preventDefault();
      setOverlay("command");
      return;
    }
    const command = buildCommands(s, inReader(active)).find((c) => c.hotkeys?.includes(combo));
    if (!command) return;
    e.preventDefault();
    command.run();
  };
  window.addEventListener("keydown", onKey);
  return () => window.removeEventListener("keydown", onKey);
}
