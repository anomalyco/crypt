import { useSyncExternalStore } from "react";
import type { Density } from "../model/views";

// Row heights per density and template (one, two, three lines), in px at the
// default 16 px text size. Larger text sizes scale every height by the same
// factor and snap to 2 px, so each step is still one fixed height.
export const rowHeights: Record<Density, [number, number, number]> = {
  compact: [32, 48, 64],
  default: [40, 56, 76],
  roomy: [48, 68, 88],
};

let rootPx = 16;
const listeners = new Set<() => void>();

function measure(): number {
  return parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
}

export function watchRootSize(probe: HTMLElement): () => void {
  rootPx = measure();
  const observer = new ResizeObserver(() => {
    const next = measure();
    if (next !== rootPx) {
      rootPx = next;
      for (const l of listeners) l();
    }
  });
  observer.observe(probe);
  return () => observer.disconnect();
}

export function useRootPx(): number {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => rootPx,
  );
}

export function scaledHeights(density: Density, px: number): [number, number, number] {
  const k = px / 16;
  const [a, b, c] = rowHeights[density];
  const snap = (h: number) => Math.round((h * k) / 2) * 2;
  return [snap(a), snap(b), snap(c)];
}
