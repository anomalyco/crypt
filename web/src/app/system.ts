import { useSyncExternalStore } from "react";

// System settings the app must honour. In the native shell these come from
// the OS; in a browser, from media queries.

interface System {
  dark: boolean;
  contrast: boolean;
}

const queries = typeof matchMedia === "function"
  ? { dark: matchMedia("(prefers-color-scheme: dark)"), contrast: matchMedia("(prefers-contrast: more)") }
  : null;

let snapshot: System = { dark: queries?.dark.matches ?? false, contrast: queries?.contrast.matches ?? false };
const listeners = new Set<() => void>();

function update() {
  snapshot = { dark: queries?.dark.matches ?? false, contrast: queries?.contrast.matches ?? false };
  for (const l of listeners) l();
}

queries?.dark.addEventListener("change", update);
queries?.contrast.addEventListener("change", update);

export function useSystem(): System {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => snapshot,
  );
}
