const SVG_NS = "http://www.w3.org/2000/svg"

export type IconName =
  | "settings"
  | "search"
  | "chevronLeft"
  | "chevronDown"
  | "check"
  | "trash"
  | "star"
  | "starFilled"
  | "mailUnread"
  | "mailOpen"
  | "paperclip"
  | "download"
  | "image"
  | "shield"
  | "copy"
  | "inbox"
  | "send"
  | "file"
  | "archive"
  | "spam"
  | "folder"
  | "tag"
  | "plus"
  | "refresh"
  | "logOut"
  | "reply"
  | "forward"
  | "close"
  | "menu"
  | "compose"

const PATHS: Record<IconName, Array<[string, Record<string, string>]>> = {
  settings: [
    ["circle", { cx: "12", cy: "12", r: "3" }],
    [
      "path",
      {
        d: "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z",
      },
    ],
  ],
  search: [
    ["circle", { cx: "11", cy: "11", r: "7" }],
    ["path", { d: "m20 20-3.8-3.8" }],
  ],
  chevronLeft: [["path", { d: "m15 18-6-6 6-6" }]],
  chevronDown: [["path", { d: "m6 9 6 6 6-6" }]],
  check: [["path", { d: "m5 13 4 4L19 7" }]],
  trash: [
    ["path", { d: "M3 6h18" }],
    ["path", { d: "M8 6V4a1 1 0 0 1 1-1h6a1 1 0 0 1 1 1v2" }],
    ["path", { d: "M6 6l1 14a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1l1-14" }],
    ["path", { d: "M10 11v6M14 11v6" }],
  ],
  star: [
    [
      "path",
      {
        d: "m12 3.2 2.7 5.47 6.04.88-4.37 4.26 1.03 6.01L12 16.98l-5.4 2.84 1.03-6.01-4.37-4.26 6.04-.88L12 3.2Z",
      },
    ],
  ],
  starFilled: [
    [
      "path",
      {
        d: "m12 3.2 2.7 5.47 6.04.88-4.37 4.26 1.03 6.01L12 16.98l-5.4 2.84 1.03-6.01-4.37-4.26 6.04-.88L12 3.2Z",
        fill: "currentColor",
      },
    ],
  ],
  mailUnread: [
    ["rect", { x: "3", y: "5", width: "18", height: "14", rx: "2" }],
    ["path", { d: "m3.5 6.5 8.5 6 8.5-6" }],
  ],
  mailOpen: [
    ["path", { d: "M3 10.2V18a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7.8a2 2 0 0 0-.9-1.66l-7-4.66a2 2 0 0 0-2.2 0l-7 4.66A2 2 0 0 0 3 10.2Z" }],
    ["path", { d: "m3.4 9.6 8.6 5.4 8.6-5.4" }],
  ],
  paperclip: [
    [
      "path",
      {
        d: "m21.44 11.05-9.19 9.19a5 5 0 0 1-7.07-7.07l9.2-9.19a3.5 3.5 0 0 1 4.95 4.95l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48",
      },
    ],
  ],
  download: [
    ["path", { d: "M12 4v11m0 0-4-4m4 4 4-4" }],
    ["path", { d: "M4 19h16" }],
  ],
  image: [
    ["rect", { x: "3", y: "4", width: "18", height: "16", rx: "2" }],
    ["circle", { cx: "8.5", cy: "9.5", r: "1.5" }],
    ["path", { d: "m21 16-5-5-6 6-2.5-2.5L3 19" }],
  ],
  shield: [
    ["path", { d: "M12 3 5 6v6c0 4.5 3 7.8 7 9 4-1.2 7-4.5 7-9V6l-7-3Z" }],
  ],
  copy: [
    ["rect", { x: "9", y: "9", width: "11", height: "11", rx: "2" }],
    ["path", { d: "M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1" }],
  ],
  inbox: [
    ["path", { d: "M4 13V6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v7" }],
    ["path", { d: "M4 13h4.5l1.5 2.5h4L15.5 13H20v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-5Z" }],
  ],
  send: [
    ["path", { d: "m21 3-9.5 9.5" }],
    ["path", { d: "m21 3-6.5 18-3-8.5L3 9.5 21 3Z" }],
  ],
  file: [
    ["path", { d: "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8l-5-5Z" }],
    ["path", { d: "M14 3v5h5" }],
  ],
  archive: [
    ["rect", { x: "3", y: "4", width: "18", height: "4", rx: "1" }],
    ["path", { d: "M5 8v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8" }],
    ["path", { d: "M10 12h4" }],
  ],
  spam: [
    ["path", { d: "M7.86 3h8.28L21 7.86v8.28L16.14 21H7.86L3 16.14V7.86L7.86 3Z" }],
    ["path", { d: "M12 8v4M12 16h.01" }],
  ],
  folder: [
    ["path", { d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z" }],
  ],
  tag: [
    ["path", { d: "M20 12.6 12.6 20a2 2 0 0 1-2.8 0L4 14.2V4h10.2l5.8 5.8a2 2 0 0 1 0 2.8Z" }],
    ["circle", { cx: "8.5", cy: "8.5", r: "1.2", fill: "currentColor" }],
  ],
  plus: [["path", { d: "M12 5v14M5 12h14" }]],
  refresh: [
    ["path", { d: "M20 11a8 8 0 0 0-14.5-4.5L3 9" }],
    ["path", { d: "M3 4v5h5" }],
    ["path", { d: "M4 13a8 8 0 0 0 14.5 4.5L21 15" }],
    ["path", { d: "M21 20v-5h-5" }],
  ],
  logOut: [
    ["path", { d: "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" }],
    ["path", { d: "m16 17 5-5-5-5M21 12H9" }],
  ],
  reply: [
    ["path", { d: "m9 14-5-5 5-5" }],
    ["path", { d: "M20 20v-7a4 4 0 0 0-4-4H4" }],
  ],
  forward: [
    ["path", { d: "m15 14 5-5-5-5" }],
    ["path", { d: "M4 20v-7a4 4 0 0 1 4-4h12" }],
  ],
  close: [["path", { d: "M18 6 6 18M6 6l12 12" }]],
  menu: [["path", { d: "M4 7h16M4 12h16M4 17h16" }]],
  compose: [
    ["path", { d: "M12 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6" }],
    ["path", { d: "M18.375 3.625a2.121 2.121 0 1 1 3 3L12 16l-4 1 1-4 9.375-9.375Z" }],
  ],
}

export function icon(name: IconName, size = 16, className = ""): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg")
  svg.setAttribute("viewBox", "0 0 24 24")
  svg.setAttribute("width", String(size))
  svg.setAttribute("height", String(size))
  svg.setAttribute("fill", "none")
  svg.setAttribute("stroke", "currentColor")
  svg.setAttribute("stroke-width", "1.6")
  svg.setAttribute("stroke-linecap", "round")
  svg.setAttribute("stroke-linejoin", "round")
  svg.setAttribute("aria-hidden", "true")
  if (className) svg.setAttribute("class", className)
  for (const [tag, attrs] of PATHS[name]) {
    const child = document.createElementNS(SVG_NS, tag)
    for (const [k, v] of Object.entries(attrs)) child.setAttribute(k, v)
    svg.appendChild(child)
  }
  return svg
}
