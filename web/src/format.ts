import type { MailAddress, ViewClock } from "./types"

const WEEKDAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]

function shiftedParts(ms: number, clock: ViewClock | null): {
  year: number
  month: number
  day: number
  weekday: number
  hour: number
  minute: number
} {
  if (clock) {
    const d = new Date(ms + clock.offset_s * 1000)
    return {
      year: d.getUTCFullYear(),
      month: d.getUTCMonth(),
      day: d.getUTCDate(),
      weekday: d.getUTCDay(),
      hour: d.getUTCHours(),
      minute: d.getUTCMinutes(),
    }
  }
  const d = new Date(ms)
  return {
    year: d.getFullYear(),
    month: d.getMonth(),
    day: d.getDate(),
    weekday: d.getDay(),
    hour: d.getHours(),
    minute: d.getMinutes(),
  }
}

function pad2(n: number): string {
  return n < 10 ? `0${n}` : String(n)
}

function fmtClockTime(hour: number, minute: number, hour12: boolean): string {
  if (!hour12) return `${pad2(hour)}:${pad2(minute)}`
  const h = hour % 12 || 12
  return `${h}:${pad2(minute)} ${hour >= 12 ? "PM" : "AM"}`
}

export function fmtRowTime(ms: number, clock: ViewClock | null): string {
  if (!ms) return ""
  const nowMs = clock ? clock.now_ms : Date.now()
  const hour12 = clock ? clock.hour12 : false
  const p = shiftedParts(ms, clock)
  const n = shiftedParts(nowMs, clock)
  if (p.year === n.year && p.month === n.month && p.day === n.day) {
    return fmtClockTime(p.hour, p.minute, hour12)
  }
  const diffDays = Math.floor((nowMs - ms) / 86_400_000)
  if (diffDays >= 0 && diffDays < 6) {
    return WEEKDAYS[p.weekday]
  }
  if (p.year === n.year) {
    return `${p.day} ${MONTHS[p.month]}`
  }
  return `${p.day} ${MONTHS[p.month]} ${p.year}`
}

export function fmtMessageDate(ms: number, clock: ViewClock | null): string {
  if (!ms) return ""
  const hour12 = clock ? clock.hour12 : false
  const p = shiftedParts(ms, clock)
  const nowYear = shiftedParts(clock ? clock.now_ms : Date.now(), clock).year
  const time = fmtClockTime(p.hour, p.minute, hour12)
  if (p.year === nowYear) {
    return `${WEEKDAYS[p.weekday]} ${p.day} ${MONTHS[p.month]}, ${time}`
  }
  return `${p.day} ${MONTHS[p.month]} ${p.year}, ${time}`
}

export function fmtCount(n: number): string {
  return n.toLocaleString("en-US")
}

export function fmtUnread(n: number, compact = false): string {
  if (n > 0) return `${fmtCount(n)} unread`
  return compact ? "All read" : "Nothing unread"
}

export function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10240 ? 1 : 0)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export function fmtAddress(addr: MailAddress | null | undefined, fallback = ""): string {
  if (!addr) return fallback
  const name = addr.name?.trim()
  const email = addr.address?.trim()
  if (name && email && name.toLowerCase() !== email.toLowerCase()) return `${name} <${email}>`
  return email || name || fallback
}

export function fmtAddressShort(addr: MailAddress | null | undefined): string {
  if (!addr) return ""
  return addr.name?.trim() || addr.address?.trim() || ""
}

export function fmtAddressList(list: MailAddress[] | null | undefined): string {
  if (!list || list.length === 0) return ""
  return list.map(fmtAddressShort).filter(Boolean).join(", ")
}

export function formatFault(fault: unknown): string {
  if (!fault) return "Something went wrong."
  if (fault instanceof Error) return fault.message
  if (typeof fault === "string") {
    switch (fault) {
      case "Stale":
        return "Mail changed — try again."
      case "Invalid":
        return "That request wasn't accepted."
      case "NotFound":
        return "That item is no longer available."
      case "Offline":
        return "Server is offline."
      case "Unauthorized":
        return "Sign in again."
      case "Full":
      case "Busy":
        return "Server is busy — try again."
      case "ReadOnly":
        return "This mailbox is read-only."
      case "RateLimited":
        return "Too many requests — try again shortly."
      default:
        return fault
    }
  }
  if (typeof fault === "object") {
    const obj = fault as Record<string, unknown>
    if (typeof obj.reason === "string" && obj.reason) {
      if (obj.reason === "oneClickUnsigned") {
        return "Crypt couldn't verify this message's unsubscribe signature. Open the unsubscribe link instead."
      }
      if (obj.reason === "oneClickFailed") {
        return "The unsubscribe request failed. Open the unsubscribe link instead."
      }
      return obj.reason
    }
    if (typeof obj.message === "string" && obj.message) return obj.message
    if (typeof obj.kind === "string") return formatFault(obj.kind)
    const entries = Object.entries(obj)
    if (entries.length === 1) {
      const [k, v] = entries[0]
      if (typeof v === "string" && v) return v
      if (typeof v === "number") {
        if (k === "RateLimited") {
          return v > 0
            ? `Too many requests — try again in ${v}s.`
            : "Too many requests — try again shortly."
        }
        return "Something went wrong."
      }
      if (v && typeof v === "object") return formatFault(v)
      return formatFault(k)
    }
  }
  return "Something went wrong."
}

export function isStaleFault(fault: unknown): boolean {
  if (fault === "Stale") return true
  if (fault && typeof fault === "object") {
    const o = fault as Record<string, unknown>
    return o.kind === "Stale" || "Stale" in o
  }
  return false
}

export function isAccountGoogle(kind: string): boolean {
  const k = kind.toLowerCase()
  return k === "google" || k === "gmail"
}
