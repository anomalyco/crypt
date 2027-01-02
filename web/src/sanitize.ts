import { icon } from "./icons"

export interface SanitizeOptions {
  allowRemoteImages?: boolean
  inlineImageUrl?: (cid: string) => string | null
}

export interface SanitizeResult {
  fragment: DocumentFragment
  blockedImages: number
  remoteImagesShown: number
  trackersRemoved: number
}

const ALLOWED_TAGS = new Set([
  "p", "div", "span", "br", "hr",
  "h1", "h2", "h3", "h4", "h5", "h6",
  "strong", "b", "em", "i", "u", "s", "del", "ins",
  "sub", "sup", "small", "mark", "code", "pre", "blockquote",
  "ul", "ol", "li", "dl", "dt", "dd",
  "a", "img",
  "table", "thead", "tbody", "tfoot", "tr", "th", "td", "caption",
  "figure", "figcaption", "abbr", "cite", "q", "address", "center",
])

const DROP_SUBTREE = new Set([
  "script", "style", "noscript", "iframe", "frame", "frameset",
  "object", "embed", "applet", "form", "input", "button", "select",
  "textarea", "svg", "math", "link", "meta", "base", "title", "head",
  "template", "audio", "video", "source", "canvas", "map", "area",
])

const SAFE_DATA_IMAGE = /^data:image\/(png|jpe?g|gif|webp);base64,[a-z0-9+/=\s]+$/i

const TRACKER_URL =
  /(\/open(?:\b|[.?/])|\/track(?:ing|er|s)?(?:\b|[.?/])|\/pixel(?:\b|[.?/])|\/beacon(?:\b|[.?/])|[/_-](?:o|t|p|spacer|blank|pixel|1x1)\.gif|sendgrid\.net\/wf\/open|list-manage\.com\/track|mailchimp|mailtrack|hubspot|hs-analytics|mixpanel|doubleclick|google-analytics|mandrillapp\.com\/track|postmarkapp\.com\/.*open|mailgun\.org\/o\/|amazonses\.com\/.*open|customeriomail\.com\/e\/o\/|klclick|awstrack\.me\/I0)/i

function safeHref(raw: string | null): string | null {
  if (!raw) return null
  const trimmed = raw.trim()
  if (!trimmed || trimmed.length > 4096) return null
  if (trimmed.startsWith("#")) return null
  try {
    const u = new URL(trimmed, "https://invalid.local")
    if (trimmed.startsWith("mailto:") || /^tel:[+\d().\-\s;,#*]{3,64}$/i.test(trimmed)) return trimmed
    if (u.protocol === "http:" || u.protocol === "https:") {
      // Reject relative URLs that got resolved against invalid.local
      if (!/^https?:\/\//i.test(trimmed) && !trimmed.startsWith("//")) return null
      return u.href
    }
    return null
  } catch {
    return null
  }
}

function parseDim(val: string | null): number | null {
  if (!val) return null
  const m = val.trim().match(/^(\d+(?:\.\d+)?)\s*(?:px)?$/i)
  return m ? Number(m[1]) : null
}

function isHiddenStyle(style: string): boolean {
  return (
    /display\s*:\s*none/i.test(style) ||
    /visibility\s*:\s*hidden/i.test(style) ||
    /opacity\s*:\s*0(?:\.0+)?\s*(?:;|$)/i.test(style) ||
    /(?:^|;)\s*(?:width|height)\s*:\s*[01](?:\.0+)?px/i.test(style)
  )
}

function isTrackingImage(el: Element, src: string): boolean {
  const w = parseDim(el.getAttribute("width"))
  const h = parseDim(el.getAttribute("height"))
  if ((w !== null && w <= 2) || (h !== null && h <= 2)) return true
  const style = el.getAttribute("style") || ""
  if (style && isHiddenStyle(style)) return true
  if (src && TRACKER_URL.test(src)) return true
  return false
}

export function safeRemoteImageUrl(raw: string): string | null {
  const trimmed = raw.trim()
  if (!trimmed || trimmed.length > 4096 || !/^https:\/\//i.test(trimmed)) return null
  try {
    const u = new URL(trimmed)
    if (u.protocol !== "https:") return null
    if (u.username || u.password) return null
    if (u.port && u.port !== "443") return null
    if (!u.hostname) return null
    return u.href
  } catch {
    return null
  }
}

export function normalizeCid(raw: string): string | null {
  const trimmed = raw.trim()
  if (!/^cid:/i.test(trimmed)) return null
  let decoded: string
  try {
    decoded = decodeURIComponent(trimmed.slice(4)).trim()
  } catch {
    return null
  }
  if (decoded.length >= 2 && decoded.startsWith("<") && decoded.endsWith(">")) {
    decoded = decoded.slice(1, -1).trim()
  }
  if (!decoded || decoded.length > 256) return null
  for (let i = 0; i < decoded.length; i++) {
    const c = decoded.charCodeAt(i)
    if (c <= 32 || c === 127 || c === 60 || c === 62) return null
  }
  return decoded.toLowerCase()
}

function firstSrcsetUrl(srcset: string): string {
  const first = srcset.split(",")[0]?.trim() ?? ""
  return first.split(/\s+/)[0] ?? ""
}

export function sanitizeHtml(html: string, opts: SanitizeOptions = {}): SanitizeResult {
  const doc = new DOMParser().parseFromString(html, "text/html")
  const out = document.createDocumentFragment()
  let blockedImages = 0
  let remoteImagesShown = 0
  let trackersRemoved = 0

  function walk(srcNode: Node, dstParent: Node): void {
    if (srcNode.nodeType === Node.TEXT_NODE) {
      const text = srcNode.textContent ?? ""
      if (text) dstParent.appendChild(document.createTextNode(text))
      return
    }
    if (srcNode.nodeType !== Node.ELEMENT_NODE) return

    const el = srcNode as Element
    const tag = el.tagName.toLowerCase()
    if (DROP_SUBTREE.has(tag)) return

    const style = el.getAttribute("style") || ""
    if (style && (/display\s*:\s*none/i.test(style) || /visibility\s*:\s*hidden/i.test(style))) {
      // Check if hidden container holds a tracking pixel
      const imgs = el.querySelectorAll("img")
      for (const im of imgs) {
        const s = im.getAttribute("src") || ""
        if (s && !SAFE_DATA_IMAGE.test(s)) trackersRemoved += 1
      }
      return
    }

    if (tag === "img") {
      const src = (el.getAttribute("src") || "").trim()
      const srcset = (el.getAttribute("srcset") || "").trim()
      const alt = (el.getAttribute("alt") || "").trim()

      if (src && SAFE_DATA_IMAGE.test(src)) {
        const img = document.createElement("img")
        img.src = src
        if (alt) img.alt = alt
        img.loading = "lazy"
        img.decoding = "async"
        dstParent.appendChild(img)
        return
      }

      if (src && /^cid:/i.test(src) && opts.inlineImageUrl) {
        const cid = normalizeCid(src)
        const inlineUrl = cid ? opts.inlineImageUrl(cid) : null
        if (inlineUrl) {
          const img = document.createElement("img")
          img.src = inlineUrl
          if (alt) img.alt = alt
          img.loading = "lazy"
          img.decoding = "async"
          img.referrerPolicy = "no-referrer"
          dstParent.appendChild(img)
        }
        return
      }

      if (src || srcset) {
        if (isTrackingImage(el, src || srcset)) {
          trackersRemoved += 1
          return
        }
        if (opts.allowRemoteImages) {
          const remote = safeRemoteImageUrl(src || firstSrcsetUrl(srcset))
          if (remote) {
            const img = document.createElement("img")
            img.src = `/api/image?url=${encodeURIComponent(remote)}`
            if (alt) img.alt = alt
            img.loading = "lazy"
            img.decoding = "async"
            img.referrerPolicy = "no-referrer"
            dstParent.appendChild(img)
            remoteImagesShown += 1
            return
          }
        }
        blockedImages += 1
        if (alt.length >= 2) {
          const chip = document.createElement("span")
          chip.className = "img-chip"
          chip.appendChild(icon("image", 13))
          chip.appendChild(document.createTextNode(alt.slice(0, 120)))
          dstParent.appendChild(chip)
        }
      }
      return
    }

    if (!ALLOWED_TAGS.has(tag)) {
      for (const child of Array.from(el.childNodes)) walk(child, dstParent)
      return
    }

    const outTag = tag === "center" ? "div" : tag
    const dst = document.createElement(outTag)

    if (tag === "a") {
      const href = safeHref(el.getAttribute("href"))
      if (href) {
        dst.setAttribute("href", href)
        if (!href.startsWith("mailto:") && !href.startsWith("tel:")) {
          dst.setAttribute("target", "_blank")
          dst.setAttribute("rel", "noopener noreferrer nofollow")
        }
      }
    } else if (tag === "td" || tag === "th") {
      const cs = el.getAttribute("colspan")
      const rs = el.getAttribute("rowspan")
      if (cs && /^\d{1,2}$/.test(cs)) dst.setAttribute("colspan", cs)
      if (rs && /^\d{1,2}$/.test(rs)) dst.setAttribute("rowspan", rs)
    } else if (tag === "ol") {
      const start = el.getAttribute("start")
      if (start && /^\d{1,5}$/.test(start)) dst.setAttribute("start", start)
    }

    const title = el.getAttribute("title")
    if (title && title.length <= 240) dst.setAttribute("title", title)

    for (const child of Array.from(el.childNodes)) walk(child, dst)
    dstParent.appendChild(dst)
  }

  for (const child of Array.from(doc.body.childNodes)) walk(child, out)
  return { fragment: out, blockedImages, remoteImagesShown, trackersRemoved }
}

const URL_RE = /\b(https?:\/\/[^\s<>"'\]]+|[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,})/g

const MAX_QUOTE_DEPTH = 16

export function renderPlainText(text: string): DocumentFragment {
  const frag = document.createDocumentFragment()
  const lines = text.replace(/\r\n/g, "\n").split("\n")
  interface Frame {
    lines: string[]
    index: number
    parent: Node
    depth: number
  }
  const stack: Frame[] = [{ lines, index: 0, parent: frag, depth: 0 }]
  while (stack.length > 0) {
    const frame = stack[stack.length - 1]
    const cur = frame.lines
    const atQuote = (line: string) => frame.depth < MAX_QUOTE_DEPTH && line.startsWith(">")
    if (frame.index >= cur.length) {
      stack.pop()
      continue
    }
    if (atQuote(cur[frame.index])) {
      const qLines: string[] = []
      while (frame.index < cur.length && atQuote(cur[frame.index])) {
        qLines.push(cur[frame.index].replace(/^>\s?/, ""))
        frame.index += 1
      }
      const bq = document.createElement("blockquote")
      frame.parent.appendChild(bq)
      stack.push({ lines: qLines, index: 0, parent: bq, depth: frame.depth + 1 })
      continue
    }
    const pLines: string[] = []
    while (frame.index < cur.length && !atQuote(cur[frame.index]) && cur[frame.index].trim() !== "") {
      pLines.push(cur[frame.index])
      frame.index += 1
    }
    if (pLines.length > 0) {
      const p = document.createElement("p")
      pLines.forEach((line, idx) => {
        if (idx > 0) p.appendChild(document.createElement("br"))
        appendLinkified(p, line)
      })
      frame.parent.appendChild(p)
    }
    while (frame.index < cur.length && cur[frame.index].trim() === "") frame.index += 1
  }
  return frag
}

function appendLinkified(parent: Node, line: string): void {
  URL_RE.lastIndex = 0
  let last = 0
  let m: RegExpExecArray | null
  while ((m = URL_RE.exec(line)) !== null) {
    if (m.index > last) parent.appendChild(document.createTextNode(line.slice(last, m.index)))
    let raw = m[0]
    const isMail = !/^https?:\/\//i.test(raw)
    if (!isMail) {
      let depth = 0
      for (let i = 0; i < raw.length; i++) {
        const ch = raw[i]
        if (ch === "(") depth += 1
        else if (ch === ")") {
          if (depth === 0) {
            raw = raw.slice(0, i)
            break
          }
          depth -= 1
        }
      }
    }
    while (/[.,;:!?]$/.test(raw)) {
      raw = raw.slice(0, -1)
    }
    const end = m.index + raw.length
    if (!isMail && /^https?:\/\/$/i.test(raw)) {
      parent.appendChild(document.createTextNode(raw))
    } else {
      const a = document.createElement("a")
      a.href = isMail ? `mailto:${raw}` : raw
      a.textContent = raw
      if (!isMail) {
        a.target = "_blank"
        a.rel = "noopener noreferrer nofollow"
      }
      parent.appendChild(a)
    }
    last = end
    URL_RE.lastIndex = end > m.index ? end : m.index + 1
  }
  if (last < line.length) parent.appendChild(document.createTextNode(line.slice(last)))
}

// OTP sign-in code extraction (mirrors client/code_strip.blood spirit; skips sent & impostor)
const SIGNIN_INTENT =
  /\b(verification code|verify|security code|sign[- ]?in|log[- ]?in|one[- ]?time|otp|passcode|two[- ]?factor|2fa|authentication code|confirm your|login code|access code)\b/i

const CODE_CANDIDATE =
  /(?:code(?:\s+is)?|pin(?:\s+is)?|otp(?:\s+is)?|passcode(?:\s+is)?|enter|use)\s*[:#-]?\s*\b([0-9]{4,8}|[0-9]{3}-[0-9]{3}|[A-Z0-9]{4}-[A-Z0-9]{4})\b/i

const STANDALONE_CODE = /^\s*([0-9]{4,8}|[0-9]{3}[\s-][0-9]{3})\s*$/m

const EXCLUDE_YEAR = /^(19|20)\d{2}$/

export function extractOtpCode(subject: string, text: string, fromMe: boolean, impostor: unknown): string | null {
  if (fromMe || impostor) return null
  const combined = `${subject}\n${text.slice(0, 2000)}`
  if (!SIGNIN_INTENT.test(combined)) return null
  const direct = combined.match(CODE_CANDIDATE)
  if (direct && !EXCLUDE_YEAR.test(direct[1])) return direct[1]
  const line = text.slice(0, 1200).match(STANDALONE_CODE)
  if (line && !EXCLUDE_YEAR.test(line[1])) return line[1].replace(/\s+/g, "")
  const subj = subject.match(/\b([0-9]{4,8})\b/)
  if (subj && !EXCLUDE_YEAR.test(subj[1])) return subj[1]
  return null
}

// Mailbox validation and sender alias normalization/matching (mirrors libs/post/identities.blood)
const MAILBOX_RE = /^[a-z0-9.!#$%&'*+/=?^_`{|}~-]{1,64}@[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/i

export function isValidMailbox(raw: string): boolean {
  const s = raw.trim()
  if (s.length < 5 || s.length > 320 || s.includes("..")) return false
  return MAILBOX_RE.test(s)
}

function aliasDomainOk(dom: string): boolean {
  if (dom.length < 3 || dom.length > 253) return false
  if (dom.startsWith(".") || dom.endsWith(".") || dom.includes("*") || dom.includes("..")) return false
  if (!dom.includes(".")) return false
  return isValidMailbox(`a@${dom}`)
}

export function normalizeSenderAlias(raw: string): string | null {
  const s = raw.trim().toLowerCase()
  if (!s || s.length > 256) return null
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i)
    if (c <= 32 || c === 127) return null
  }
  if (s.startsWith("*@*.")) return aliasDomainOk(s.slice(4)) ? s : null
  if (s.startsWith("*@")) return aliasDomainOk(s.slice(2)) ? s : null
  if (s.includes("*") || !isValidMailbox(s)) return null
  return s
}

export function senderAliasKind(pattern: string): string {
  if (pattern.startsWith("*@*.")) return "Subdomain wildcard"
  if (pattern.startsWith("*@")) return "Domain catch-all"
  return "Exact alias"
}

export function senderAliasMatches(pattern: string, address: string): boolean {
  if (!pattern || !isValidMailbox(address)) return false
  const p = pattern.toLowerCase()
  const a = address.trim().toLowerCase()
  const at = a.lastIndexOf("@")
  if (at <= 0) return false
  const dom = a.slice(at + 1)
  if (p.startsWith("*@*.")) {
    const suffix = p.slice(4)
    return dom.length > suffix.length + 1 && dom.endsWith(`.${suffix}`)
  }
  if (p.startsWith("*@")) {
    return dom === p.slice(2)
  }
  return a === p
}

// Permit UTF-8 mailboxes here without relaxing the ASCII-only sender-alias validator.
function recipientCommentMailbox(address: string): boolean {
  if (/[\p{C}\p{Z}\uFFFD]/u.test(address)) return false
  if (!isValidMailbox(address.replace(/[^\x00-\x7f]/gu, "x"))) return false
  const [local, domain] = address.split("@")
  const bytes = new TextEncoder()
  return !local.startsWith(".") && !local.endsWith(".") && bytes.encode(local).length <= 64
    && bytes.encode(address).length <= 254 && domain.split(".").every((label) => bytes.encode(label).length <= 63)
}

export function parseRecipientInput(raw: string): string[] {
  // Match desktop ASCII whitespace; Unicode spaces/BOM must not normalise an invalid mailbox.
  const trim = (value: string) => value.replace(/^[\t\n\v\f\r ]+|[\t\n\v\f\r ]+$/g, "")
  const entries: string[] = []
  let start = 0
  let quoted = false
  let angle = 0
  let angleStart = -1
  let angleEnd = -1
  let angles = 0
  let comment = 0
  let commentStart = -1
  const comments: [number, number][] = []

  const withoutComments = (from: number, to: number) => {
    let value = ""
    let at = from
    for (const [lo, hi] of comments) {
      if (lo < from || hi >= to) continue
      value += raw.slice(at, lo) + " "
      at = hi + 1
    }
    return trim(value + raw.slice(at, to))
  }
  const push = (end: number) => {
    let entry = trim(raw.slice(start, end))
    // The outbox understands quoted names, not comment syntax. Normalize only complete,
    // recognised mailboxes; keep anything incomplete/malformed in the draft unchanged.
    if (comments.length && !quoted && !comment && !angle && !/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(entry)) {
      let address = ""
      let name = ""
      if (angles === 1 && angleEnd > angleStart && !withoutComments(angleEnd + 1, end)) {
        const phrase = withoutComments(start, angleStart)
        const unquoted = phrase.replace(/"(?:\\[\s\S]|[^"\\])*"/g, "")
        if (!/[@<>()\\",;:]/.test(unquoted)) {
          address = trim(raw.slice(angleStart + 1, angleEnd))
          name = phrase
        }
      } else if (angles === 0 && comments.length === 1 && !trim(raw.slice(comments[0][1] + 1, end))) {
        address = trim(raw.slice(start, comments[0][0]))
      }
      if (address && recipientCommentMailbox(address)) {
        if (!name) {
          name = comments.map(([lo, hi]) => raw.slice(lo + 1, hi).replace(/\\([\s\S])/g, "$1"))
            .join(" ").replace(/\s+/g, " ").trim()
          if (/[()<>\[\]:;@\\,."]/.test(name)) name = `"${name.replace(/[\\"]/g, "\\$&")}"`
        }
        entry = name ? `${name} <${address}>` : address
      }
    }
    if (entry) entries.push(entry)
    start = end + 1
    comments.length = 0
    angles = 0
    angleStart = angleEnd = -1
  }

  // Delimiters inside a quoted string, comment or angle address belong to the same entry.
  for (let i = 0; i < raw.length; i++) {
    const c = raw[i]
    if (quoted) {
      if (c === "\\") i++
      else if (c === '"') quoted = false
    } else if (comment) {
      if (c === "\\") i++
      else if (c === "(") comment++
      else if (c === ")" && --comment === 0) comments.push([commentStart, i])
    } else if (angle) {
      if (c === '"') quoted = true
      else if (c === "<") angle++
      else if (c === ">" && --angle === 0) angleEnd = i
    } else if (c === '"') quoted = true
    else if (c === "(") {
      comment = 1
      commentStart = i
    } else if (c === "<") {
      angle = 1
      angles++
      angleStart = i
    } else if (c === "," || c === ";" || c === "\n" || c === "\r") push(i)
  }
  push(raw.length)
  return entries
}

export function fuzzyScore(query: string, text: string): number | null {
  const q = query.trim().toLowerCase()
  if (!q) return 0
  const t = text.toLowerCase()
  if (t === q) return 0
  if (t.startsWith(q)) return 1
  const exactIdx = t.indexOf(q)
  if (exactIdx !== -1) {
    const boundary = exactIdx === 0 || /[\s/_.-]/.test(t[exactIdx - 1])
    return (boundary ? 2 : 4) + exactIdx * 0.01
  }
  // Multi-word queries: every token must appear as a substring
  const parts = q.split(/\s+/).filter(Boolean)
  if (parts.length > 1) {
    let total = 5
    for (const part of parts) {
      const idx = t.indexOf(part)
      if (idx === -1) return null
      total += /[\s/_.-]/.test(t[idx - 1] || " ") ? 0.5 : 1.5
    }
    return total
  }
  // Single-token: match only at word-start initials or tight consecutive runs (max 1 gap, <= 3 skipped chars)
  const words = t.split(/[\s/_.-]+/).filter(Boolean)
  if (q.length >= 2 && words.length >= q.length) {
    let wi = 0
    for (let qi = 0; qi < q.length; qi++) {
      while (wi < words.length && words[wi][0] !== q[qi]) wi++
      if (wi >= words.length) break
      wi++
      if (qi === q.length - 1) return 6
    }
  }
  return null
}

export function keywordScore(query: string, keywords: string): number | null {
  const q = query.trim().toLowerCase()
  if (!q || !keywords) return null
  const words = keywords.toLowerCase().split(/\s+/).filter(Boolean)
  for (const w of words) {
    if (w === q) return 7
    if (w.startsWith(q) && q.length >= 2) return 8
  }
  return null
}
