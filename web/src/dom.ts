export type Child = Node | string | number | false | null | undefined

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attrs?: Record<string, unknown> | null,
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag)
  if (attrs) {
    for (const [k, v] of Object.entries(attrs)) {
      if (v === undefined || v === null || v === false) continue
      if (k === "class" || k === "className") {
        node.className = String(v)
      } else if (k === "style" && typeof v === "string") {
        node.setAttribute("style", v)
      } else if (k === "dataset" && typeof v === "object") {
        for (const [dk, dv] of Object.entries(v as Record<string, string>)) {
          if (dv !== undefined && dv !== null) node.dataset[dk] = dv
        }
      } else if (k.startsWith("on") && typeof v === "function") {
        node.addEventListener(k.slice(2).toLowerCase(), v as EventListener)
      } else if (k === "value" && "value" in node) {
        ;(node as HTMLInputElement).value = String(v)
      } else if (k === "checked" && "checked" in node) {
        ;(node as HTMLInputElement).checked = Boolean(v)
      } else if (k === "disabled" && "disabled" in node) {
        ;(node as HTMLButtonElement).disabled = Boolean(v)
      } else if (v === true) {
        node.setAttribute(k, "")
      } else {
        node.setAttribute(k, String(v))
      }
    }
  }
  for (const child of children) {
    if (child === null || child === undefined || child === false) continue
    if (typeof child === "string" || typeof child === "number") {
      node.appendChild(document.createTextNode(String(child)))
    } else {
      node.appendChild(child)
    }
  }
  return node
}

export function clear(node: Element): void {
  while (node.firstChild) node.removeChild(node.firstChild)
}

export const IS_MAC =
  typeof navigator !== "undefined" &&
  /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent)

export function keycaps(keys: string[], className = ""): HTMLElement {
  return el(
    "span",
    { class: `keycaps ${className}`.trim(), "aria-hidden": "true" },
    ...keys.map((k) => el("kbd", { class: "keycap" }, k)),
  )
}

export function modSymbol(): string {
  return IS_MAC ? "⌘" : "Ctrl"
}

export function shiftSymbol(): string {
  return IS_MAC ? "⇧" : "Shift"
}

export function enterSymbol(): string {
  return IS_MAC ? "↩" : "Enter"
}
