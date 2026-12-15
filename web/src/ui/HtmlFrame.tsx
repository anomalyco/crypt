import { useEffect, useMemo, useRef, useState } from "react";
import { adaptForDark, hasOwnBackground } from "./adapt";

// Sender HTML in a sandboxed frame: no scripts (no allow-scripts), remote
// content blocked by a CSP, links open outside. allow-same-origin without
// allow-scripts only lets the app measure the frame's height.

const CSP = "default-src 'none'; img-src data:; style-src 'unsafe-inline'; font-src data:";
const heights = new Map<string, number>();

export type FrameMode = "light" | "adapted" | "original";

function documentFor(html: string, mode: FrameMode, edge: boolean): string {
  const dark = mode === "adapted";
  const base = `
html,body{margin:0;padding:0}
html{background:${mode === "original" ? "#ffffff" : "transparent"};color-scheme:${dark ? "dark" : "light"}}
body{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;font-size:15px;line-height:1.5;color:${dark ? "#e9ebee" : "#191d23"};overflow-wrap:anywhere;-webkit-font-smoothing:antialiased}
#frame-root{display:flow-root;${edge ? "" : "padding:0 16px 16px"}}
img{max-width:100%;height:auto}
a{color:${dark ? "#619eea" : "#1a68bf"}}
table{border-collapse:collapse}`;
  return `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${CSP}"><meta name="color-scheme" content="${dark ? "dark" : "light"}"><meta name="referrer" content="no-referrer"><base target="_blank"><style>${base}</style></head><body><div id="frame-root">${html}</div></body></html>`;
}

export function HtmlFrame({ id, html, mode, title }: { id: string; html: string; mode: FrameMode; title: string }) {
  const ref = useRef<HTMLIFrameElement>(null);
  const key = `${id}|${mode}`;
  const [height, setHeight] = useState(() => heights.get(key) ?? 0);
  const edge = hasOwnBackground(html);
  const doc = useMemo(() => {
    // Sender dark styles apply only when we are showing the adapted dark body.
    const body = mode === "adapted" ? adaptForDark(id, html) : html.replace(/@media\s*\(\s*prefers-color-scheme\s*:\s*dark\s*\)/gi, "@media not all");
    return documentFor(body, mode, edge);
  }, [id, html, mode, edge]);

  useEffect(() => {
    const frame = ref.current;
    if (!frame) return;
    let observer: ResizeObserver | null = null;
    const measure = () => {
      const d = frame.contentDocument;
      const root = d?.getElementById("frame-root");
      if (!d || !root) return;
      root.style.zoom = "";
      const available = frame.clientWidth;
      if (root.scrollWidth > available + 1) root.style.zoom = String(available / root.scrollWidth);
      const h = Math.ceil(root.getBoundingClientRect().height);
      heights.set(key, h);
      setHeight(h);
    };
    const onLoad = () => {
      measure();
      const root = frame.contentDocument?.getElementById("frame-root");
      observer?.disconnect();
      observer = new ResizeObserver(measure);
      if (root) observer.observe(root);
      observer.observe(frame);
    };
    frame.addEventListener("load", onLoad);
    if (frame.contentDocument?.readyState === "complete" && frame.contentDocument.getElementById("frame-root")) onLoad();
    return () => {
      frame.removeEventListener("load", onLoad);
      observer?.disconnect();
    };
  }, [doc, key]);

  return (
    <iframe
      ref={ref}
      className={`msg-frame${mode === "original" ? " is-original" : ""}`}
      title={title}
      sandbox="allow-same-origin allow-popups allow-popups-to-escape-sandbox"
      referrerPolicy="no-referrer"
      srcDoc={doc}
      style={{ height }}
    />
  );
}
