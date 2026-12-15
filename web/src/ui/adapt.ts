// Dark adaptation for sender HTML. The real pipeline runs in the core during
// sanitisation; this is the same idea in the front end so the slice can be
// judged in dark mode. Sender dark styles win; otherwise near-white
// backgrounds become the card surface and grey text maps to our text levels.
// Images are never touched.

const SURFACE = "#1a1c1f";
const SURFACE_ALT = "#26292d";
const BORDER = "#2d3135";
const TEXT = "#e9ebee";
const TEXT_2 = "#b2b8bf";
const TEXT_3 = "#9a9fa6";

type RGB = [number, number, number];

function parse(value: string): RGB | null {
  const v = value.trim().toLowerCase();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/.exec(v);
  if (hex) {
    const h = hex[1]!;
    const full = h.length === 3 ? h.split("").map((c) => c + c).join("") : h;
    return [parseInt(full.slice(0, 2), 16), parseInt(full.slice(2, 4), 16), parseInt(full.slice(4, 6), 16)];
  }
  const rgb = /^rgba?\(([^)]+)\)$/.exec(v);
  if (rgb) {
    const parts = rgb[1]!.split(/[\s,/]+/).filter(Boolean).map(Number);
    if (parts.length >= 3 && (parts[3] === undefined || parts[3] > 0.5)) return [parts[0]!, parts[1]!, parts[2]!];
  }
  if (v === "white") return [255, 255, 255];
  if (v === "black") return [0, 0, 0];
  return null;
}

function luminance([r, g, b]: RGB): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

const isGrey = ([r, g, b]: RGB) => Math.max(r, g, b) - Math.min(r, g, b) < 40;

function background(value: string): string | null {
  const c = parse(value);
  if (!c) return null;
  const l = luminance(c);
  if (l > 0.8) return SURFACE;
  if (l > 0.55) return SURFACE_ALT;
  return null;
}

function foreground(value: string): string | null {
  const c = parse(value);
  if (!c) return null;
  const l = luminance(c);
  if (isGrey(c)) {
    if (l < 0.04) return TEXT;
    if (l < 0.2) return TEXT_2;
    if (l < 0.35) return TEXT_3;
    return null;
  }
  if (l < 0.2) {
    const mix = c.map((x) => Math.round(x + (255 - x) * 0.55));
    return `rgb(${mix[0]}, ${mix[1]}, ${mix[2]})`;
  }
  return null;
}

function transform(html: string): string {
  if (/prefers-color-scheme\s*:\s*dark/i.test(html)) {
    return html.replace(/@media\s*\(\s*prefers-color-scheme\s*:\s*dark\s*\)/gi, "@media all");
  }
  const doc = new DOMParser().parseFromString(`<!doctype html><body>${html}`, "text/html");
  for (const el of doc.body.querySelectorAll<HTMLElement>("*")) {
    const attr = el.getAttribute("bgcolor");
    if (attr) {
      const mapped = background(attr);
      if (mapped) el.setAttribute("bgcolor", mapped);
    }
    const s = el.style;
    if (s.backgroundColor) {
      const mapped = background(s.backgroundColor);
      if (mapped) s.backgroundColor = mapped;
    }
    if (s.color) {
      const mapped = foreground(s.color);
      if (mapped) s.color = mapped;
    }
    for (const side of ["borderTopColor", "borderBottomColor", "borderLeftColor", "borderRightColor"] as const) {
      const v = s[side];
      if (!v) continue;
      const c = parse(v);
      if (c && luminance(c) > 0.55) s[side] = BORDER;
      else if (c && luminance(c) < 0.05) s[side] = TEXT_3;
    }
  }
  return doc.body.innerHTML;
}

const cache = new Map<string, string>();

export function adaptForDark(key: string, html: string): string {
  const hit = cache.get(key);
  if (hit !== undefined) return hit;
  const out = transform(html);
  cache.set(key, out);
  return out;
}

/** Mail whose outermost element paints its own background runs edge to edge. */
export function hasOwnBackground(html: string): boolean {
  return /^\s*(<style[\s\S]*?<\/style>\s*)?<(div|table|center|body)\b[^>]*(background|bgcolor)/i.test(html);
}
