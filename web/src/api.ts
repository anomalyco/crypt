import type { ServerInfo } from "./types"

export class AuthError extends Error {
  constructor() {
    super("Sign in required")
    this.name = "AuthError"
  }
}

export class CommandFault extends Error {
  readonly fault: unknown
  constructor(fault: unknown) {
    super(typeof fault === "string" ? fault : JSON.stringify(fault))
    this.name = "CommandFault"
    this.fault = fault
  }
}

let onUnauthorized: (() => void) | null = null

export function setUnauthorizedHandler(fn: () => void): void {
  onUnauthorized = fn
}

export async function fetchInfo(): Promise<ServerInfo | null> {
  const res = await fetch("/api/info", {
    method: "GET",
    credentials: "same-origin",
    headers: { Accept: "application/json" },
  })
  if (res.status === 401) return null
  if (!res.ok) throw new Error(`Server returned ${res.status}`)
  return (await res.json()) as ServerInfo
}

export async function loginWithSecret(secret: string): Promise<void> {
  const res = await fetch("/auth/login", {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify({ secret }),
  })
  if (res.status === 401 || res.status === 403) {
    throw new Error("That access key wasn't accepted.")
  }
  if (!res.ok) {
    throw new Error(`Sign-in failed (${res.status}).`)
  }
}

export async function logout(): Promise<void> {
  try {
    await fetch("/auth/logout", {
      method: "POST",
      credentials: "same-origin",
    })
  } catch {
    // Ignore network errors during logout
  }
}

export async function cmd<T = unknown>(command: unknown, key?: string): Promise<T> {
  const payload: Record<string, unknown> = { command }
  if (key) payload.key = key
  const res = await fetch("/api/command", {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify(payload),
  })
  if (res.status === 401) {
    onUnauthorized?.()
    throw new AuthError()
  }
  let body: { answer?: T; fault?: unknown } | null = null
  try {
    body = (await res.json()) as { answer?: T; fault?: unknown }
  } catch {
    if (!res.ok) throw new Error(`Request failed (${res.status})`)
    throw new Error("Invalid response from server")
  }
  if (body && "fault" in body) {
    throw new CommandFault(body.fault)
  }
  if (!res.ok || !body || !("answer" in body)) {
    throw new Error(`Request failed (${res.status})`)
  }
  return body.answer as T
}

export interface SocketHandle {
  close: () => void
}

const BACKOFF_MS = [1000, 2000, 4000, 8000, 15000]

export function connectSocket(handlers: {
  onRefresh: () => void
  onStatus: (offline: boolean) => void
  onUnauthorized?: () => void
}): SocketHandle {
  let ws: WebSocket | null = null
  let closed = false
  let attempt = 0
  let seenHello = false
  let timer: number | null = null

  function clearTimer(): void {
    if (timer !== null) {
      window.clearTimeout(timer)
      timer = null
    }
  }

  function schedule(): void {
    if (closed) return
    clearTimer()
    const delay = BACKOFF_MS[Math.min(attempt, BACKOFF_MS.length - 1)]
    attempt += 1
    timer = window.setTimeout(open, delay)
  }

  function open(): void {
    if (closed) return
    const proto = window.location.protocol === "https:" ? "wss:" : "ws:"
    const url = `${proto}//${window.location.host}/api/connect`
    let socket: WebSocket
    try {
      socket = new WebSocket(url)
    } catch {
      handlers.onStatus(true)
      schedule()
      return
    }
    ws = socket

    socket.addEventListener("open", () => {
      attempt = 0
      handlers.onStatus(false)
    })

    socket.addEventListener("message", (ev) => {
      if (typeof ev.data !== "string") return
      let frame: { type?: string; notice?: unknown; change?: unknown } | null = null
      try {
        frame = JSON.parse(ev.data) as { type?: string; notice?: unknown; change?: unknown }
      } catch {
        return
      }
      if (!frame) return
      if (frame.type === "hello") {
        if (seenHello) handlers.onRefresh()
        seenHello = true
      } else if (
        frame.type === "refresh_required" ||
        frame.type === "notice" ||
        frame.type === "outgoing" ||
        frame.type === "draft"
      ) {
        handlers.onRefresh()
      } else if (frame.type === "stopped") {
        handlers.onStatus(true)
      }
    })

    socket.addEventListener("close", (ev) => {
      if (ws === socket) ws = null
      if (closed) return
      if (ev.code === 1008 || ev.code === 4401) {
        handlers.onUnauthorized?.()
        return
      }
      handlers.onStatus(true)
      schedule()
    })

    socket.addEventListener("error", () => {
      // close event handles reconnect
    })
  }

  open()

  return {
    close() {
      closed = true
      clearTimer()
      if (ws) {
        try {
          ws.close()
        } catch {
          // ignore
        }
        ws = null
      }
    },
  }
}
