// Watching You: a slow-burn found-footage horror that plays entirely on the real Crypt homepage.
// Every canvas pixel and every DOM value main.js writes is a pure function of t, so
// window.__cryptShow.seek(t) always lands on the same frame. The only live-only inputs are the idle
// pointer look and the hover lift, which capture never sees.
import { drawRyanHead, ryanPoseAt } from "./ryan-face.js"
import { DURATION, WORDS, envAt, ryanEnvAt, speakerAt } from "./tape.js"

export const TAIL = 2.0
export const END = DURATION + TAIL // 123.609 s: two quiet seconds on the resting homepage

export const clamp = (x, a, b) => Math.max(a, Math.min(b, x))
export const lerp = (a, b, k) => a + (b - a) * k
export const ss = (a, b, x) => {
  const k = clamp((x - a) / (b - a), 0, 1)
  return k * k * (3 - 2 * k)
}
const easeOut = (k) => 1 - Math.pow(1 - clamp(k, 0, 1), 3)
const easeInOut = (k) => {
  k = clamp(k, 0, 1)
  return k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2
}
export const hash = (n) => {
  const x = Math.sin(n * 127.1 + 311.7) * 43758.5453123
  return x - Math.floor(x)
}
const decay = (t, at, rate) => (t >= at ? Math.exp(-(t - at) * rate) : 0)
const pad2 = (n) => (n < 10 ? "0" : "") + n

// ───────────────────────────── the three voices ─────────────────────────────

// Ryan's mouth only ever reads Ryan's words: OpenCode and the stranger never reach ryanPoseAt.
const RYAN_WORDS = WORDS.filter((w) => w[3] === "ryan")
const voiceOf = (who) => (t) => (speakerAt(t) === who ? envAt(t) : 0)
const ocEnvAt = voiceOf("opencode")
const strangerEnvAt = voiceOf("stalker")
const smoothEnv = (fn, t) => clamp(fn(t) * 0.5 + fn(t - 0.04) * 0.3 + fn(t - 0.08) * 0.2, 0, 1)
const wordsBetween = (list, a, b) => list.filter((w) => w[1] >= a && w[1] < b).map((w) => [w[0], w[1], w[2]])

// ───────────────────────────── timeline (seconds on the tape) ─────────────────────────────

export const T = {
  marcus: 2.45, // "Marcus,"
  openLunch: 3.32, // "lunch?"
  type1: 4.886, // "Ramen at 12:30 works."
  send1: 6.488, // "Send."
  done1: 7.189, // "E."
  nextFlaky: 8.45, // "Next one,"
  openFlaky: 10.56, // "flaky sync"
  ocIn: 12.72, // "Hey, OpenCode,"
  ocSpeak: 14.969,
  ocOk: 19.309, // "...to CI now."
  done2: 21.613, // "Sick! E."
  done3: 28.061, // "Whatever. E."
  done4: 32.546, // "Looks good. E."
  shirt: 35.329, // "Nice gray shirt."
  done5: 40.25, // "Mark done."
  wifi: 41.0,
  menu: 45.735, // "Menu boards,"
  done6: 47.078,
  done7: 48.901,
  online: 49.8, // "Oh, it's back!"
  select: 50.905, // "One new message,"
  openNew: 51.8, // the heavy sting
  expand: 53.22,
  v1: 53.8, // porch_cam.mp4 plays
  shrink: 59.95,
  oc2: 60.327, // "OpenCode?"
  edge: 74.8, // the first crack in the glass
  inside: 80.485, // "...inside your house."
  v2: 82.0, // hallway_live.mp4
  stop: 83.018, // "Stop"
  pressE: 84.543, // "E,"
  turn: 85.446, // "turn around."
  // The finale: Ryan begs, OpenCode goes to war, the stranger runs, and the page snaps clean.
  panic: 86.95, // he whips back to the screen
  dax: 87.603, // "Dax,"
  hold: 92.735, // "Hold on."
  spawn: 93.516, // "Spawning forty sub-agents,"
  lockArm: 95.417, // "overriding"
  lock: 96.62, // "...your smart locks," the deadbolts land as the word ends
  breaker: 97.559, // "breaker,"
  power: 97.91, // aux power flares back on
  hue: 98.84, // "hue lights"
  hz: 99.48, // "twenty hertz"
  pods: 100.521, // "playing"
  db1: 100.942, // "hundred"
  db2: 101.262, // "decibel"
  db3: 101.682, // "alarm"
  spray: 104.044, // "fire sprinklers."
  chaos: 104.8, // hallway_chaos.mp4
  leaving: 109.051, // "I'm leaving."
  spark: 109.8, // the 666 badge bursts
  slam: 111.1, // the front door. SIGNAL LOST
  snap: 111.38, // total silence; everything collapses in one snap
  clean: 111.73,
  handled: 112.489, // "Okay, handled it."
  check1: 114.0, // "Marked the thread done,"
  check2: 115.2, // "blocked the sender,"
  check3: 116.4, // "and ordered you a new Wi-Fi router."
  back: 118.76, // the pane glides home
  thanks: 119.544, // "Thanks, Dax."
  home: 120.36, // he lands on his perch
}

// Frames worth grabbing: the porch palm, the hallway figure, the swarm under the strobe, the climax, the resolution.
export const PEAKS = { porch: 58.6, hallway: 86.8, swarm: 99.65, climax: 108.4, resolved: 117.4 }

export const KEYS = [
  { at: T.send1, cap: "⌘↵", label: "Send" },
  { at: T.done1, cap: "E", label: "Done" },
  { at: T.done2, cap: "E", label: "Done" },
  { at: T.done3, cap: "E", label: "Done" },
  { at: T.done4, cap: "E", label: "Done" },
  { at: T.done5, cap: "E", label: "Done" },
  { at: T.done6, cap: "E", label: "Done" },
  { at: T.done7, cap: "E", label: "Done" },
]

const SANS = '"Inter Variable", Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif'
const MONO = 'ui-monospace, "SF Mono", Menlo, Consolas, "Liberation Mono", monospace'
const BG = "#111111" // Crypt's list background in the captures
const SIDE = "#161618" // Crypt's sidebar background
const GRAY = "#8b8a8e"
const DOT = "#8f9cf5" // Crypt's unread dot
const WHITE = [255, 255, 255]
const INK = [243, 243, 241]
const BLACK = [0, 0, 0]
const CRIMSON = [226, 40, 34]
const BLOOD = [150, 10, 8]
const CYAN = [118, 214, 232] // OpenCode
const COLD = [128, 172, 255] // monitor light
const ACCENT = [233, 255, 79] // Crypt's site accent
const AMBER = [255, 184, 76] // an agent still running
const GREEN = [94, 226, 140] // locked, executed

const rgba = (c, a) =>
  "rgba(" + Math.round(c[0]) + "," + Math.round(c[1]) + "," + Math.round(c[2]) + "," + clamp(a, 0, 1).toFixed(3) + ")"
const mixc = (a, b, k) => [lerp(a[0], b[0], k), lerp(a[1], b[1], k), lerp(a[2], b[2], k)]

function rr(ctx, x, y, w, h, r) {
  w = Math.max(0, w)
  h = Math.max(0, h)
  r = Math.max(0, Math.min(r, w / 2, h / 2))
  ctx.beginPath()
  if (ctx.roundRect) {
    ctx.roundRect(x, y, w, h, r)
  } else {
    ctx.moveTo(x + r, y)
    ctx.arcTo(x + w, y, x + w, y + h, r)
    ctx.arcTo(x + w, y + h, x, y + h, r)
    ctx.arcTo(x, y + h, x, y, r)
    ctx.arcTo(x, y, x + w, y, r)
    ctx.closePath()
  }
}
// Inter is tracked -2% everywhere, like the DOM; mono stays at its own spacing. Set after the font,
// in px, so it never depends on how a browser resolves em on a canvas.
function font(ctx, weight, px, fam = SANS) {
  const size = Math.max(1, px)
  ctx.font = weight + " " + size.toFixed(2) + "px " + fam
  if ("letterSpacing" in ctx) ctx.letterSpacing = fam === SANS ? (-0.02 * size).toFixed(2) + "px" : "0px"
}
function ellipsize(ctx, text, maxW) {
  if (ctx.measureText(text).width <= maxW) return text
  let s = text
  while (s.length > 1 && ctx.measureText(s + "…").width > maxW) s = s.slice(0, -1)
  return s.trimEnd() + "…"
}
// Characters revealed by t for tokens [[text, start, end]], each typed across its spoken word.
function typedCount(tokens, t) {
  let n = 0
  let active = false
  for (let i = 0; i < tokens.length; i++) {
    const [text, a, b] = tokens[i]
    if (t < a) break
    const k = clamp((t - a) / Math.max(0.08, b - a), 0, 1)
    n += (i ? 1 : 0) + Math.max(1, Math.ceil(k * text.length))
    if (k < 1) {
      active = true
      break
    }
  }
  return { n, active }
}
const joined = (tokens) => tokens.map((x) => x[0]).join(" ")

// ───────────────────────────── icons ─────────────────────────────

function wifiIcon(ctx, cx, cy, s, color, slashed) {
  ctx.save()
  ctx.strokeStyle = color
  ctx.fillStyle = color
  ctx.lineWidth = s * 0.14
  ctx.lineCap = "round"
  const by = cy + s * 0.42
  for (const r of [0.92, 0.6, 0.29]) {
    ctx.beginPath()
    ctx.arc(cx, by, r * s, -Math.PI * 0.76, -Math.PI * 0.24)
    ctx.stroke()
  }
  ctx.beginPath()
  ctx.arc(cx, by, s * 0.1, 0, Math.PI * 2)
  ctx.fill()
  if (slashed) {
    ctx.beginPath()
    ctx.moveTo(cx - s * 0.62, cy - s * 0.5)
    ctx.lineTo(cx + s * 0.62, cy + s * 0.58)
    ctx.stroke()
  }
  ctx.restore()
}
function checkIcon(ctx, cx, cy, s, color, k = 1) {
  ctx.save()
  ctx.strokeStyle = color
  ctx.lineWidth = s * 0.17
  ctx.lineCap = "round"
  ctx.lineJoin = "round"
  ctx.beginPath()
  const p1 = [cx - s * 0.42, cy + s * 0.02]
  const p2 = [cx - s * 0.12, cy + s * 0.32]
  const p3 = [cx + s * 0.46, cy - s * 0.34]
  ctx.moveTo(p1[0], p1[1])
  const a = clamp(k * 2, 0, 1)
  ctx.lineTo(lerp(p1[0], p2[0], a), lerp(p1[1], p2[1], a))
  if (k > 0.5) {
    const b = clamp(k * 2 - 1, 0, 1)
    ctx.lineTo(lerp(p2[0], p3[0], b), lerp(p2[1], p3[1], b))
  }
  ctx.stroke()
  ctx.restore()
}
function archiveIcon(ctx, cx, cy, s, color) {
  ctx.save()
  ctx.strokeStyle = color
  ctx.lineWidth = Math.max(1, s * 0.1)
  ctx.lineJoin = "round"
  ctx.strokeRect(cx - s * 0.5, cy - s * 0.42, s, s * 0.26)
  ctx.beginPath()
  ctx.moveTo(cx - s * 0.42, cy - s * 0.16)
  ctx.lineTo(cx - s * 0.42, cy + s * 0.42)
  ctx.lineTo(cx + s * 0.42, cy + s * 0.42)
  ctx.lineTo(cx + s * 0.42, cy - s * 0.16)
  ctx.moveTo(cx - s * 0.14, cy + s * 0.04)
  ctx.lineTo(cx + s * 0.14, cy + s * 0.04)
  ctx.stroke()
  ctx.restore()
}
function clipIcon(ctx, cx, cy, s, color) {
  ctx.save()
  ctx.translate(cx, cy)
  ctx.rotate(Math.PI / 4)
  ctx.strokeStyle = color
  ctx.lineWidth = Math.max(1, s * 0.11)
  ctx.lineCap = "round"
  ctx.lineJoin = "round"
  ctx.beginPath()
  ctx.moveTo(s * 0.12, -s * 0.12)
  ctx.lineTo(s * 0.12, s * 0.3)
  ctx.arc(0, s * 0.3, s * 0.12, 0, Math.PI)
  ctx.lineTo(-s * 0.12, -s * 0.3)
  ctx.arc(s * 0.06, -s * 0.3, s * 0.18, Math.PI, 0)
  ctx.lineTo(s * 0.24, s * 0.36)
  ctx.stroke()
  ctx.restore()
}
function playGlyph(ctx, cx, cy, s, color) {
  ctx.fillStyle = color
  ctx.beginPath()
  ctx.moveTo(cx - s * 0.32, cy - s * 0.42)
  ctx.lineTo(cx + s * 0.44, cy)
  ctx.lineTo(cx - s * 0.32, cy + s * 0.42)
  ctx.closePath()
  ctx.fill()
}
function pauseGlyph(ctx, cx, cy, s, color) {
  ctx.fillStyle = color
  ctx.fillRect(cx - s * 0.34, cy - s * 0.4, s * 0.24, s * 0.8)
  ctx.fillRect(cx + s * 0.1, cy - s * 0.4, s * 0.24, s * 0.8)
}
function speakerGlyph(ctx, cx, cy, s, color) {
  ctx.fillStyle = color
  ctx.beginPath()
  ctx.moveTo(cx - s * 0.45, cy - s * 0.16)
  ctx.lineTo(cx - s * 0.2, cy - s * 0.16)
  ctx.lineTo(cx + s * 0.08, cy - s * 0.42)
  ctx.lineTo(cx + s * 0.08, cy + s * 0.42)
  ctx.lineTo(cx - s * 0.2, cy + s * 0.16)
  ctx.lineTo(cx - s * 0.45, cy + s * 0.16)
  ctx.closePath()
  ctx.fill()
}
function spinner(ctx, cx, cy, r, t, color, lw) {
  const a = t * 7
  ctx.beginPath()
  ctx.arc(cx, cy, r, a, a + Math.PI * 1.35)
  ctx.strokeStyle = color
  ctx.lineWidth = lw
  ctx.lineCap = "round"
  ctx.stroke()
}

// ───────────────────────────── layout ─────────────────────────────

export function computeLayout(W, H, heroBottom) {
  const small = W < 760
  const rw = Math.min(W - (small ? 32 : 96), 1100)
  const rest = { x: (W - rw) / 2, y: heroBottom + (small ? 44 : 64), w: rw, h: rw / 1.6 }
  const restR = small ? 24 : 32
  const restHead = { x: rest.x + rest.w - (small ? 42 : 78), y: rest.y - restR * 0.74, R: restR }
  let show
  let showHead
  if (!small) {
    const top = 78
    const bottom = 96
    const availH = Math.max(220, H - top - bottom)
    const R = clamp(Math.min(W, H * 1.6) * 0.047, 40, 76)
    const col = R * 2.6
    const w = Math.max(320, Math.min(W * 0.7, availH * 1.6, 1280, W - col - 72))
    const h = w / 1.6
    const gx = (W - (w + col)) / 2
    show = { x: gx, y: top + (availH - h) / 2, w, h }
    showHead = { x: gx + w + col * 0.52, y: show.y + h * 0.4, R }
  } else {
    const R = 30
    const w = W - 24
    const h = w / 1.6
    const y = Math.max(92 + R * 1.5, (H - h) / 2 - 24)
    show = { x: 12, y, w, h }
    showHead = { x: W - 14 - R, y: y - R * 0.8, R }
  }
  return { W, H, small, rest, restHead, show, showHead }
}

// ───────────────────────────── the real captures ─────────────────────────────

export const SHOT_FILES = {
  openFirst: "desktop-open-first.webp", // untouched inbox, Marcus selected
  openLast: "desktop-open-last.webp", // "Lunch?" open
  reply1: "desktop-reply1-last.webp", // inbox, "Sending... Re: Lunch?"
  done1: "desktop-done1-last.webp", // inbox, "Marked done Lunch?"
  rapid: "desktop-rapid-first.webp", // "Flaky sync test on CI" open
  q1: "desktop-reply3-first.webp", // "Q1 planning doc, your section" open
  sweep: "desktop-sweep-last.webp", // inbox, one thread left
  empty: "empty-dark-1440.webp", // "Nothing in Important."
}
// Real Full Veo 3.1 1080p->540p 6s 24fps intra-frame (-g 1) locked-off security camera clips.
export const CLIP_FILES = {
  porch: "porch_cam.mp4",
  hallway: "hallway_live.mp4",
  chaos: "hallway_chaos.mp4",
}

// Row geometry of the inbox captures, as fractions of the frame (2160x1350 and 1440x900 share it).
const ROW_H = 0.0444
const ROW0 = 0.196
const LIST_R = 0.8056
const rowY = (i) => ROW0 + i * ROW_H
const rowRect = (i) => [0.011, rowY(i) - 0.0224, 0.794, rowY(i) + 0.0224]
const TOAST = { x: 0.2575, y: 0.9176, w: 0.291, h: 0.0512 }

const ok = (im) => !!(im && ((im.videoWidth > 0 && im.readyState >= 2) || (im.complete && im.naturalWidth > 0)))
function blit(ctx, im, sx0, sy0, sx1, sy1, dx0, dy0, w, h) {
  if (!ok(im)) return
  const iw = im.naturalWidth
  const ih = im.naturalHeight
  ctx.drawImage(im, sx0 * iw, sy0 * ih, (sx1 - sx0) * iw, (sy1 - sy0) * ih, dx0 * w, dy0 * h, (sx1 - sx0) * w, (sy1 - sy0) * h)
}
function full(ctx, im, w, h) {
  if (ok(im)) ctx.drawImage(im, 0, 0, w, h)
}
function fillN(ctx, x0, y0, x1, y1, color, w, h) {
  ctx.fillStyle = color
  ctx.fillRect(x0 * w, y0 * h, (x1 - x0) * w, (y1 - y0) * h)
}
const maskToast = (ctx, w, h) => fillN(ctx, 0.252, 0.91, 0.554, 0.978, BG, w, h)

// Crypt's own selection: #232323 under the text. "lighten" puts it behind the glyphs exactly like the app does.
function selectRow(ctx, y, w, h) {
  ctx.save()
  ctx.globalCompositeOperation = "lighten"
  ctx.fillStyle = "#232323"
  rr(ctx, 0.011 * w, (y - 0.0224) * h, 0.783 * w, 0.0448 * h, 0.0055 * w)
  ctx.fill()
  ctx.restore()
}
// Clear a baked-in selection by laying the same row, unselected, from another capture over it.
function unselect(ctx, src, dRow, sRow, w, h) {
  fillN(ctx, 0.004, rowY(dRow) - 0.0232, LIST_R - 0.004, rowY(dRow) + 0.0232, BG, w, h)
  blit(ctx, src, 0, rowY(sRow) - 0.0215, LIST_R - 0.004, rowY(sRow) + 0.0215, 0, rowY(dRow) - 0.0215, w, h)
}

export function clipTimesAt(t) {
  // Returns desired playback time (0..5.92s) for each 6s Veo 3.1 clip, or null when inactive.
  let porch = null
  if (t >= T.openNew && t < V2_AT) {
    porch = t < T.v1 ? 0.05 : clamp(t - T.v1, 0, 5.92)
  }
  let hallway = null
  if (t >= T.v2 && t < T.chaos + 0.15) {
    hallway = clamp(t - V2_AT, 0, 5.92)
  }
  let chaos = null
  if (t >= T.chaos - 0.1 && t < T.snap) {
    chaos = clamp(t - T.chaos, 0, 5.92)
  }
  return { porch, hallway, chaos }
}

function drawSheetFrame(ctx, media, _f, dx, dy, dw, dh) {
  if (!ok(media)) return
  const sw = media.videoWidth || media.naturalWidth
  const sh = media.videoHeight || media.naturalHeight
  ctx.drawImage(media, 0, 0, sw, sh, dx, dy, dw, dh)
}

const LUNCH_REPLY = WORDS.slice(10, 14).map((w) => [w[0], w[1], w[2]]) // Ramen at 12:30 works.

// The real "Reply to Marcus Bell" field, focused and typed into as he says it.
function drawComposer(ctx, t, w, h) {
  const a = ss(T.type1 - 0.32, T.type1 - 0.1, t)
  if (a <= 0) return
  ctx.save()
  ctx.globalAlpha *= a
  fillN(ctx, 0.146, 0.352, 0.66, 0.398, BG, w, h)
  rr(ctx, 0.1435 * w, 0.3505 * h, 0.5165 * w, 0.0485 * h, 0.0045 * w)
  ctx.fillStyle = "#141415"
  ctx.fill()
  ctx.lineWidth = 1
  ctx.strokeStyle = "rgba(255,255,255,0.2)"
  ctx.stroke()
  const fs = 0.0101 * w
  font(ctx, 400, fs)
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  const fullText = joined(LUNCH_REPLY)
  const { n, active } = typedCount(LUNCH_REPLY, t)
  const text = fullText.slice(0, n)
  const x = 0.1525 * w
  const y = 0.3747 * h
  ctx.fillStyle = text ? "#ededeb" : "rgba(243,243,241,0.38)"
  ctx.fillText(text || "Reply to Marcus Bell", x, y)
  const tw = text ? ctx.measureText(text).width : 0
  if (tw > 0) {
    ctx.fillStyle = rgba(ACCENT, 0.75 * (1 - ss(6.15, 6.5, t)))
    ctx.fillRect(x, y + fs * 0.82, tw, Math.max(1, 0.0012 * w))
  }
  if (active || (t * 2.2) % 1 < 0.62) {
    ctx.fillStyle = "#f3f3f1"
    ctx.fillRect(x + tw + (tw ? 1.5 : 0), y - fs * 0.62, Math.max(1, 0.0012 * w), fs * 1.24)
  }
  font(ctx, 400, fs * 0.92)
  ctx.fillStyle = "rgba(243,243,241,0.36)"
  ctx.textAlign = "right"
  ctx.fillText("⌘↵ Send", 0.6495 * w, y)
  ctx.restore()
}

// "Nice gray shirt.": a tiny photo of someone at a desk, from behind, taken from the doorway.
// Painted once at 64 x 40 and drawn up so it reads as a soft, blurred phone shot. Static, so deterministic.
let photoCanvas = null
function shirtPhoto() {
  if (photoCanvas || typeof document === "undefined") return photoCanvas
  const c = document.createElement("canvas")
  c.width = 64
  c.height = 40
  const g = c.getContext("2d")
  if (!g) return null
  const bg = g.createLinearGradient(0, 0, 0, 40)
  bg.addColorStop(0, "#0b0d12")
  bg.addColorStop(1, "#040405")
  g.fillStyle = bg
  g.fillRect(0, 0, 64, 40)
  const mg = g.createRadialGradient(36, 14, 2, 36, 14, 28)
  mg.addColorStop(0, "rgba(150,185,255,0.7)")
  mg.addColorStop(0.35, "rgba(70,100,170,0.32)")
  mg.addColorStop(1, "rgba(0,0,0,0)")
  g.fillStyle = mg
  g.fillRect(0, 0, 64, 40)
  g.fillStyle = "rgba(205,220,255,0.86)"
  g.fillRect(26, 7, 21, 13)
  g.fillStyle = "#141417"
  g.beginPath()
  g.ellipse(35, 19, 5.2, 6.2, 0, 0, Math.PI * 2)
  g.fill()
  const sh = g.createLinearGradient(0, 24, 0, 40)
  sh.addColorStop(0, "#7a7b80")
  sh.addColorStop(1, "#38393d")
  g.fillStyle = sh
  g.beginPath()
  g.moveTo(20, 40)
  g.quadraticCurveTo(21, 27, 35, 25.5)
  g.quadraticCurveTo(49, 27, 50, 40)
  g.closePath()
  g.fill()
  g.fillStyle = "rgba(0,0,0,0.8)"
  g.fillRect(0, 0, 10, 40)
  g.fillStyle = "rgba(0,0,0,0.5)"
  g.fillRect(10, 0, 2, 40)
  for (let i = 0; i < 140; i++) {
    g.fillStyle = hash(i * 0.37) > 0.5 ? "rgba(255,255,255,0.06)" : "rgba(0,0,0,0.18)"
    g.fillRect(Math.floor(hash(i * 1.3 + 2) * 64), Math.floor(hash(i * 2.1 + 5) * 40), 1, 1)
  }
  photoCanvas = c
  return c
}

// Three messages from nobody, laid into Crypt's own thread view (the Lunch? capture, its text wiped).
const UNKNOWN = {
  porchLight: { title: "You left the porch light on.", history: [] },
  shirt: { title: "Nice gray shirt.", photo: true, history: [["You left the porch light on.", "now"]] },
  behind: {
    title: "Look behind you.",
    video: true,
    history: [
      ["Nice gray shirt.", "now"],
      ["You left the porch light on.", "now"],
    ],
  },
}
const attachCard = (w, h) => ({ x: 0.1525 * w, y: 0.298 * h, w: 0.25 * w, h: 0.06 * w })
function attachThumb(w, h) {
  const c = attachCard(w, h)
  const p = 0.005 * w
  const th = c.h - 2 * p
  return { x: c.x + p, y: c.y + p, w: (th * 16) / 9, h: th }
}
const photoRect = (w, h) => ({ x: 0.1525 * w, y: 0.298 * h, w: 0.16 * w, h: 0.1 * w })

function drawSidebarUnknown(ctx, w, h, history) {
  fillN(ctx, 0.806, 0.084, 0.999, 0.3, SIDE, w, h)
  const fs = 0.0104 * w
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  font(ctx, 600, fs)
  ctx.fillStyle = "#f3f3f1"
  ctx.fillText("unknown", 0.819 * w, 0.109 * h)
  history.forEach(([title, time], i) => {
    const y = (0.185 + i * 0.035) * h
    font(ctx, 400, fs)
    ctx.textAlign = "left"
    ctx.fillStyle = "rgba(243,243,241,0.86)"
    ctx.fillText(ellipsize(ctx, title, 0.13 * w), 0.819 * w, y)
    ctx.textAlign = "right"
    ctx.fillStyle = GRAY
    ctx.fillText(time, 0.986 * w, y)
  })
}

function drawUnknownThread(ctx, key, w, h, IM) {
  const th = UNKNOWN[key]
  full(ctx, IM.openLast, w, h)
  fillN(ctx, 0.14, 0.096, 0.7, 0.42, BG, w, h)
  drawSidebarUnknown(ctx, w, h, th.history)
  const fs = 0.0104 * w
  const x = 0.1525 * w
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  font(ctx, 700, 0.0183 * w)
  ctx.fillStyle = "#f3f3f1"
  ctx.fillText(th.title, x, 0.1333 * h)
  font(ctx, 400, fs)
  ctx.fillStyle = GRAY
  ctx.fillText("Important", x, 0.172 * h)
  const sy = 0.248 * h
  ctx.fillStyle = DOT
  ctx.beginPath()
  ctx.arc(0.1458 * w, sy, 0.0021 * w, 0, Math.PI * 2)
  ctx.fill()
  font(ctx, 600, fs)
  ctx.fillStyle = "#f3f3f1"
  ctx.fillText("unknown", x, sy)
  font(ctx, 400, fs)
  ctx.fillStyle = GRAY
  ctx.textAlign = "right"
  ctx.fillText("Just now", 0.6525 * w, sy)
  ctx.textAlign = "left"
  ctx.fillText("to me", x, 0.272 * h)
  const cw = ctx.measureText("to me").width
  ctx.strokeStyle = GRAY
  ctx.lineWidth = Math.max(1, 0.0009 * w)
  ctx.beginPath()
  ctx.moveTo(x + cw + 0.005 * w, 0.27 * h)
  ctx.lineTo(x + cw + 0.0068 * w, 0.2735 * h)
  ctx.lineTo(x + cw + 0.0086 * w, 0.27 * h)
  ctx.stroke()

  let bottom = 0.335 * h
  if (th.photo) {
    const r = photoRect(w, h)
    ctx.save()
    rr(ctx, r.x, r.y, r.w, r.h, 0.004 * w)
    ctx.fillStyle = "#08080a"
    ctx.fill()
    ctx.clip()
    const pc = shirtPhoto()
    if (pc) ctx.drawImage(pc, r.x, r.y, r.w, r.h)
    ctx.restore()
    rr(ctx, r.x + 0.5, r.y + 0.5, r.w - 1, r.h - 1, 0.004 * w)
    ctx.strokeStyle = "rgba(255,255,255,0.09)"
    ctx.lineWidth = 1
    ctx.stroke()
    font(ctx, 400, 0.0088 * w)
    ctx.fillStyle = GRAY
    ctx.fillText("IMG_0413.HEIC", r.x, r.y + r.h + 0.011 * w)
    bottom = r.y + r.h + 0.02 * w
  }
  if (th.video) {
    const c = attachCard(w, h)
    rr(ctx, c.x, c.y, c.w, c.h, 0.0045 * w)
    ctx.fillStyle = "#18181a"
    ctx.fill()
    ctx.strokeStyle = "rgba(255,255,255,0.1)"
    ctx.lineWidth = 1
    ctx.stroke()
    const tb = attachThumb(w, h)
    ctx.save()
    rr(ctx, tb.x, tb.y, tb.w, tb.h, 0.003 * w)
    ctx.fillStyle = "#000"
    ctx.fill()
    ctx.clip()
    drawSheetFrame(ctx, IM.porch, 0, tb.x, tb.y, tb.w, tb.h)
    ctx.fillStyle = "rgba(0,0,0,0.3)"
    ctx.fillRect(tb.x, tb.y, tb.w, tb.h)
    ctx.restore()
    playGlyph(ctx, tb.x + tb.w / 2, tb.y + tb.h / 2, tb.h * 0.32, "rgba(255,255,255,0.85)")
    const tx = tb.x + tb.w + 0.012 * w
    font(ctx, 600, fs)
    ctx.fillStyle = "#f3f3f1"
    ctx.fillText("porch_cam.mp4", tx, c.y + c.h * 0.36)
    font(ctx, 400, 0.0092 * w)
    ctx.fillStyle = GRAY
    ctx.fillText("4.2 MB · Video", tx, c.y + c.h * 0.68)
    bottom = c.y + c.h + 0.012 * w
  }
  const ry = Math.max(0.3747 * h, bottom + 0.03 * h)
  font(ctx, 400, 0.0101 * w)
  ctx.textAlign = "left"
  ctx.fillStyle = "rgba(243,243,241,0.42)"
  ctx.fillText("Reply to unknown", x, ry)
  ctx.textAlign = "right"
  ctx.fillStyle = "rgba(243,243,241,0.36)"
  ctx.fillText("R", 0.649 * w, ry)
}

// The inbox after Lunch, Flaky and Q1 are done, rebuilt from real rows of the untouched capture.
function drawList(ctx, t, w, h, IM, menuDone) {
  full(ctx, IM.openFirst, w, h)
  fillN(ctx, 0.812, 0.085, 0.999, 0.152, SIDE, w, h)
  fillN(ctx, 0, rowY(1) - 0.0232, LIST_R, 1, BG, w, h)
  blit(ctx, IM.openFirst, 0, rowY(2) - 0.0222, LIST_R, rowY(2) + 0.0222, 0, rowY(1) - 0.0222, w, h)
  if (!menuDone) {
    blit(ctx, IM.openFirst, 0, rowY(5) - 0.0222, LIST_R, 1, 0, rowY(2) - 0.0222, w, h)
    const y = t < T.menu ? rowY(2) : lerp(rowY(2), rowY(5), easeInOut((t - T.menu) / 0.26))
    selectRow(ctx, y, w, h)
  } else {
    blit(ctx, IM.openFirst, 0, rowY(5) - 0.0222, LIST_R, rowY(8) - 0.0222, 0, rowY(2) - 0.0222, w, h)
    blit(ctx, IM.openFirst, 0, rowY(9) - 0.0222, LIST_R, 1, 0, rowY(5) - 0.0222, w, h)
    selectRow(ctx, rowY(5), w, h)
  }
}

function drawNewRow(ctx, y, w, h) {
  const fs = 0.0104 * w
  const cy = y * h
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  ctx.fillStyle = DOT
  ctx.beginPath()
  ctx.arc(0.0292 * w, cy, 0.0021 * w, 0, Math.PI * 2)
  ctx.fill()
  font(ctx, 700, fs)
  ctx.fillStyle = "#f3f3f1"
  ctx.fillText("unknown", 0.0417 * w, cy)
  font(ctx, 500, fs)
  ctx.fillText("Look behind you.", 0.1975 * w, cy)
  const sw = ctx.measureText("Look behind you.").width
  font(ctx, 400, fs)
  ctx.fillStyle = "#8c8b90"
  ctx.fillText("porch_cam.mp4", 0.1975 * w + sw + 0.0067 * w, cy)
  clipIcon(ctx, 0.7045 * w, cy, 0.012 * w, "rgba(243,243,241,0.55)")
  ctx.fillStyle = "#d6d6d4"
  ctx.textAlign = "right"
  ctx.fillText("now", 0.7817 * w, cy)
}

// One thread left; then, back online, one new message slides in above it.
function drawSweep(ctx, t, w, h, IM) {
  full(ctx, IM.sweep, w, h)
  maskToast(ctx, w, h)
  if (t < T.online) return
  const k = easeOut((t - T.online) / 0.34)
  fillN(ctx, 0.004, rowY(0) - 0.0232, LIST_R - 0.004, rowY(1) + 0.0232, BG, w, h)
  const sy = lerp(rowY(0), rowY(1), k)
  blit(ctx, IM.openFirst, 0, rowY(0) - 0.0215, LIST_R - 0.004, rowY(0) + 0.0215, 0, sy - 0.0215, w, h)
  ctx.save()
  ctx.globalAlpha *= ss(T.online + 0.06, T.online + 0.32, t)
  drawNewRow(ctx, rowY(0) - (1 - k) * 0.018, w, h)
  ctx.restore()
  const selY = t < T.select ? sy : lerp(rowY(1), rowY(0), easeInOut((t - T.select) / 0.26))
  selectRow(ctx, selY, w, h)
  if (t >= T.select) drawSidebarUnknown(ctx, w, h, UNKNOWN.behind.history)
}

function drawView(ctx, key, t, w, h, IM) {
  switch (key) {
    case "openFirst":
      full(ctx, IM.openFirst, w, h)
      break
    case "lunch":
      full(ctx, IM.openLast, w, h)
      drawComposer(ctx, t, w, h)
      break
    case "sending":
      full(ctx, IM.reply1, w, h)
      break
    case "done1":
      full(ctx, IM.done1, w, h)
      if (t >= T.nextFlaky) {
        unselect(ctx, IM.openFirst, 1, 2, w, h)
        selectRow(ctx, lerp(rowY(1), rowY(3), easeInOut((t - T.nextFlaky) / 0.26)), w, h)
      }
      break
    case "flaky":
      full(ctx, IM.rapid, w, h)
      maskToast(ctx, w, h)
      break
    case "q1":
      full(ctx, IM.q1, w, h)
      maskToast(ctx, w, h)
      break
    case "porchLight":
    case "shirt":
    case "behind":
      drawUnknownThread(ctx, key, w, h, IM)
      break
    case "list2":
      drawList(ctx, t, w, h, IM, false)
      break
    case "list3":
      drawList(ctx, t, w, h, IM, true)
      break
    case "sweep":
      drawSweep(ctx, t, w, h, IM)
      break
    case "empty":
      full(ctx, IM.empty, w, h)
      break
  }
}

const VIEWS = [
  [-Infinity, "openFirst", 0],
  [T.openLunch, "lunch", 0.08],
  [T.send1 + 0.06, "sending", 0.06],
  [T.done1 + 0.03, "done1", 0.06],
  [T.openFlaky, "flaky", 0.08],
  [T.done2 + 0.03, "porchLight", 0.1],
  [T.done3 + 0.03, "q1", 0.08],
  [T.done4 + 0.03, "shirt", 0.1],
  [T.done5 + 0.03, "list2", 0.06],
  [T.done6 + 0.03, "list3", 0.06],
  [T.done7 + 0.03, "sweep", 0.06],
  [T.openNew, "behind", 0.1],
  [T.snap, "empty", 0], // inbox zero, for real this time
]

function drawViews(ctx, t, w, h, IM) {
  let i = 0
  while (i + 1 < VIEWS.length && t >= VIEWS[i + 1][0]) i++
  const [at, key, fade] = VIEWS[i]
  const k = fade > 0 ? clamp((t - at) / fade, 0, 1) : 1
  if (k < 1 && i > 0) {
    drawView(ctx, VIEWS[i - 1][1], t, w, h, IM)
    ctx.save()
    ctx.globalAlpha *= k
    drawView(ctx, key, t, w, h, IM)
    ctx.restore()
  } else {
    drawView(ctx, key, t, w, h, IM)
  }
}

// ───────────────────────────── overlays inside the mail pane ─────────────────────────────

const RINGS = [
  { a: T.marcus, b: T.openLunch - 0.03, to: rowRect(1) },
  { a: T.nextFlaky, b: T.openFlaky - 0.04, from: rowRect(1), to: rowRect(3) },
  { a: T.menu, b: T.done6 - 0.03, from: rowRect(2), to: rowRect(5) },
  { a: 47.7, b: T.done7 - 0.03, to: rowRect(5) },
  { a: T.select, b: T.openNew - 0.03, from: rowRect(1), to: rowRect(0) },
]

function drawRings(ctx, t, w, h, u) {
  for (const r of RINGS) {
    if (t < r.a || t > r.b) continue
    const al = ss(r.a, r.a + 0.1, t) * (1 - ss(r.b - 0.12, r.b, t))
    const k = r.from ? easeInOut((t - r.a) / 0.26) : 1
    const q = r.from ? r.from.map((v, i) => lerp(v, r.to[i], k)) : r.to
    const x = q[0] * w
    const y = q[1] * h
    const rw = (q[2] - q[0]) * w
    const rh = (q[3] - q[1]) * h
    ctx.save()
    rr(ctx, x - 3 * u, y - 3 * u, rw + 6 * u, rh + 6 * u, 8 * u)
    ctx.lineWidth = 4 * u
    ctx.strokeStyle = rgba(WHITE, 0.06 * al)
    ctx.stroke()
    rr(ctx, x - 0.5, y - 0.5, rw + 1, rh + 1, 6 * u)
    ctx.lineWidth = 1.25
    ctx.strokeStyle = rgba(WHITE, 0.42 * al)
    ctx.stroke()
    ctx.restore()
  }
}

const TOASTS = [
  { a: T.done2 + 0.03, b: 25.6, out: 0.3, sub: "Flaky sync test on CI" },
  { a: T.done3 + 0.03, b: T.done4 + 0.03, out: 0.05, sub: "You left the porch light on." },
  { a: T.done4 + 0.03, b: 36.2, out: 0.3, sub: "Q1 planning doc, your section" },
  { a: T.done5 + 0.03, b: 44.6, out: 0.3, sub: "Nice gray shirt." },
  { a: T.done6 + 0.03, b: T.done7 + 0.03, out: 0.05, sub: "Wren & Fox menu boards" },
  { a: T.done7 + 0.03, b: 51.4, out: 0.3, sub: "Climbing gym membership" },
]

// Same geometry, colors and parts as the real Crypt toast in the captures.
function drawToasts(ctx, t, w, h) {
  for (const q of TOASTS) {
    if (t < q.a || t > q.b) continue
    const kin = easeOut((t - q.a) / 0.2)
    const al = kin * (1 - ss(q.b - q.out, q.b, t))
    const x = TOAST.x * w
    const bw = TOAST.w * w
    const bh = TOAST.h * h
    const y = TOAST.y * h + (1 - kin) * bh * 0.45
    const fs = 0.0101 * w
    ctx.save()
    ctx.globalAlpha *= al
    maskToast(ctx, w, h)
    rr(ctx, x, y, bw, bh, bh * 0.2)
    ctx.fillStyle = "#1e1e20"
    ctx.fill()
    ctx.lineWidth = 1
    ctx.strokeStyle = "#2f2e31"
    ctx.stroke()
    const cy = y + bh * 0.5
    archiveIcon(ctx, 0.2731 * w, cy, 0.0082 * w, "rgba(243,243,241,0.7)")
    ctx.textBaseline = "middle"
    ctx.textAlign = "left"
    font(ctx, 600, fs)
    ctx.fillStyle = "#f3f3f1"
    const tx = 0.2855 * w
    ctx.fillText("Marked done", tx, cy)
    const sx = tx + ctx.measureText("Marked done").width + 0.0072 * w
    font(ctx, 400, fs)
    ctx.fillStyle = GRAY
    ctx.fillText(ellipsize(ctx, q.sub, 0.487 * w - sx), sx, cy)
    font(ctx, 600, fs)
    ctx.fillStyle = "#f3f3f1"
    ctx.fillText("Undo", 0.496 * w, cy)
    rr(ctx, 0.5265 * w, cy - 0.0085 * w, 0.012 * w, 0.017 * w, 0.0025 * w)
    ctx.fillStyle = "#323234"
    ctx.fill()
    font(ctx, 500, fs * 0.8)
    ctx.fillStyle = "#9b9a9e"
    ctx.textAlign = "center"
    ctx.fillText("Z", 0.5325 * w, cy + 0.5)
    const prog = 1 - clamp((t - q.a) / 5, 0, 1)
    rr(ctx, 0.2665 * w, y + bh * 0.9, 0.236 * w * prog, Math.max(1.5, 0.0019 * h), 2)
    ctx.fillStyle = "#545356"
    ctx.fill()
    ctx.restore()
  }
}

// Wi-Fi drops: one quiet, muted pill on the frame. Nothing else needs saying.
function drawOffline(ctx, t, w, h, u) {
  if (t < T.wifi || t > T.online + 0.3) return
  const a = ss(T.wifi + 0.08, T.wifi + 0.32, t) * (1 - ss(T.online, T.online + 0.25, t))
  if (a <= 0.001) return
  font(ctx, 500, 11 * u)
  const label = "Offline"
  const tw = ctx.measureText(label).width
  const icon = 10 * u
  const pw = tw + icon + 26 * u
  const ph = 21 * u
  const cx = 0.4 * w
  const cy = 0.064 * h
  ctx.save()
  ctx.globalAlpha *= a
  rr(ctx, cx - pw / 2, cy - ph / 2, pw, ph, ph / 2)
  ctx.fillStyle = "rgba(255,255,255,0.05)"
  ctx.fill()
  ctx.lineWidth = 1
  ctx.strokeStyle = "rgba(255,255,255,0.1)"
  ctx.stroke()
  wifiIcon(ctx, cx - pw / 2 + 10 * u + icon / 2, cy - 1 * u, icon, "rgba(243,243,241,0.5)", true)
  ctx.fillStyle = "rgba(243,243,241,0.62)"
  ctx.textAlign = "left"
  ctx.textBaseline = "middle"
  ctx.fillText(label, cx - pw / 2 + 16 * u + icon, cy + 0.5)
  ctx.restore()
}

function keyWindow(i) {
  const k = KEYS[i]
  const next = KEYS[i + 1]
  const end = next ? Math.min(k.at + 0.85, next.at - 0.22) : k.at + 0.85
  return [k.at - 0.2, end]
}
const keySize = (w) => clamp(44 * (w / 1000), 26, 52)

function drawKeycaps(ctx, t, w, h) {
  for (let i = 0; i < KEYS.length; i++) {
    const [a, b] = keyWindow(i)
    if (t < a || t > b) continue
    const key = KEYS[i]
    const appear = easeOut((t - a) / 0.14)
    const alpha = appear * (1 - ss(b - 0.16, b, t)) * 0.92
    const d = t - key.at
    const press = d < 0 ? 0 : d < 0.05 ? d / 0.05 : 1 - clamp((d - 0.1) / 0.12, 0, 1)
    const s = keySize(w)
    const capW = key.cap.length > 1 ? s * 1.55 : s
    font(ctx, 500, s * 0.34)
    const lw = ctx.measureText(key.label).width
    const plateW = capW + lw + s * 0.95
    const plateH = s * 1.5
    const px = w - 0.024 * w - plateW
    const py = h - 0.028 * w - plateH
    const sc = lerp(1.18, 1, appear)
    ctx.save()
    ctx.globalAlpha *= alpha
    ctx.translate(px + plateW / 2, py + plateH / 2)
    ctx.scale(sc, sc)
    ctx.translate(-plateW / 2, -plateH / 2)
    rr(ctx, 0, 0, plateW, plateH, s * 0.3)
    ctx.fillStyle = "rgba(10,10,12,0.9)"
    ctx.fill()
    ctx.lineWidth = 1
    ctx.strokeStyle = "rgba(255,255,255,0.13)"
    ctx.stroke()
    ctx.textAlign = "left"
    ctx.textBaseline = "middle"
    ctx.fillStyle = "rgba(243,243,241,0.72)"
    ctx.fillText(key.label, s * 0.36, plateH / 2 + 0.5)
    const cx = plateW - s * 0.25 - capW
    const cy = (plateH - s) / 2
    const lip = s * 0.1
    const down = lip * press
    rr(ctx, cx, cy + lip, capW, s - lip, s * 0.2)
    ctx.fillStyle = "#050506"
    ctx.fill()
    rr(ctx, cx, cy + down, capW, s - lip, s * 0.2)
    const g = ctx.createLinearGradient(0, cy + down, 0, cy + down + s - lip)
    g.addColorStop(0, press > 0.5 ? "#1b1b20" : "#25252b")
    g.addColorStop(1, "#141418")
    ctx.fillStyle = g
    ctx.fill()
    const fl = d >= 0 ? decay(t, key.at, 7) : 0
    ctx.strokeStyle = rgba(WHITE, 0.26 + 0.5 * fl)
    ctx.stroke()
    font(ctx, 600, s * 0.4, MONO)
    ctx.textAlign = "center"
    ctx.fillStyle = "#f3f3f1"
    ctx.fillText(key.cap, cx + capW / 2, cy + down + (s - lip) / 2 + 0.5)
    ctx.restore()
  }
}

// ───────────────────────────── OpenCode, the voice in the drawer ─────────────────────────────

// A calm row of bars. OpenCode's own voice lights it cyan; Ryan's voice (when it's listening) shows faint and white.
function drawWave(ctx, x, cy, ww, hh, t, bars, listen, alpha = 1, gain = 1, hold = 0) {
  const gap = ww / bars
  const bw = Math.max(1, gap * 0.5)
  const fb = Math.floor(t * 18)
  for (let i = 0; i < bars; i++) {
    const d = Math.abs(i - (bars - 1) / 2) / ((bars - 1) / 2)
    const tt = t - d * 0.1
    const who = speakerAt(tt)
    // hold > 0 keeps the recent peak, so a quiet voice still reads as speech.
    let e = envAt(tt)
    for (let j = 1; j <= 4 && hold > 0; j++) e = Math.max(e, envAt(tt - (hold * j) / 4))
    const idle = 0.08 + 0.05 * Math.sin(t * 2.2 + i * 0.6)
    let amp = idle
    let col = rgba(CYAN, 0.36 * alpha)
    if (who === "opencode") {
      amp = Math.max(idle, e * gain * (1.7 - 0.9 * d) * (0.7 + 0.45 * hash(i * 3.7 + fb)))
      col = rgba(CYAN, 0.95 * alpha)
    } else if (who === "ryan" && listen) {
      amp = Math.max(idle, e * (1.2 - 0.7 * d) * (0.7 + 0.4 * hash(i * 2.3 + fb)))
      col = rgba(INK, 0.4 * alpha)
    }
    const bh = clamp(amp, 0.06, 1) * hh
    rr(ctx, x + i * gap + (gap - bw) / 2, cy - bh / 2, bw, bh, bw / 2)
    ctx.fillStyle = col
    ctx.fill()
  }
}

const OC1 = {
  inAt: T.ocIn,
  outAt: T.done2 + 0.05,
  chip: "Flaky sync test on CI",
  heard: wordsBetween(RYAN_WORDS, 13.27, 14.3), // can you take a look at this?
  lines: [
    { at: 15.03, text: "Investigating retry loop…", until: 15.913 },
    { at: 15.913, text: "Race condition in retry loop" },
    { at: 17.963, text: "Patching retry loop…", until: T.ocOk },
    { at: T.ocOk, text: "Patched race condition · Pushed to CI", ok: true },
  ],
}
const OC2 = {
  inAt: T.oc2,
  outAt: T.v2 + 0.15,
  chip: "porch_cam.mp4",
  heard: wordsBetween(RYAN_WORDS, 61.5, 62.5), // What am I looking at?
  lines: [
    { at: 63.252, text: "Checking EXIF metadata…", until: 66.158 },
    { at: 66.158, k: "EXIF · LOCATION", v: "BACK PORCH" },
    { at: 67.461, k: "RECORDED", v: "90 SECONDS AGO" },
    { at: 71.308, k: "ROUTER STATUS", v: "UNPLUGGED", v2: " (HALLWAY)", at2: 72.631 },
    { at: 78.1, k: "SYNC", v: "LOCAL NETWORK PEER" },
    { at: 80.485, k: "SIGNAL", v: "−18 dBm · INSIDE HOUSE" },
  ],
}

function drawerRect(D, w, h, u) {
  const dh = (56 + D.lines.length * 19) * u
  return { x: 0.1228 * w, y: 0.962 * h - dh, w: 0.56 * w, h: dh }
}

function chip(ctx, x, cy, label, u) {
  font(ctx, 500, 10.5 * u, MONO)
  const pw = ctx.measureText(label).width + 16 * u
  const ph = 19 * u
  rr(ctx, x, cy - ph / 2, pw, ph, 5 * u)
  ctx.fillStyle = "rgba(255,255,255,0.05)"
  ctx.fill()
  ctx.lineWidth = 1
  ctx.strokeStyle = "rgba(255,255,255,0.11)"
  ctx.stroke()
  ctx.fillStyle = "rgba(243,243,241,0.66)"
  ctx.textAlign = "left"
  ctx.textBaseline = "middle"
  ctx.fillText(label, x + 8 * u, cy + 0.5)
  return pw
}

function drawDrawer(ctx, D, t, w, h, u) {
  if (t < D.inAt || t > D.outAt + 0.3) return
  const kin = easeOut((t - D.inAt) / 0.34)
  const kout = ss(D.outAt, D.outAt + 0.28, t)
  const a = kin * (1 - kout)
  if (a <= 0.001) return
  const R = drawerRect(D, w, h, u)
  const y = R.y + (1 - kin) * 0.12 * h + kout * 0.08 * h
  const who = speakerAt(t)
  const speaking = who === "opencode"
  const talk = smoothEnv(ocEnvAt, t)
  ctx.save()
  ctx.globalAlpha *= a
  rr(ctx, R.x, y, R.w, R.h, 12 * u)
  ctx.fillStyle = "rgba(10,11,13,0.97)"
  ctx.fill()
  ctx.lineWidth = 1
  ctx.strokeStyle = "rgba(255,255,255,0.11)"
  ctx.stroke()
  if (talk > 0.01) {
    const g = ctx.createLinearGradient(R.x, 0, R.x + R.w, 0)
    g.addColorStop(0, rgba(CYAN, 0))
    g.addColorStop(0.5, rgba(CYAN, 0.6 * clamp(talk * 1.6, 0, 1)))
    g.addColorStop(1, rgba(CYAN, 0))
    ctx.fillStyle = g
    ctx.fillRect(R.x + 14 * u, y, R.w - 28 * u, Math.max(1, 1.2 * u))
  }
  const px = R.x + 16 * u
  const hy = y + 19 * u
  ctx.fillStyle = rgba(CYAN, speaking ? 0.95 : 0.45 + 0.2 * Math.sin(t * 3))
  ctx.beginPath()
  ctx.arc(px + 3 * u, hy, 3 * u, 0, Math.PI * 2)
  ctx.fill()
  font(ctx, 600, 12 * u, MONO)
  ctx.textAlign = "left"
  ctx.textBaseline = "middle"
  ctx.fillStyle = "#f3f3f1"
  ctx.fillText("OpenCode", px + 13 * u, hy)
  const cx = px + 13 * u + ctx.measureText("OpenCode").width + 10 * u
  chip(ctx, cx, hy, D.chip, u)
  const ww = 104 * u
  const wx = R.x + R.w - 16 * u - ww
  drawWave(ctx, wx, hy, ww, 18 * u, t, 21, true)
  const last = D.lines[D.lines.length - 1]
  const state = speaking ? "Speaking" : who === "ryan" ? "Listening" : last.ok && t >= last.at ? "Done" : "Ready"
  font(ctx, 500, 10.5 * u, MONO)
  ctx.textAlign = "right"
  ctx.fillStyle = rgba(INK, 0.42)
  ctx.fillText(state, wx - 10 * u, hy)
  ctx.fillStyle = "rgba(255,255,255,0.07)"
  ctx.fillRect(R.x + 1, y + 36 * u, R.w - 2, 1)

  const base = y + 52 * u
  const visible = D.lines.filter((ln) => t >= ln.at - 0.04)
  ctx.textAlign = "left"
  if (!visible.length) {
    // What it heard, typed as Ryan says it.
    const heard = joined(D.heard)
    const { n } = typedCount(D.heard, t)
    font(ctx, 400, 11.5 * u, MONO)
    if (n > 0) {
      ctx.fillStyle = rgba(INK, 0.55)
      ctx.fillText("“" + heard.slice(0, n) + (n >= heard.length ? "”" : ""), px + 16 * u, base)
    } else {
      ctx.fillStyle = rgba(INK, 0.3)
      ctx.fillText("Listening…", px + 16 * u, base)
    }
  }
  visible.forEach((ln, i) => {
    const ly = base + i * 19 * u
    const la = ss(ln.at - 0.04, ln.at + 0.14, t)
    const latest = i === visible.length - 1
    ctx.save()
    ctx.globalAlpha *= la
    const sx = px + (1 - la) * 6 * u
    if (latest && speaking && ln.k) {
      ctx.fillStyle = rgba(CYAN, 0.06)
      ctx.fillRect(R.x + 6 * u, ly - 9 * u, R.w - 12 * u, 18 * u)
    }
    if (ln.k) {
      ctx.fillStyle = rgba(CYAN, latest ? 0.9 : 0.45)
      ctx.fillRect(sx + 2 * u, ly - 1.5 * u, 3 * u, 3 * u)
      font(ctx, 500, 10.5 * u, MONO)
      ctx.fillStyle = rgba(INK, 0.44)
      ctx.fillText(ln.k, sx + 16 * u, ly)
      let v = ln.v.slice(0, Math.ceil(ln.v.length * clamp((t - ln.at) / 0.32, 0, 1)))
      if (ln.v2 && t >= ln.at2) v += ln.v2.slice(0, Math.ceil(ln.v2.length * clamp((t - ln.at2) / 0.28, 0, 1)))
      font(ctx, 600, 11.5 * u, MONO)
      ctx.fillStyle = latest ? "#ecf8fa" : "rgba(236,248,250,0.8)"
      ctx.fillText(v, sx + 172 * u, ly)
    } else {
      const working = ln.until !== undefined && t < ln.until
      if (working) spinner(ctx, sx + 4 * u, ly, 4 * u, t, rgba(CYAN, 0.9), 1.4 * u)
      else checkIcon(ctx, sx + 4 * u, ly, 10 * u, rgba(CYAN, ln.ok ? 1 : 0.5))
      font(ctx, ln.ok ? 600 : 500, 11.5 * u, MONO)
      ctx.fillStyle = latest ? "#eef3f4" : rgba(INK, 0.5)
      ctx.fillText(working ? ln.text : ln.text.replace(/…$/, ""), sx + 16 * u, ly)
    }
    ctx.restore()
  })
  ctx.restore()
}

// ───────────────────────────── the attachments, playing ─────────────────────────────

// porch_cam.mp4 plays once at 10 fps, then crawls back and forth over the palm on the glass at 4 fps.
function porchFrame(t) {
  const lt = t - T.v1
  if (lt < 0) return 0
  if (lt < 3.7) return Math.floor(lt * 10)
  const p = Math.floor((lt - 3.7) * 4) % 22
  return p < 11 ? 37 - p : 27 + (p - 11)
}
const V2_AT = T.v2 + 0.12 // a beat of static before the feed resolves

const rectLerp = (a, b, k) => ({ x: lerp(a.x, b.x, k), y: lerp(a.y, b.y, k), w: lerp(a.w, b.w, k), h: lerp(a.h, b.h, k) })
function v1Rect(t, w, h) {
  const big = { x: 0.0825 * w, y: 0.14 * h, w: 0.64 * w, h: 0.36 * w }
  const small = { x: 0.1228 * w, y: 0.118 * h, w: 0.56 * w, h: 0.315 * w }
  let r = rectLerp(attachThumb(w, h), big, easeInOut((t - T.expand) / 0.5))
  if (t >= T.shrink) r = rectLerp(r, small, easeInOut((t - T.shrink) / 0.6))
  return r
}
const v2Rect = (w, h) => ({ x: 0.1 * w, y: 0.17 * h, w: 0.8 * w, h: 0.45 * w })

function drawPlayer(ctx, r, t, o) {
  const ga = ctx.globalAlpha
  const fs = clamp(r.w * 0.021, 8, 13)
  const rad = Math.max(3, r.w * 0.011)
  ctx.save()
  rr(ctx, r.x, r.y, r.w, r.h, rad)
  ctx.fillStyle = "#000"
  ctx.fill()
  ctx.save()
  ctx.clip()
  drawSheetFrame(ctx, o.img, o.frame, r.x, r.y, r.w, r.h)
  if (o.gain > 0) {
    ctx.globalCompositeOperation = "lighter"
    ctx.globalAlpha = ga * o.gain
    drawSheetFrame(ctx, o.img, o.frame, r.x, r.y, r.w, r.h)
    ctx.globalCompositeOperation = "source-over"
    ctx.globalAlpha = ga
  }
  const fb = Math.floor(t * 12)
  if (o.noise > 0.001) {
    const nb = Math.floor(t * 60)
    ctx.fillStyle = rgba(BLACK, 0.7 * o.noise)
    ctx.fillRect(r.x, r.y, r.w, r.h)
    const cell = Math.max(3, r.w / 64)
    for (let i = 0; i < 260; i++) {
      const v = Math.floor(hash(nb * 3.1 + i * 0.77) * 200 + 30)
      ctx.fillStyle = "rgba(" + v + "," + v + "," + v + "," + (0.85 * o.noise).toFixed(3) + ")"
      ctx.fillRect(r.x + hash(nb * 1.7 + i * 2.3) * r.w, r.y + hash(nb * 0.9 + i * 1.1 + 0.4) * r.h, cell * (1 + hash(i + nb) * 3), cell * 0.6)
    }
  }
  // Grain, scanlines, a slow rolling band and a lens vignette: the cheap camera.
  for (let i = 0; i < 90; i++) {
    const gx = hash(fb * 13.1 + i * 1.7) * r.w
    const gy = hash(fb * 7.7 + i * 2.3 + 0.5) * r.h
    const s = (0.6 + hash(i * 0.9 + fb)) * 1.3
    ctx.fillStyle = hash(i * 0.31 + fb * 0.11) > 0.5 ? "rgba(255,255,255,0.09)" : "rgba(0,0,0,0.28)"
    ctx.fillRect(r.x + gx, r.y + gy, s, s)
  }
  ctx.fillStyle = "rgba(0,0,0,0.2)"
  for (let y = 0; y < r.h; y += 3) ctx.fillRect(r.x, r.y + y, r.w, 1)
  const by = r.y + ((t * 0.23) % 1) * (r.h * 1.2) - r.h * 0.1
  const band = ctx.createLinearGradient(0, by - r.h * 0.08, 0, by + r.h * 0.08)
  band.addColorStop(0, "rgba(255,255,255,0)")
  band.addColorStop(0.5, "rgba(255,255,255,0.035)")
  band.addColorStop(1, "rgba(255,255,255,0)")
  ctx.fillStyle = band
  ctx.fillRect(r.x, by - r.h * 0.08, r.w, r.h * 0.16)
  const vg = ctx.createRadialGradient(r.x + r.w / 2, r.y + r.h / 2, r.h * 0.3, r.x + r.w / 2, r.y + r.h / 2, r.w * 0.62)
  vg.addColorStop(0, "rgba(0,0,0,0)")
  vg.addColorStop(1, "rgba(0,0,0,0.5)")
  ctx.fillStyle = vg
  ctx.fillRect(r.x, r.y, r.w, r.h)

  if (o.poster > 0.001) {
    ctx.fillStyle = rgba(BLACK, 0.35 * o.poster)
    ctx.fillRect(r.x, r.y, r.w, r.h)
    const pr = Math.min(r.w, r.h) * 0.12
    ctx.beginPath()
    ctx.arc(r.x + r.w / 2, r.y + r.h / 2, pr, 0, Math.PI * 2)
    ctx.fillStyle = rgba(BLACK, 0.55 * o.poster)
    ctx.fill()
    ctx.lineWidth = 1.2
    ctx.strokeStyle = rgba(WHITE, 0.6 * o.poster)
    ctx.stroke()
    playGlyph(ctx, r.x + r.w / 2 + pr * 0.08, r.y + r.h / 2, pr * 0.9, rgba(WHITE, 0.9 * o.poster))
  }

  if (o.hud > 0.001) {
    ctx.save()
    ctx.globalAlpha = ga * o.hud
    const m = fs * 0.95
    const ty = r.y + m + fs * 0.5
    ctx.textBaseline = "middle"
    const blink = (t * 1.1) % 1 < 0.62
    ctx.fillStyle = rgba(CRIMSON, blink ? 1 : 0.25)
    ctx.beginPath()
    ctx.arc(r.x + m + fs * 0.35, ty, fs * 0.33, 0, Math.PI * 2)
    ctx.fill()
    font(ctx, 700, fs, MONO)
    ctx.textAlign = "left"
    ctx.fillStyle = "rgba(255,255,255,0.86)"
    ctx.fillText(o.live ? "LIVE" : "REC", r.x + m + fs * 1.0, ty + 0.5)
    font(ctx, 500, fs, MONO)
    ctx.textAlign = "right"
    ctx.fillStyle = "rgba(255,255,255,0.82)"
    ctx.fillText(o.stamp, r.x + r.w - m, ty + 0.5)

    // A dark minimal player bar.
    const bh = fs * 2.3
    const bt = r.y + r.h - bh
    const bgr = ctx.createLinearGradient(0, bt - bh * 0.6, 0, r.y + r.h)
    bgr.addColorStop(0, "rgba(0,0,0,0)")
    bgr.addColorStop(1, "rgba(0,0,0,0.78)")
    ctx.fillStyle = bgr
    ctx.fillRect(r.x, bt - bh * 0.6, r.w, bh * 1.6)
    const cy = bt + bh * 0.5
    const gx = r.x + m + fs * 0.4
    if (o.playing) pauseGlyph(ctx, gx, cy, fs * 0.9, "rgba(255,255,255,0.85)")
    else playGlyph(ctx, gx, cy, fs * 0.9, "rgba(255,255,255,0.85)")
    let tx = gx + fs * 1.2
    font(ctx, 500, fs * 0.9, MONO)
    ctx.textAlign = "left"
    if (o.live) {
      ctx.fillStyle = rgba(CRIMSON, 0.95)
      ctx.fillText("● LIVE", tx, cy + 0.5)
      tx += ctx.measureText("● LIVE").width + fs
    } else {
      ctx.fillStyle = "rgba(255,255,255,0.72)"
      ctx.fillText(o.time, tx, cy + 0.5)
      tx += ctx.measureText(o.time).width + fs
    }
    const vx = r.x + r.w - m - fs * 3.4
    const tw = Math.max(10, vx - fs * 0.8 - tx)
    const th = Math.max(1.5, fs * 0.2)
    rr(ctx, tx, cy - th / 2, tw, th, th / 2)
    ctx.fillStyle = "rgba(255,255,255,0.18)"
    ctx.fill()
    const pw = tw * clamp(o.progress, 0, 1)
    rr(ctx, tx, cy - th / 2, pw, th, th / 2)
    ctx.fillStyle = o.live ? rgba(CRIMSON, 0.8) : "rgba(255,255,255,0.85)"
    ctx.fill()
    if (!o.live) {
      ctx.beginPath()
      ctx.arc(tx + pw, cy, th * 1.8, 0, Math.PI * 2)
      ctx.fillStyle = "#fff"
      ctx.fill()
    }
    // The voice is coming out of the clip.
    speakerGlyph(ctx, vx + fs * 0.4, cy, fs * 0.95, "rgba(255,255,255,0.8)")
    for (let i = 0; i < 4; i++) {
      const e = smoothEnv(strangerEnvAt, t - i * 0.05)
      const bhh = Math.max(fs * 0.14, fs * (0.15 + 1.0 * e * (0.7 + 0.3 * hash(i * 2.7 + fb))))
      ctx.fillStyle = rgba(e > 0.02 ? [235, 225, 225] : WHITE, e > 0.02 ? 0.92 : 0.35)
      ctx.fillRect(vx + fs * (1.05 + i * 0.42), cy - bhh / 2, fs * 0.22, bhh)
    }
    ctx.restore()
  }
  ctx.restore()
  rr(ctx, r.x + 0.5, r.y + 0.5, r.w - 1, r.h - 1, rad)
  ctx.lineWidth = 1
  ctx.strokeStyle = o.live ? rgba(CRIMSON, 0.4) : "rgba(255,255,255,0.14)"
  ctx.stroke()
  ctx.restore()
}

function playerHeader(ctx, r, name, meta, metaColor, right, a) {
  const fs = clamp(r.w * 0.02, 8, 12)
  const y = r.y - fs * 1.05
  ctx.save()
  ctx.globalAlpha *= a
  // A dark band under the file line, so the thread behind never reads through it.
  ctx.fillStyle = "rgba(6,6,8,0.96)"
  ctx.fillRect(r.x - fs * 0.6, y - fs * 0.95, r.w + fs * 1.2, fs * 1.9)
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  font(ctx, 600, fs, MONO)
  ctx.fillStyle = "rgba(243,243,241,0.86)"
  ctx.fillText(name, r.x, y)
  const nw = ctx.measureText(name).width
  font(ctx, 500, fs, MONO)
  ctx.fillStyle = metaColor
  ctx.fillText(meta, r.x + nw, y)
  ctx.textAlign = "right"
  ctx.fillStyle = rgba(INK, 0.4)
  ctx.fillText(right, r.x + r.w, y)
  ctx.restore()
}

// "Look behind you.": the attachment opens in place and plays.
function drawLightbox(ctx, t, w, h, IM) {
  if (t < T.expand || t >= T.clean) return
  const kb = ss(T.expand, T.expand + 0.45, t) * chaosK(t)
  ctx.fillStyle = rgba([6, 6, 8], 0.9 * kb)
  ctx.fillRect(0, 0, w, h)
  if (t >= V2_AT) return // the hallway feed covers it; its header would collide
  const r = v1Rect(t, w, h)
  const pt = t < T.v1 ? 0 : clamp(t - T.v1, 0, 6.0)
  const hud = ss(T.expand + 0.3, T.expand + 0.55, t)
  playerHeader(ctx, r, "porch_cam.mp4", " · 4.2 MB", rgba(INK, 0.42), "unknown · Just now", hud)
  drawPlayer(ctx, r, t, {
    img: IM.porch,
    frame: 0,
    gain: 0.08,
    noise: 0,
    poster: 1 - ss(T.v1 - 0.12, T.v1 + 0.12, t),
    hud,
    live: false,
    playing: t >= T.v1 && pt < 5.95,
    stamp: "CAM 02 · BACK PORCH · 02:14:" + pad2(9 + Math.floor(pt)),
    time: "0:0" + Math.min(6, Math.floor(pt)) + " / 0:06",
    progress: clamp(pt / 6.0, 0, 1),
  })
}

// hallway_chaos.mp4, cut to the stranger's lines without a single jump: the red strobe and spray
// section (0-14) rocks back and forth through "What the? Turn the sprinklers off!", he stumbles out
// covering his face (15-29) on "My eyes!", then backs off into the door frame for "I'm leaving."
function chaosFrame(t) {
  const lt = Math.max(0, t - T.chaos)
  if (lt < 2.8) {
    const r = Math.floor(lt * 10) % 28
    return r < 15 ? r : 28 - r
  }
  if (lt < 4.3) return 15 + Math.min(14, Math.floor((lt - 2.8) * 10))
  return Math.max(15, 29 - Math.floor((lt - 4.3) * 7))
}

// hallway_live.mp4: cuts in over everything, live. The figure holds in the door while Ryan begs,
// then the feed switches to the chaos camera when the sprinklers open.
function drawHallway(ctx, t, w, h, IM) {
  if (t < T.v2 || t >= T.snap) return
  ctx.fillStyle = rgba(BLACK, 0.65 * ss(T.v2, T.v2 + 0.08, t))
  ctx.fillRect(0, 0, w, h)
  const base = v2Rect(w, h)
  const pop = 1 + 0.035 * (1 - easeOut((t - T.v2) / 0.14))
  const r = {
    x: base.x + (base.w * (1 - pop)) / 2,
    y: base.y + (base.h * (1 - pop)) / 2,
    w: base.w * pop,
    h: base.h * pop,
  }
  const chaos = t >= T.chaos
  playerHeader(ctx, r, "hallway_live.mp4", chaos ? " · LIVE · ALARM" : " · LIVE", rgba(CRIMSON, 0.9), "unknown · now", 1)
  const lt = Math.max(0, t - V2_AT)
  // The feed switch: a two-frame burst of noise either side of the cut.
  const cut = Math.abs(t - T.chaos) < 0.07 ? 0.85 * (1 - Math.abs(t - T.chaos) / 0.07) : 0
  const secs = 41 + Math.floor(lt)
  drawPlayer(ctx, r, t, {
    img: chaos ? IM.chaos : IM.hallway,
    frame: 0,
    gain: chaos ? 0.06 : 0.12,
    noise: Math.max(1 - ss(V2_AT - 0.02, V2_AT + 0.05, t), cut),
    poster: 0,
    hud: 1,
    live: true,
    playing: true,
    stamp: "CAM 04 · HALLWAY · 02:" + (secs >= 60 ? "16:" + pad2(secs - 60) : "15:" + pad2(secs)),
    time: "",
    progress: 1,
  })
}

// ───────────────────────────── glass ─────────────────────────────

function mulberry32(a) {
  return () => {
    a |= 0
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

// Fixed seeds, built once at load: the same cracks on every frame and every run.
function buildCrack(imp) {
  const rnd = mulberry32(imp.seed * 9973 + 17)
  const fullTurn = imp.a1 === undefined
  const a0 = imp.a0 ?? 0
  const a1 = imp.a1 ?? Math.PI * 2
  const spokes = []
  const subs = []
  for (let i = 0; i < imp.spokes; i++) {
    let a = a0 + (a1 - a0) * ((i + (fullTurn ? rnd() * 0.7 : 0.15 + rnd() * 0.7)) / imp.spokes)
    const len = imp.len * (0.45 + rnd() * 0.65)
    const steps = 6 + Math.floor(rnd() * 3)
    const pts = [[0, 0]]
    for (let s = 1; s <= steps; s++) {
      a += (rnd() - 0.5) * 0.38
      const r = len * (s / steps)
      pts.push([Math.cos(a) * r, Math.sin(a) * r])
    }
    spokes.push(pts)
    if (rnd() < 0.6) {
      const from = pts[2 + Math.floor(rnd() * 4)]
      let b = a + (rnd() < 0.5 ? -1 : 1) * (0.5 + rnd() * 0.5)
      const sl = len * (0.2 + rnd() * 0.22)
      const sub = [from]
      for (let s = 1; s <= 3; s++) {
        b += (rnd() - 0.5) * 0.3
        sub.push([from[0] + Math.cos(b) * sl * (s / 3), from[1] + Math.sin(b) * sl * (s / 3)])
      }
      subs.push(sub)
    }
  }
  const rings = []
  if (imp.rings) {
    for (const frac of [0.14, 0.32, 0.55]) {
      for (let i = 0; i < spokes.length; i++) {
        if (rnd() < 0.3) continue
        const A = spokes[i]
        const B = spokes[(i + 1) % spokes.length]
        const ia = Math.max(1, Math.round(frac * (A.length - 1)))
        const ib = Math.max(1, Math.round(frac * (B.length - 1)))
        const mid = [(A[ia][0] + B[ib][0]) / 2 + (rnd() - 0.5) * 0.012, (A[ia][1] + B[ib][1]) / 2 + (rnd() - 0.5) * 0.012]
        rings.push({ frac, pts: [A[ia], mid, B[ib]] })
      }
    }
  }
  return { ...imp, branches: spokes.concat(subs), rings }
}

// x in pane widths, y in pane heights, len in pane widths. The first two creep in from the edges while he panics.
const IMPACTS = [
  { at: T.edge, grow: 2.6, x: 1.0, y: 0.6, len: 0.15, spokes: 5, a0: Math.PI * 0.62, a1: Math.PI * 1.38, seed: 7 },
  { at: 76.35, grow: 1.3, x: 0.0, y: 0.9, len: 0.09, spokes: 4, a0: -Math.PI * 0.42, a1: Math.PI * 0.1, seed: 9 },
  { at: T.v2, grow: 0.2, x: 0.74, y: 0.36, len: 0.36, spokes: 9, seed: 21, rings: true },
  { at: T.stop, grow: 0.18, x: 0.16, y: 0.78, len: 0.26, spokes: 7, seed: 33, rings: true },
  { at: T.pressE, grow: 0.16, x: 0.9, y: 0.84, len: 0.22, spokes: 7, seed: 47, rings: true },
  { at: T.turn, grow: 0.16, x: 0.07, y: 0.24, len: 0.24, spokes: 6, seed: 58, rings: true },
  { at: T.lock, grow: 0.12, x: 0.97, y: 0.12, len: 0.2, spokes: 7, seed: 71, rings: true }, // the deadbolts land
  { at: T.db3, grow: 0.14, x: 0.03, y: 0.56, len: 0.2, spokes: 6, seed: 83, rings: true }, // 100 dB
].map(buildCrack)

function partial(ctx, pts, k, ox, oy, s) {
  const segs = pts.length - 1
  const upto = k * segs
  ctx.moveTo(ox + pts[0][0] * s, oy + pts[0][1] * s)
  for (let i = 1; i <= segs; i++) {
    if (i <= upto) ctx.lineTo(ox + pts[i][0] * s, oy + pts[i][1] * s)
    else {
      const f = upto - (i - 1)
      if (f > 0) ctx.lineTo(ox + lerp(pts[i - 1][0], pts[i][0], f) * s, oy + lerp(pts[i - 1][1], pts[i][1], f) * s)
      break
    }
  }
}

function drawCracks(ctx, t, w, h) {
  if (t < T.edge || t >= T.clean) return
  const red = moodAt(t).red
  ctx.save()
  ctx.globalAlpha *= chaosK(t)
  ctx.lineCap = "round"
  ctx.lineJoin = "round"
  for (const imp of IMPACTS) {
    const d = t - imp.at
    if (d < 0) continue
    const g = imp.grow > 0.5 ? ss(0, imp.grow, d) : easeOut(d / imp.grow)
    const gr = clamp((d - 0.05) / 0.28, 0, 1)
    const ox = imp.x * w
    const oy = imp.y * h
    const big = !!imp.rings
    ctx.beginPath()
    for (const b of imp.branches) partial(ctx, b, g, ox, oy, w)
    if (big) for (const rg of imp.rings) if (gr > rg.frac) partial(ctx, rg.pts, clamp((gr - rg.frac) / 0.35, 0, 1), ox, oy, w)
    ctx.lineWidth = big ? 3 : 2
    ctx.strokeStyle = "rgba(0,0,0,0.45)"
    ctx.stroke()
    if (red > 0.01) {
      ctx.lineWidth = 2
      ctx.strokeStyle = rgba(CRIMSON, 0.34 * red)
      ctx.stroke()
    }
    ctx.lineWidth = big ? 0.85 : 0.7
    ctx.strokeStyle = big ? "rgba(255,255,255,0.62)" : "rgba(255,255,255,0.5)"
    ctx.stroke()
    if (big) {
      const gw = w * 0.035
      const glint = ctx.createRadialGradient(ox, oy, 0, ox, oy, gw)
      glint.addColorStop(0, rgba(WHITE, 0.3 + 0.4 * decay(t, imp.at, 6)))
      glint.addColorStop(1, "rgba(255,255,255,0)")
      ctx.fillStyle = glint
      ctx.fillRect(ox - gw, oy - gw, gw * 2, gw * 2)
    }
  }
  ctx.restore()
}

// ───────────────────────────── escalation curves ─────────────────────────────

const TILTS = [
  [T.v2, 1.1],
  [T.stop, 1.8],
  [T.pressE, 2.25],
  [T.turn, 2.6],
  [T.dax, 3.0],
]
export function tiltAt(t) {
  if (t < T.v2 || t >= T.clean) return 0
  let prev = 0
  let target = 0
  let at = 0
  for (const [a, deg] of TILTS) {
    if (t >= a) {
      prev = target
      target = deg
      at = a
    }
  }
  const d = t - at
  const k = 1 - Math.exp(-d * 9) * Math.cos(d * 20)
  return ((prev + (target - prev) * k) * Math.PI * chaosK(t)) / 180
}

const IMPULSES = [
  [T.openNew, 1.6],
  [T.v1, 2.2],
  [T.inside, 4],
  [T.v2, 16],
  [T.stop, 10],
  [T.pressE, 10],
  [T.turn, 12],
  [T.panic + 0.1, 8],
  [T.spawn, 5],
]
function shakeAt(t, u) {
  let x = 0
  let y = 0
  if (t < 0 || t >= T.snap) return [0, 0]
  for (const [at, A] of IMPULSES) {
    if (t < at) continue
    const d = t - at
    if (d > 1.2) continue
    const e = Math.exp(-d * 9) * A * u
    x += e * Math.sin(d * 63 + at)
    y += e * Math.cos(d * 51 + at * 1.3)
  }
  if (t >= T.v2) {
    const tremor = 0.6 + 0.4 * ss(T.pressE, T.turn, t)
    const b = Math.floor(t * 30)
    x += (hash(b) - 0.5) * 3 * u * tremor
    y += (hash(b + 0.5) - 0.5) * 2.2 * u * tremor
  }
  return [x, y]
}

const GLITCH_HITS = [T.inside, T.v2, T.stop, T.pressE, T.turn, T.dax, T.spawn, T.lock, T.breaker, T.power, T.db3, T.spray, T.chaos, T.spark, T.slam]
export function glitch(t) {
  if (t < 78.0 || t >= T.snap) return 0
  let g = 0.14 * ss(78.0, 78.5, t) + 0.22 * ss(T.inside - 0.05, T.inside + 0.4, t)
  if (t >= T.v2) g = 0.42 + 0.3 * ss(T.pressE, T.turn + 0.6, t)
  // OpenCode takes the wheel: the horror tears settle into a cleaner digital pulse, then the alarm tears it all up again.
  if (t >= T.hold) g = lerp(0.72, 0.36, ss(T.hold, T.spawn + 0.5, t))
  if (t >= T.chaos) g = 0.62 + 0.26 * ss(T.chaos, T.leaving, t)
  for (const at of GLITCH_HITS) g += 0.55 * decay(t, at, 6)
  return clamp(g, 0, 1)
}

// How the room feels: corners going dark, cold monitor light, then crimson.
export function moodAt(t) {
  if (t < 0 || t >= T.clean) return { corner: 0, cold: 0, red: 0, grain: 0 }
  const corner = 0.08 * ss(T.shirt, T.shirt + 1.5, t) + 0.1 * ss(T.openNew, T.v1, t) + 0.08 * ss(73.8, 76, t)
  let cold = 0.3 * ss(T.v1 - 0.2, T.v1 + 2.4, t) + 0.1 * ss(73.8, 76, t)
  let red = 0.34 * ss(T.inside - 0.1, T.inside + 0.5, t) - 0.12 * ss(81.2, 81.9, t)
  if (t >= T.v2) red += 0.46 * ss(T.v2, T.v2 + 0.12, t) + 0.14 * ss(T.pressE, T.turn + 0.6, t) + 0.12 * smoothEnv(strangerEnvAt, t)
  if (t >= T.hold) {
    // The crimson gives way to cold HUD light while OpenCode works.
    const k = ss(T.hold, T.spawn + 0.6, t)
    red *= 1 - 0.45 * k
    cold += 0.16 * k
  }
  if (t >= T.chaos) red = Math.max(red, 0.5 + 0.2 * smoothEnv(strangerEnvAt, t))
  const grain = 0.05 * ss(T.openNew, T.v1, t) + 0.03 * ss(T.v2, T.v2 + 0.2, t)
  const c = chaosK(t)
  return { corner: corner * c, cold: cold * c, red: clamp(red, 0, 1) * c, grain: grain * c }
}

// Behind the hallway feed, the inbox stutters to empty for a frame at a time, until OpenCode answers.
function emptyFlash(t) {
  if (t < V2_AT || t >= T.hold) return false
  const b = Math.floor(t * 24)
  return hash(b * 5.31 + 1.7) < 0.08 + 0.12 * ss(T.pressE, T.turn, t)
}

// ───────────────────────────── DOM state (hero, topbar, unread badge, controls) ─────────────────────────────

export function domAt(t) {
  let heroY = 0
  let heroO = 1
  if (t >= 0) {
    if (t < T.back) {
      heroO = 1 - ss(0, 0.7, t)
      heroY = -easeInOut(t / 1.1) * 84
    } else {
      // The clean hero settles back above the pane as it glides home.
      const k = clamp((t - T.back - 0.15) / 1.45, 0, 1)
      heroO = ss(0, 1, k)
      heroY = -(1 - easeOut(k)) * 14
    }
  }
  // "...turning off the breaker": for a third of a second the page loses power too.
  const cut = t >= T.breaker && t < T.power
  const barO = cut ? 0.06 : 1

  let topbar = null
  const g = glitch(t)
  if (g > 0.001) {
    const rot = ((tiltAt(t) * 180) / Math.PI) * 0.45
    const b = Math.floor(t * 24)
    const on = hash(b * 1.37 + 0.5) < 0.16 + 0.6 * g
    topbar = on
      ? {
          tx: (hash(b + 0.1) - 0.5) * 16 * g,
          ty: (hash(b + 0.2) - 0.5) * 5 * g,
          sk: (hash(b + 0.3) - 0.5) * 12 * g,
          rot,
          split: 1 + 5 * g * hash(b + 0.4),
          red: g,
          scan: clamp(g * 1.2, 0, 1),
          o: hash(b * 2.11 + 0.3) < 0.35 * g ? 0.3 : 1,
        }
      : { tx: 0, ty: 0, sk: 0, rot, split: 0.6 * g, red: g, scan: 0.5 * g, o: 1 }
  }

  let badge = null
  if (t >= T.online + 0.05 && t < T.openNew) {
    badge = { text: "1", scale: 1 + 0.55 * decay(t, T.online + 0.05, 9), glow: 0.1, o: 1 }
  } else if (t >= T.v2 && t < T.spark) {
    badge = {
      text: "666",
      scale: 1 + 0.7 * decay(t, T.v2, 8) + 0.06 * Math.sin(t * 17) + 0.12 * ss(T.chaos, T.chaos + 0.5, t) * Math.abs(Math.sin(t * 31)),
      glow: clamp(0.55 + 0.45 * smoothEnv(strangerEnvAt, t) + 0.3 * decay(t, T.v2, 5), 0, 1),
      o: 1,
    }
  } else if (t >= T.spark && t < T.spark + 0.16) {
    // It bursts into sparks (the canvas throws them).
    const k = (t - T.spark) / 0.16
    badge = { text: "666", scale: 1 + 1.6 * easeOut(k), glow: 1, o: 1 - k }
  }
  const controlsO = t < 0 ? 0 : ss(0.3, 0.6, t)
  return { heroY, heroO, barO, topbar, badge, controlsO, cut }
}

// ───────────────────────────── the pane ─────────────────────────────

const GLIDE = 1.6 // the pane's trip home at the end
export function paneAt(L, t, reduced) {
  let k = 0
  if (t >= 0 && t < T.back) k = easeInOut(t / 1.45)
  else if (t >= T.back) k = 1 - easeInOut((t - T.back) / GLIDE)
  const w = lerp(L.rest.w, L.show.w, k)
  const P = { x: lerp(L.rest.x, L.show.x, k), y: lerp(L.rest.y, L.show.y, k), w, h: w / 1.6, k, ox: 0, oy: 0 }
  const [sx, sy] = shakeAt(t, w / 1000)
  const m = reduced ? 0.15 : 1
  P.ox = sx * m
  P.oy = sy * m
  return P
}

function drawPane(ctx, P, t, IM) {
  const { w, h } = P
  const u = w / 1000
  const m = moodAt(t)
  const radius = lerp(8, 12, P.k)
  ctx.save()
  ctx.translate(P.x + P.ox, P.y + P.oy)
  ctx.save()
  rr(ctx, 0, 0, w, h, radius)
  ctx.fillStyle = BG
  ctx.fill()
  ctx.clip()
  if (emptyFlash(t)) full(ctx, IM.empty, w, h)
  else drawViews(ctx, t, w, h, IM)
  drawRings(ctx, t, w, h, u)
  drawOffline(ctx, t, w, h, u)
  drawToasts(ctx, t, w, h)
  drawDrawer(ctx, OC1, t, w, h, u)
  drawLightbox(ctx, t, w, h, IM)
  drawDrawer(ctx, OC2, t, w, h, u)
  drawHallway(ctx, t, w, h, IM)
  if (m.red > 0.001) {
    const g = ctx.createRadialGradient(w / 2, h / 2, h * 0.38, w / 2, h / 2, w * 0.64)
    g.addColorStop(0, "rgba(120,8,6,0)")
    g.addColorStop(1, rgba([130, 8, 6], 0.46 * m.red))
    ctx.fillStyle = g
    ctx.fillRect(0, 0, w, h)
  }
  drawDax(ctx, t, w, h, u)
  drawCracks(ctx, t, w, h)
  drawKeycaps(ctx, t, w, h)
  ctx.restore()
  rr(ctx, 0.5, 0.5, w - 1, h - 1, radius)
  ctx.lineWidth = 1
  ctx.strokeStyle = m.red > 0.001 ? rgba(mixc(WHITE, CRIMSON, Math.min(1, m.red * 1.4)), 0.14 + 0.45 * m.red) : "rgba(255,255,255,0.14)"
  ctx.stroke()
  ctx.restore()
}

// ───────────────────────────── Ryan ─────────────────────────────

// [time, mood, blend seconds]. While OpenCode or the stranger talks, his mouth stays shut: he listens,
// blinks, narrows his eyes, or freezes.
const MODES = [
  [-Infinity, "warm"],
  [12.05, "calm"],
  [14.5, "listen"],
  [20.55, "warm"],
  [21.66, "curious"],
  [25.9, "uneasyLaugh"],
  [28.4, "warm"],
  [32.95, "curious"],
  [35.22, "self", 0.25],
  [36.45, "nervous"],
  [41.15, "calm"],
  [43.15, "shrug"],
  [45.5, "warm"],
  [49.35, "curious"],
  [51.75, "uneasy"],
  [53.72, "frozen", 0.22],
  [59.25, "shaken"],
  [63.0, "dread"],
  [73.7, "panic", 0.2],
  [77.75, "terror"],
  [82.0, "terror2", 0.15],
  [T.panic, "manic", 0.12], // whips back to the screen, begging
  [92.55, "agape", 0.5], // watching OpenCode go to war
  [105.15, "disbelief", 0.3], // the stranger runs from his own hallway
  [T.snap, "dazed", 0.6], // silence
  [T.back - 0.1, "tired", 0.6], // ...thanks, Dax.
  [121.3, "warm", 0.9],
]
const NUM = ["mouth", "mouthW", "mouthRound", "mouthPress", "smile", "mouthSkew", "browUpL", "browUpR", "browAngL", "browAngR", "squintL", "squintR", "blink", "blinkL", "blinkR", "lidL", "lidR", "faceX", "faceY", "tilt", "gazeX", "gazeY", "anger", "pupil", "freeze"]
const BASE_MODE = { warm: "warm", listen: "warm", shrug: "warm", uneasyLaugh: "warm" }

// Freezing kills the idle sway and the blinks: he stops moving entirely.
function freezeAll(p, k) {
  p.freeze = k
  p.faceX *= 1 - k
  p.tilt *= 1 - k
  p.mouthSkew *= 1 - k
  if (k >= 0.5) p.blink = 0
}

// A heavy, slow blink with one lid a beat behind the other.
function slowBlink(p, t, period) {
  const blink = (at) => {
    const c = ((at % period) + period) % period
    return c < 0.34 ? Math.sin((c / 0.34) * Math.PI) : 0
  }
  p.blinkL = blink(t)
  p.blinkR = blink(t - 0.07)
  p.blink = p.blinkL
}

function poseFor(mode, t) {
  const p = ryanPoseAt(t, RYAN_WORDS, ryanEnvAt, { mode: BASE_MODE[mode] || "calm" })
  p.freeze = 0
  p.lidL = 0
  p.lidR = 0
  const worry = (k) => {
    p.browAngL = -k
    p.browAngR = k
  }
  switch (mode) {
    case "listen":
      p.smile = 0.58
      p.browUpL += 0.06
      p.browUpR += 0.1
      break
    case "curious":
      p.browUpL += 0.4
      p.browUpR += 0.55
      p.squintL *= 0.4
      p.squintR *= 0.4
      p.tilt += 0.08
      p.smile = 0.3
      break
    case "uneasyLaugh":
      worry(0.18)
      p.browUpL += 0.18
      p.browUpR += 0.22
      p.smile = Math.max(p.smile, 0.62)
      break
    case "shrug":
      p.smile = Math.max(p.smile, 0.6)
      p.browUpL += 0.3
      p.browUpR += 0.42
      break
    case "self":
      worry(0.16)
      p.browUpL += 0.62
      p.browUpR += 0.66
      p.squintL = 0
      p.squintR = 0
      p.smile = 0.04
      p.pupil = 0.8
      p.faceY += 0.06
      p.tilt -= 0.05
      break
    case "nervous":
      worry(0.24)
      p.browUpL += 0.3
      p.browUpR += 0.34
      p.squintL *= 0.35
      p.squintR *= 0.35
      p.smile = 0.16
      p.pupil = 0.8
      break
    case "uneasy":
      worry(0.14)
      p.browUpL += 0.22
      p.browUpR += 0.25
      p.smile = 0.22
      p.pupil = 0.86
      break
    case "frozen":
      worry(0.3)
      freezeAll(p, 1)
      p.browUpL += 0.8
      p.browUpR += 0.86
      p.squintL = 0
      p.squintR = 0
      p.smile = -0.12
      p.pupil = 0.48
      p.mouth = Math.max(p.mouth, 0.05)
      p.mouthRound = 0.3
      p.faceY -= 0.03
      break
    case "shaken":
      worry(0.28)
      freezeAll(p, 0.4)
      p.browUpL += 0.55
      p.browUpR += 0.6
      p.squintL *= 0.2
      p.squintR *= 0.2
      p.smile = 0.02
      p.pupil = 0.62
      break
    case "dread":
      worry(0.3)
      freezeAll(p, 0.75)
      p.browUpL += 0.5
      p.browUpR += 0.55
      p.squintL = 0
      p.squintR = 0
      p.smile = -0.08
      p.pupil = 0.58
      break
    case "panic": {
      worry(0.36)
      freezeAll(p, 0.3)
      p.browUpL += 0.9
      p.browUpR += 0.95
      p.squintL = 0
      p.squintR = 0
      p.smile = -0.2
      p.pupil = 0.5
      const b = Math.floor(t * 30)
      p.faceX += (hash(b) - 0.5) * 0.022
      p.faceY += (hash(b + 0.5) - 0.5) * 0.012
      break
    }
    case "terror":
    case "terror2":
      worry(0.34)
      freezeAll(p, 1)
      p.browUpL += 0.85
      p.browUpR += 0.9
      p.squintL = 0
      p.squintR = 0
      p.smile = -0.24
      p.pupil = mode === "terror2" ? 0.36 : 0.44
      p.mouth = Math.max(p.mouth, mode === "terror2" ? 0.14 : 0.1)
      p.mouthRound = 0.4
      break
    case "manic": {
      // Screaming for help: pinprick pupils, brows to the ceiling, trembling, lit from below in crimson.
      worry(0.4)
      p.browUpL += 0.95
      p.browUpR += 1.0
      p.squintL = 0
      p.squintR = 0
      p.smile = -0.42
      p.pupil = 0.42
      p.anger = 0.34
      const b = Math.floor(t * 30)
      p.faceX += (hash(b * 1.7) - 0.5) * 0.03
      p.faceY += (hash(b * 2.3 + 0.5) - 0.5) * 0.016
      p.tilt += (hash(b * 3.1 + 0.2) - 0.5) * 0.03
      break
    }
    case "agape": {
      // Jaw dropped while the arsenal comes online; the shaking fades as he realises it's working.
      worry(0.16)
      p.browUpL += 0.78
      p.browUpR += 0.86
      p.squintL = 0
      p.squintR = 0
      p.smile = -0.04
      p.pupil = 0.7
      p.anger = 0.12
      p.mouth = Math.max(p.mouth, 0.2)
      p.mouthRound = Math.max(p.mouthRound, 0.6)
      const b = Math.floor(t * 30)
      p.faceX += (hash(b * 1.7) - 0.5) * 0.02 * (1 - ss(T.hold, 99, t))
      break
    }
    case "disbelief":
      p.browAngL = 0.06
      p.browAngR = -0.12
      p.browUpL += 0.5
      p.browUpR += 0.9
      p.squintL = 0
      p.squintR = 0
      p.smile = 0.08
      p.pupil = 0.66
      p.mouth = Math.max(p.mouth, 0.12)
      p.mouthRound = Math.max(p.mouthRound, 0.45)
      p.tilt += 0.09
      break
    case "dazed":
      worry(0.08)
      p.browUpL += 0.22
      p.browUpR += 0.18
      p.squintL = 0.05
      p.squintR = 0.05
      p.lidL = 0.26
      p.lidR = 0.34
      p.smile = 0.1
      p.pupil = 0.88
      slowBlink(p, t, 3.1)
      break
    case "tired":
      // Exhausted, relieved, a little lopsided.
      worry(0.1)
      p.browUpL += 0.16
      p.browUpR += 0.04
      p.lidL = 0.3
      p.lidR = 0.42
      p.smile = Math.max(p.smile, 0.5)
      p.mouthSkew = 0.34
      p.pupil = 0.95
      slowBlink(p, t, 2.6)
      break
  }
  if (p.blinkL === undefined) {
    p.blinkL = p.blink
    p.blinkR = p.blink
  }
  return p
}

function showPose(t) {
  let i = 0
  while (i + 1 < MODES.length && t >= MODES[i + 1][0]) i++
  const cur = poseFor(MODES[i][1], t)
  if (i === 0) return cur
  const k = ss(MODES[i][0], MODES[i][0] + (MODES[i][2] ?? 0.4), t)
  if (k >= 1) return cur
  const prev = poseFor(MODES[i - 1][1], t)
  const out = { ...cur }
  for (const key of NUM) out[key] = lerp(prev[key], cur[key], k)
  return out
}

// Where he looks, in pane fractions or by name. A third value makes the move slow instead of a saccade.
const GAZE = [
  [-Infinity, [0.42, 0.32]],
  [T.marcus, [0.2, 0.24]],
  [T.openLunch, [0.25, 0.135]],
  [4.75, [0.3, 0.375]],
  [6.42, "key"],
  [7.6, [0.4, 0.3]],
  [T.nextFlaky, [0.24, 0.33]],
  [10.5, [0.3, 0.135]],
  [12.08, "cam"],
  [12.9, "drawer"],
  [20.55, "cam"],
  [21.55, "key"],
  [21.8, [0.3, 0.135]],
  [25.95, "cam"],
  [28.0, "key"],
  [28.3, [0.28, 0.135]],
  [31.55, [0.35, 0.32]],
  [32.48, "key"],
  [32.8, [0.3, 0.135]],
  [34.6, [0.22, 0.36]],
  [T.shirt, "self", 0.35],
  [36.45, "cam"],
  [38.7, [0.22, 0.36]],
  [40.15, "key"],
  [41.15, "offline"],
  [43.2, "cam"],
  [45.6, [0.24, rowY(5)]],
  [47.0, "key"],
  [47.6, [0.24, rowY(5)]],
  [48.85, "key"],
  [49.4, "offline"],
  [49.95, [0.24, rowY(0)]],
  [T.openNew, [0.28, 0.135]],
  [52.3, "attach"],
  [53.3, "video"],
  [59.3, "cam"],
  [60.4, "drawer"],
  [65.9, "video"],
  [67.3, "drawer"],
  [69.1, "video"],
  [71.2, "drawer"],
  [73.75, "cam"],
  [75.3, "video"],
  [76.6, "cam"],
  [78.0, "drawer"],
  [T.inside - 0.05, "cam", 0.5],
  [T.v2, "video2"],
  [T.stop, "cam", 0.2],
  [84.6, "behind", 1.6], // the pupils crawl all the way to the side
  [T.panic, "cam", 0.12], // and whip back
  [87.7, "dax"], // "Dax,"
  [88.5, "cam"],
  [90.3, "video2"], // "call 911" (it's still standing there)
  [91.3, "cam"], // "do something!"
  [T.hold, "dax"],
  [T.spawn + 0.15, "swarmL", 0.5],
  [94.5, "swarmR", 0.6],
  [T.lockArm + 0.2, "lockL"],
  [T.lock + 0.08, "lockR"],
  [T.breaker + 0.05, "cam"],
  [T.hue, [0.45, -0.05]], // the lights
  [99.6, "cam"],
  [T.pods + 0.05, "podL"],
  [T.db2, "podR"],
  [102.4, "dax"],
  [T.spray - 0.3, [0.55, -0.12], 0.25], // up, at the water
  [T.chaos + 0.1, "video2"],
  [T.slam, "cam", 0.08],
  [T.snap + 0.4, "video2", 0.6], // where the feed was
  [T.handled, "dax"],
  [117.6, "cam"],
  [T.thanks - 0.15, "dax"],
  [120.4, "cam"],
  [121.2, [0.42, 0.32], 0.6],
]

function gazeVec(target, P, head, t, L) {
  if (target === "cam") return [0, 0.04]
  if (target === "self") return [0.02, 0.8]
  if (target === "behind") return [-1, 0.06]
  const u = P.w / 1000
  let nx
  let ny
  // Things outside the pane, in screen space.
  const screen = { podL: 1, podR: 1, lockL: 1, lockR: 1 }
  if (screen[target]) {
    const fl = finaleLayout(L)
    const q = target === "podL" ? fl.pods[0] : target === "podR" ? fl.pods[1] : target === "lockL" ? fl.clamps[0] : fl.clamps[1]
    nx = (q.x - P.x) / P.w
    ny = (q.y - P.y) / P.h
  } else if (target === "swarmL") {
    nx = -0.06
    ny = 0.3
  } else if (target === "swarmR") {
    nx = 0.78
    ny = -0.08
  } else if (target === "dax") {
    const r = daxRect(t, P.w, P.h, u)
    nx = (r.x + r.w / 2) / P.w
    ny = (r.y + r.h / 2) / P.h
  } else if (target === "key") {
    const s = keySize(P.w)
    nx = (P.w - 0.024 * P.w - s * 0.75) / P.w
    ny = (P.h - 0.028 * P.w - s * 0.75) / P.h
  } else if (target === "offline") {
    nx = 0.4
    ny = 0.064
  } else if (target === "attach" || target === "video" || target === "video2" || target === "drawer") {
    const r =
      target === "attach"
        ? attachCard(P.w, P.h)
        : target === "video"
          ? v1Rect(t, P.w, P.h)
          : target === "video2"
            ? v2Rect(P.w, P.h)
            : drawerRect(t < 40 ? OC1 : OC2, P.w, P.h, u)
    nx = (r.x + r.w / 2) / P.w
    ny = (r.y + r.h / 2) / P.h
  } else {
    nx = target[0]
    ny = target[1]
  }
  const dx = P.x + nx * P.w - head.x
  const dy = P.y + ny * P.h - head.y
  const dist = Math.hypot(dx, dy) || 1
  const reach = clamp(dist / (head.R * 2.2), 0.3, 1)
  return [(dx / dist) * reach * 0.92, (dy / dist) * reach * 0.9]
}

function gazeAt(t, P, head, L) {
  let i = 0
  while (i + 1 < GAZE.length && t >= GAZE[i + 1][0]) i++
  const cur = gazeVec(GAZE[i][1], P, head, t, L)
  if (i === 0) return cur
  const dur = GAZE[i][2]
  const k = dur ? easeInOut((t - GAZE[i][0]) / dur) : ss(GAZE[i][0], GAZE[i][0] + 0.13, t)
  if (k >= 1) return cur
  const prev = gazeVec(GAZE[i - 1][1], P, head, t, L)
  return [lerp(prev[0], cur[0], k), lerp(prev[1], cur[1], k)]
}

const OC_NODS = [15.45, 17.52, 19.88]
const RECOILS = [
  [T.openNew, 0.35],
  [T.v1 + 0.05, 0.5],
  [T.inside, 0.45],
  [T.v2, 1],
  [T.stop, 0.7],
  [T.pressE, 0.7],
  [T.turn, 0.8],
  [T.panic + 0.05, 0.9],
  [T.spawn, 0.35],
  [T.lock, 0.8],
  [T.breaker, 0.5],
  [T.db1, 0.6],
  [T.db3, 0.8],
  [T.spray, 0.6],
  [T.chaos, 0.4],
  [T.slam, 1],
]
const HOP0 = T.back + 0.1 // he hops home a beat after the pane starts gliding

function headAt(L, t, hover, freeze) {
  if (t < 0 || t >= T.home) {
    const lift = hover * L.restHead.R * 0.22
    return { x: L.restHead.x, y: L.restHead.y - lift, R: L.restHead.R, sx: 1 + 0.03 * hover, sy: 1 + 0.03 * hover, k: 0, tilt: 0 }
  }
  let raw = clamp((t - 0.05) / 1.5, 0, 1)
  let k = easeInOut(raw)
  if (t >= HOP0) {
    raw = clamp((t - HOP0) / (T.home - HOP0), 0, 1)
    k = 1 - easeInOut(raw)
  }
  let x = lerp(L.restHead.x, L.showHead.x, k)
  let y = lerp(L.restHead.y, L.showHead.y, k)
  const R = lerp(L.restHead.R, L.showHead.R, k)
  y -= Math.sin(Math.PI * raw) * L.showHead.R * 0.55
  let sx = 1
  let sy = 1
  let tilt = 0
  const live = 1 - clamp(freeze, 0, 1)
  y += Math.sin(t * 1.7) * R * 0.05 * k * live
  x += Math.sin(t * 0.9) * R * 0.03 * k * live - R * 0.06 * k
  for (const key of KEYS) {
    const d = t - key.at + 0.04
    if (d < 0 || d > 0.42) continue
    const nod = Math.sin((d / 0.42) * Math.PI) * live
    y += R * 0.07 * nod
    sy -= 0.05 * nod
    sx += 0.03 * nod
    tilt -= 0.04 * nod
  }
  for (const at of OC_NODS) {
    const d = t - at
    if (d < 0 || d > 0.5) continue
    const n = Math.sin((d / 0.5) * Math.PI)
    y += R * 0.05 * n
    tilt += 0.03 * n
  }
  const sh = t - 43.2 // "Eh, that's okay": a shrug
  if (sh >= 0 && sh < 0.9) {
    const n = Math.sin((sh / 0.9) * Math.PI)
    y -= R * 0.07 * n
    tilt += 0.09 * n
    sx += 0.02 * n
  }
  for (const [at, A] of RECOILS) {
    const d = t - at
    if (d < 0 || d > 1) continue
    const e = Math.exp(-d * 9)
    x += R * 0.16 * A * e * Math.sin(d * 38)
    sy += 0.04 * A * e
    sx -= 0.03 * A * e
  }
  // Shrinking away from it, until the page snaps clean and he slumps back.
  x += R * (0.12 * ss(T.v1, T.v1 + 1.2, t) + 0.1 * ss(T.v2, T.v2 + 0.4, t)) * (1 - ss(T.snap, T.snap + 0.8, t))
  // The whip back to the screen.
  const wd = t - T.panic
  if (wd >= 0 && wd < 1) tilt -= 0.2 * Math.exp(-wd * 7) * Math.cos(wd * 18)
  // Trembling while he begs.
  if (t >= T.panic && t < T.hold + 0.6) {
    const b = Math.floor(t * 30)
    const tr = 1 - ss(T.hold, T.hold + 0.6, t)
    x += (hash(b * 0.91 + 0.3) - 0.5) * R * 0.05 * tr
    y += (hash(b * 1.73 + 0.7) - 0.5) * R * 0.035 * tr
  }
  return { x, y, R, sx, sy, k, tilt }
}

function drawRyan(ctx, L, P, t, f) {
  const hover = f.hover || 0
  const idleLike = t < 0 || t >= END
  let pose
  let it = t
  if (idleLike) {
    it = t < 0 || (f.phase === "ended" && !f.capture) ? f.idleTime : t
    pose = ryanPoseAt(it, null, () => 0, { mode: "warm" })
    pose.freeze = 0
    pose.browUpL += 0.3 * hover
    pose.browUpR += 0.36 * hover
    pose.smile += 0.2 * hover
  } else {
    pose = showPose(t)
  }
  const head = headAt(L, t, hover, pose.freeze || 0)

  if (idleLike) {
    // Idle: watches your pointer; with none (or in capture), glances over his inbox.
    const on = f.look ? clamp(f.look.on, 0, 1) : 0
    const wx = Math.sin(it * 0.7) * 0.35 - 0.25
    const wy = 0.25 + Math.sin(it * 0.45) * 0.12
    pose.gazeX = lerp(wx, f.look ? f.look.x * 0.9 : wx, on)
    pose.gazeY = lerp(wy, f.look ? f.look.y * 0.9 : wy, on)
  } else {
    const [gx, gy] = gazeAt(t, P, head, L)
    const k = 0.9 + 0.1 * (pose.freeze || 0)
    pose.gazeX = lerp(pose.gazeX, gx, k)
    pose.gazeY = lerp(pose.gazeY, gy, k)
  }

  // Shadow: on the pane's top edge at rest, on the page below him while he hovers.
  const shY = lerp(P.y + 1, head.y + head.R * 1.38, head.k)
  const sw = head.R * lerp(0.8, 0.95, head.k)
  ctx.save()
  const sg = ctx.createRadialGradient(head.x, shY, 0, head.x, shY, sw)
  sg.addColorStop(0, "rgba(0,0,0," + lerp(0.55, 0.42, head.k).toFixed(3) + ")")
  sg.addColorStop(1, "rgba(0,0,0,0)")
  ctx.translate(head.x, shY)
  ctx.scale(1, 0.2)
  ctx.translate(-head.x, -shY)
  ctx.fillStyle = sg
  ctx.fillRect(head.x - sw, shY - sw, sw * 2, sw * 2)
  ctx.restore()

  // Lit by the clip first (cold monitor light), then crimson, then whatever the Hue bridge is doing.
  const fin = chaosK(t)
  const coldK = idleLike ? 0 : ss(T.expand + 0.2, T.v1 + 0.6, t) * fin
  const redK = idleLike ? 0 : clamp(0.6 * ss(T.inside - 0.1, T.inside + 0.6, t) + 0.4 * ss(T.v2, T.v2 + 0.15, t), 0, 1) * fin
  let rimTint = mixc(COLD, CRIMSON, redK)
  let rimStrength = 0.3 * coldK * (1 - redK) + 0.95 * redK
  const st = idleLike ? null : strobeState(t)
  if (st && !f.reduced && st.idx < 2) {
    rimTint = st.col
    rimStrength = 0.95
  }
  if (redK > 0.01) {
    const rg = ctx.createRadialGradient(head.x, head.y, head.R * 0.4, head.x, head.y, head.R * 2.6)
    rg.addColorStop(0, rgba(CRIMSON, 0.3 * redK))
    rg.addColorStop(1, "rgba(226,40,34,0)")
    ctx.fillStyle = rg
    ctx.fillRect(head.x - head.R * 2.6, head.y - head.R * 2.6, head.R * 5.2, head.R * 5.2)
  }
  drawRyanHead(ctx, {
    ...pose,
    x: head.x,
    y: head.y,
    R: head.R,
    sx: head.sx,
    sy: head.sy,
    tilt: pose.tilt + head.tilt,
    rimTint: rimTint.map(Math.round),
    rimStrength,
    underlit: 0.34 * coldK * (1 - redK) + 0.78 * redK,
    cracks: idleLike ? 0 : (0.22 * ss(T.edge, 77.6, t) + 0.6 * ss(T.v2, T.v2 + 0.2, t)) * fin,
    eyeGlow: 0,
  })
  if (!idleLike) drawHeadDrops(ctx, head, pose.tilt + head.tilt, t)
  return head
}

// ───────────────────────────── sweat, then sprinkler water, on the obsidian shell ─────────────────────────────

// [x, y] in head radii, [life, phase]. They slide down the shell and are hidden once they leave it.
const SWEAT = [
  [-0.6, -0.36, 1.7, 0.2],
  [0.58, -0.3, 2.1, 0.9],
  [-0.4, -0.6, 2.6, 1.5],
]
const SPLASH = Array.from({ length: 7 }, (_, i) => [lerp(-0.55, 0.55, hash(i * 2.9 + 0.4)), lerp(-0.75, -0.05, hash(i * 4.3 + 0.8)), 1.1 + hash(i * 1.7) * 1.3, hash(i * 6.1) * 2])

function shellDrop(ctx, x, y, r, stretch, a) {
  if (a <= 0.01) return
  ctx.save()
  ctx.translate(x, y)
  ctx.scale(1, 1 + stretch)
  const g = ctx.createRadialGradient(-r * 0.2, -r * 0.25, r * 0.05, 0, 0, r)
  g.addColorStop(0, rgba([235, 245, 255], 0.6 * a))
  g.addColorStop(0.6, rgba([140, 170, 205], 0.22 * a))
  g.addColorStop(1, rgba([200, 222, 248], 0.5 * a))
  ctx.beginPath()
  ctx.arc(0, 0, r, 0, Math.PI * 2)
  ctx.fillStyle = g
  ctx.fill()
  ctx.beginPath()
  ctx.arc(-r * 0.32, -r * 0.36, r * 0.26, 0, Math.PI * 2)
  ctx.fillStyle = rgba(WHITE, 0.95 * a)
  ctx.fill()
  ctx.restore()
}

function drawHeadDrops(ctx, head, tilt, t) {
  const sweat = t >= T.panic && t < T.clean ? ss(T.panic, T.panic + 0.8, t) * chaosK(t) : 0
  const wet = t >= T.spray && t < T.clean ? ss(T.spray + 0.15, T.spray + 0.6, t) * chaosK(t) : 0
  // One drop survives the snap, rests on his temple, and slides off while he says thanks.
  const last = t >= T.spray + 0.6 && t < T.home + 0.7 ? ss(T.spray + 0.6, T.spray + 0.9, t) : 0
  if (sweat <= 0 && wet <= 0 && last <= 0) return
  ctx.save()
  ctx.translate(head.x, head.y)
  ctx.rotate(tilt)
  ctx.scale(head.R * head.sx, head.R * head.sy)
  const on = (x, y) => (x / 0.78) ** 2 + y * y < 0.9
  const run = (list, amount, size) => {
    for (const [x0, y0, life, ph] of list) {
      const tt = t + ph
      const age = tt - Math.floor(tt / life) * life
      const y = y0 + Math.pow(age, 1.6) * 0.42
      if (!on(x0, y)) continue
      const a = amount * ss(0, 0.12, age) * (1 - ss(life - 0.25, life, age))
      shellDrop(ctx, x0, y, size, Math.min(0.5, age * 0.25), a)
    }
  }
  if (sweat > 0) run(SWEAT, sweat * 0.85, 0.042)
  if (wet > 0) run(SPLASH, wet, 0.06)
  if (last > 0) {
    const d = Math.max(0, t - (T.back + 0.35))
    const y = -0.42 + Math.pow(d, 1.8) * 0.75
    const a = last * (1 - ss(0.82, 1.05, y))
    shellDrop(ctx, 0.6 - Math.max(0, y - 0.3) * 0.12, y, 0.075, Math.min(0.6, d * 0.35), a)
  }
  ctx.restore()
}

// ───────────────────────────── whole-screen light ─────────────────────────────

function drawScreenFx(ctx, L, t) {
  const { W, H } = L
  const m = moodAt(t)
  const r0 = Math.min(W, H) * 0.32
  const r1 = Math.hypot(W, H) * 0.5
  const shade = m.corner + m.cold
  if (shade > 0.001) {
    const g = ctx.createRadialGradient(W / 2, H / 2, r0, W / 2, H / 2, r1)
    g.addColorStop(0, "rgba(0,0,0,0)")
    g.addColorStop(1, rgba(mixc(BLACK, [6, 12, 28], m.cold / shade), clamp(shade, 0, 0.9)))
    ctx.fillStyle = g
    ctx.fillRect(0, 0, W, H)
  }
  if (m.red > 0.001) {
    const g = ctx.createRadialGradient(W / 2, H / 2, r0 * 0.8, W / 2, H / 2, r1)
    g.addColorStop(0, "rgba(130,6,4,0)")
    g.addColorStop(1, rgba(BLOOD, 0.62 * m.red))
    ctx.fillStyle = g
    ctx.fillRect(0, 0, W, H)
    ctx.fillStyle = rgba([110, 0, 0], 0.05 * m.red)
    ctx.fillRect(0, 0, W, H)
  }
  if (m.grain > 0.001) {
    const fb = Math.floor(t * 14)
    for (let i = 0; i < 160; i++) {
      ctx.fillStyle = hash(i * 0.53 + fb * 0.17) > 0.5 ? rgba(WHITE, m.grain) : rgba(BLACK, m.grain * 2.4)
      ctx.fillRect(hash(fb * 11.3 + i * 1.9) * W, hash(fb * 5.9 + i * 2.7 + 0.3) * H, 1.5, 1.5)
    }
  }
}

// Horizontal tears: strips of this frame slid sideways. Built only from what was drawn this frame.
function drawGlitchBands(ctx, t, dpr) {
  if (t < T.inside - 0.05 || t >= T.snap) return
  const g = glitch(t)
  if (g < 0.2) return
  const b = Math.floor(t * 24)
  if (hash(b * 3.17 + 0.9) > 0.15 + 0.7 * g) return
  const cv = ctx.canvas
  if (!cv || !cv.width || !cv.height) return
  const n = 2 + Math.floor(hash(b + 0.7) * 4 * g)
  ctx.save()
  ctx.setTransform(1, 0, 0, 1, 0, 0)
  for (let i = 0; i < n; i++) {
    const y = Math.floor(hash(b * 1.1 + i * 7.3) * cv.height * 0.96)
    const bh = Math.max(1, Math.min(cv.height - y, Math.floor((3 + hash(b + i * 3.1) * 36 * g) * dpr)))
    const dx = Math.round((hash(b * 0.7 + i * 1.9) - 0.5) * 70 * g * dpr)
    ctx.drawImage(cv, 0, y, cv.width, bh, dx, y, cv.width, bh)
    ctx.fillStyle = rgba(CRIMSON, 0.1 + 0.12 * g)
    ctx.fillRect(0, y, cv.width, Math.max(1, Math.round(dpr)))
  }
  ctx.restore()
}

// ───────────────────────────── the finale: OpenCode, unleashed ─────────────────────────────

const SNAP = 0.35
// 1 through the chaos, then one silky ease to 0 as everything snaps clean at T.snap.
export function chaosK(t) {
  return t < T.snap ? 1 : 1 - easeInOut((t - T.snap) / SNAP)
}
const easeIn = (k) => Math.pow(clamp(k, 0, 1), 3)
const easeOutBack = (k) => {
  k = clamp(k, 0, 1) - 1
  return 1 + 2.70158 * k * k * k + 1.70158 * k * k
}

// Canvases built once from fixed seeds (the shirt photo, the static), so they never break seek(t).
function makeCanvas(w, h) {
  if (typeof document !== "undefined") {
    const c = document.createElement("canvas")
    c.width = w
    c.height = h
    return c
  }
  return typeof globalThis.__makeCanvas === "function" ? globalThis.__makeCanvas(w, h) : null
}

// [name, group, command, result]. Index i is OC-(i+1).
const AGENTS = [
  ["SMART_LOCKS", "lock", "matter lock --all --force", "front ✓ back ✓ garage ✓"],
  ["FRONT_DOOR", "lock", "deadbolt front --engage", "torque 18 N·m"],
  ["BACK_DOOR", "lock", "deadbolt back --engage", "you forgot the back. fixed."],
  ["BREAKER_PANEL", "power", "breaker main --off", "load 0.0 kW"],
  ["GARAGE_DOOR", "lock", "garage close --lock", "closed · locked"],
  ["WINDOW_SENSORS", "lock", "sensors arm --all", "14/14 armed"],
  ["PORCH_CAM", "recon", "cam porch --record 4k", "rec ● 02:16:03"],
  ["HALL_CAM", "recon", "cam hall --track", "subjects: 1"],
  ["ROUTER_TRACE", "recon", "arp -a | grep hallway", "peer 192.168.1.66"],
  ["MESH_NODE", "recon", "mesh quarantine .66", "peer isolated"],
  ["THERMOSTAT", "power", "climate --set 58F", "hostile comfort"],
  ["HUE_BRIDGE", "hue", "hue strobe --hz 20", "38 bulbs · 20.00 Hz"],
  ["HUE_HALLWAY", "hue", "hue hall --scene siren", "1800 lm"],
  ["HUE_KITCHEN", "hue", "hue kitchen --strobe", "sync ±2 ms"],
  ["HUE_PORCH", "hue", "hue porch --on", "porch light on (again)"],
  ["STROBE_SYNC", "hue", "sync --phase-lock", "locked 20 Hz"],
  ["SIREN_DSP", "audio", "dsp siren --gain max", "limiter: off"],
  ["HOMEPOD_KITCHEN", "audio", "airplay kitchen -v 100", "stereo pair ✓"],
  ["HOMEPOD_MAX", "audio", "airplay all --vol 100", "100 dB @ 1 m"],
  ["HOMEPOD_HALL", "audio", "airplay hall --vol 100", "aimed: hallway"],
  ["TV_OVERRIDE", "audio", "tv --input alarm", "volume 100"],
  ["DOORBELL", "audio", "chime --loop", "ding ×∞"],
  ["GATE_RELAY", "lock", "relay gate --latch", "latched"],
  ["SMOKE_TEST", "water", "smoke --test --all", "not a drill"],
  ["VALVE_MAIN", "water", "valve main --open", "62 psi"],
  ["PUMP_BOOST", "water", "pump --boost max", "pressure: max"],
  ["SPRINKLERS", "water", "sprinklers --zones all", "zones 1–6 open"],
  ["SPRINKLER_HALL", "water", "sprinkler hall --aim", "target acquired"],
  ["ROBOT_VACUUM", "recon", "vacuum --charge hall", "speed: ludicrous"],
  ["BLINDS", "power", "blinds --close --all", "privacy 100%"],
  ["GARAGE_LIGHTS", "hue", "lights garage --on", "1200 lm"],
  ["SMART_PLUGS", "power", "plugs --off --all", "22 plugs off"],
  ["EVIDENCE_LOG", "recon", "log --stream evidence/", "frames 1,204"],
  ["EXIF_TRACE", "recon", "exif porch_cam.mp4", "02:14:09 · back porch"],
  ["SENDER_TRACE", "recon", "dig unknown@local", "origin: LAN"],
  ["NEIGHBOR_ALERT", "call", "notify --street", "3 replied: omw"],
  ["WIFI7_ORDER", "call", "cart add wifi-7-router", "arrives tomorrow"],
  ["CI_RETRY", "recon", "gh run rerun --failed", "flaky test: still flaky"],
  ["POLICE_ETA", "call", "eta --unit 12", "4 min out"],
  ["911_DISPATCH", "call", "sip dial 911", "connected · 00:04"],
]
// Each group finishes on the word Dax names it.
const GROUP_DONE = { lock: T.lock, power: T.breaker + 0.05, hue: T.hz, audio: T.db3, water: T.spray + 0.2, recon: 100.2, call: 103.0 }
const spawnAt = (i) => T.spawn + 0.05 + (i / AGENTS.length) * 0.92 // all forty out by "sub-agents"
const doneAt = (i) => GROUP_DONE[AGENTS[i][1]] + hash(i * 3.3 + 0.1) * 0.22
const execAt = (i) => T.chaos + 0.08 + (i / AGENTS.length) * 0.5 // a green ripple when the stranger breaks

const rectHit = (a, b) => a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y

// Everything the finale places on screen, derived from the layout only and cached on it.
function finaleLayout(L) {
  if (L.fin) return L.fin
  const { W, H, show: S, showHead: hd, small } = L
  const top = small ? 58 : 64 // below the real top bar
  const bottom = H - (small ? 96 : 66) // above the captions and the controls
  const cs = clamp(Math.min(W, H) * 0.115, 54, 108) // deadbolt bracket size
  const th = cs * 0.22
  const bfs = small ? 8.5 : clamp(W * 0.0076, 9.5, 11.5)
  const bw = 18 * bfs * 0.62 + bfs * 3.4
  const bh = bfs * 2.2
  const clamps = [
    { x: 8, y: top, sx: 1, sy: 1 },
    { x: W - 8, y: top, sx: -1, sy: 1 },
    { x: 8, y: bottom, sx: 1, sy: -1 },
    { x: W - 8, y: bottom, sx: -1, sy: -1 },
  ]
  const badges = [
    { text: "FRONT DOOR", x: 8 + th + 8, y: top + th + 8, align: "left" },
    { text: "BACK DOOR", x: W - 8 - th - 8, y: top + th + 8, align: "right" },
  ]
  const ps = clamp(Math.min(W, H) * 0.062, 28, 56)
  const pods = small
    ? [
        { x: 8 + ps * 0.6, y: bottom - cs - ps * 1.1 },
        { x: W - 8 - ps * 0.6, y: bottom - cs - ps * 1.1 },
      ]
    : [
        { x: Math.max(ps * 0.75 + 10, S.x * 0.5), y: S.y + S.h * 0.6 },
        { x: hd.x, y: Math.min(bottom - cs - ps * 0.8, hd.y + hd.R * 2.9) },
      ]
  const u = S.w / 1000
  const clip = { x: S.x + 0.1 * S.w, y: S.y + 0.17 * S.h, w: 0.8 * S.w, h: 0.45 * S.w }
  const hub = { x: S.x + 0.5 * S.w, y: S.y + 0.962 * S.h - 19 * u }
  const cornerW = Math.max(cs, th + 8 + bw) + 10
  const cornerH = Math.max(cs, th + 8 + bh) + 10
  const keep = [
    { x: clip.x - 8, y: clip.y - 30, w: clip.w + 16, h: S.y + 0.962 * S.h + 8 - (clip.y - 30) }, // the feed, its header, the OpenCode bar
    { x: hd.x - hd.R * 1.3, y: hd.y - hd.R * 1.4, w: hd.R * 2.6, h: hd.R * 2.8 },
    ...pods.map((p) => ({ x: p.x - ps * 0.85, y: p.y - ps * 0.7, w: ps * 1.7, h: ps * 1.75 })),
    { x: 0, y: top - 6, w: cornerW, h: cornerH },
    { x: W - cornerW, y: top - 6, w: cornerW, h: cornerH },
    { x: 0, y: bottom - cs - 6, w: cs + 10, h: cs + 12 },
    { x: W - cs - 10, y: bottom - cs - 6, w: cs + 10, h: cs + 12 },
  ]
  // A grid of slots over the page; the forty free ones nearest the feed hold the agents.
  let cards = []
  let cw = 0
  let ch = 0
  for (const sc of [1, 0.86, 0.74, 0.64, 0.56, 0.5]) {
    cw = clamp(W * 0.084, small ? 74 : 92, 128) * sc
    ch = Math.round(cw * 0.44)
    const gap = Math.max(5, cw * 0.07)
    const cols = Math.floor((W - 16 + gap) / (cw + gap))
    const rows = Math.floor((bottom - top + gap) / (ch + gap))
    if (cols < 1 || rows < 1) continue
    const gx = 8 + (W - 16 - (cols * (cw + gap) - gap)) / 2
    const gy = top + (bottom - top - (rows * (ch + gap) - gap)) / 2
    const free = []
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const rect = { x: gx + c * (cw + gap), y: gy + r * (ch + gap), w: cw, h: ch }
        if (keep.some((k) => rectHit(rect, k))) continue
        const cx = rect.x + cw / 2
        const cy = rect.y + ch / 2
        const dx = Math.max(clip.x - cx, 0, cx - clip.x - clip.w)
        const dy = Math.max(clip.y - cy, 0, cy - clip.y - clip.h)
        free.push({ cx, cy, d: Math.hypot(dx, dy) })
      }
    }
    cards = free
    if (free.length >= AGENTS.length) break
  }
  cards.sort((a, b) => a.d - b.d || a.cy - b.cy || a.cx - b.cx)
  cards = cards.slice(0, AGENTS.length)
  // Very small screens: the rest stack, offset, on the nearest ones.
  const base = cards.length ? cards.slice() : [{ cx: hub.x, cy: hub.y - 40, d: 0 }]
  for (let i = cards.length; i < AGENTS.length; i++) {
    const b = base[i % base.length]
    const n = Math.floor(i / base.length)
    cards.push({ cx: b.cx + n * 6, cy: b.cy + n * 6, d: b.d })
  }
  // Clockwise from the top left, so the burst sweeps round the feed.
  const ccx = clip.x + clip.w / 2
  const ccy = clip.y + clip.h / 2
  const from = Math.atan2(-clip.h, -clip.w)
  const ang = (c) => (((Math.atan2(c.cy - ccy, c.cx - ccx) - from) % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2)
  cards.sort((a, b) => ang(a) - ang(b))
  L.fin = { top, bottom, cs, th, clamps, badges, bfs, ps, pods, clip, hub, cards, cw, ch }
  return L.fin
}

// ── 20 Hz Hue strobe ──
const STROBE = [CRIMSON, [214, 240, 255], [4, 4, 6]]
function strobeState(t) {
  if (t < T.hue || t >= T.snap) return null
  const idx = Math.floor((t - T.hue) * 60) % 3 // three colours a cycle, twenty cycles a second
  return { idx, col: STROBE[idx], on: ss(T.hue - 0.02, T.hue + 0.06, t) }
}

function drawStrobe(ctx, L, t, F) {
  const st = strobeState(t)
  if (!st) return
  const { W, H } = L
  const cx = W / 2
  const cy = H / 2
  const r1 = Math.hypot(W, H) * 0.56
  ctx.save()
  if (F.reduced) {
    // prefers-reduced-motion: a calm, steady emergency glow instead of the flashes.
    const g = ctx.createRadialGradient(cx, cy, Math.min(W, H) * 0.3, cx, cy, r1)
    g.addColorStop(0, rgba(CRIMSON, 0))
    g.addColorStop(1, rgba(CRIMSON, 0.2 * st.on))
    ctx.fillStyle = g
    ctx.fillRect(0, 0, W, H)
    ctx.restore()
    return
  }
  // Full power for the Hue line, then it sits under the alarm and the clip's own strobes.
  const level = st.on * (t < T.db1 ? 1 : t < T.chaos ? 0.62 : 0.5)
  if (st.idx === 0) {
    const g = ctx.createRadialGradient(cx, cy, Math.min(W, H) * 0.2, cx, cy, r1)
    g.addColorStop(0, rgba([255, 46, 34], 0.12 * level))
    g.addColorStop(1, rgba(CRIMSON, 0.36 * level))
    ctx.fillStyle = g
  } else if (st.idx === 1) {
    const g = ctx.createRadialGradient(cx, -H * 0.1, 0, cx, -H * 0.1, r1 * 1.3)
    g.addColorStop(0, rgba([230, 247, 255], 0.34 * level))
    g.addColorStop(1, rgba([160, 220, 255], 0.14 * level))
    ctx.fillStyle = g
  } else {
    ctx.fillStyle = rgba(BLACK, 0.3 * level)
  }
  ctx.fillRect(0, 0, W, H)
  ctx.restore()
}

// ── the forty sub-agents ──
function cardPose(c, i, t, hub) {
  const sp = spawnAt(i)
  if (t < sp) return null
  const fk = clamp((t - sp) / 0.46, 0, 1)
  const e = easeOut(fk)
  const r1 = Math.hypot(c.cx - hub.x, c.cy - hub.y)
  const a1 = Math.atan2(c.cy - hub.y, c.cx - hub.x)
  const r = r1 * e
  const a = a1 - (1 - e) * 0.9 // they sweep out of the OpenCode bar, all turning the same way
  let x = hub.x + Math.cos(a) * r
  let y = hub.y + Math.sin(a) * r
  let s = lerp(0.25, 1, easeOutBack(fk))
  let al = ss(0, 0.12, fk)
  if (t >= T.snap) {
    const k = easeInOut((t - T.snap - (i % 8) * 0.006) / (SNAP - 0.05))
    x = lerp(x, hub.x, k)
    y = lerp(y, hub.y, k)
    s *= lerp(1, 0.15, k)
    al *= 1 - k
  }
  return { x, y, s, a: al, settle: fk }
}

function drawAgentCard(ctx, i, p, cw, ch, t, st, still) {
  const [name, , cmd, result] = AGENTS[i]
  const pad = Math.max(4, cw * 0.065)
  const fs = Math.max(5, cw * 0.066)
  const sp = spawnAt(i)
  const dn = doneAt(i)
  const ex = execAt(i)
  const done = t >= dn
  const exec = t >= ex
  const flash = st ? st.idx : -1
  ctx.save()
  ctx.globalAlpha *= p.a
  ctx.translate(p.x, p.y)
  ctx.scale(p.s, p.s)
  ctx.translate(-cw / 2, -ch / 2)
  const rad = Math.max(3, cw * 0.05)
  rr(ctx, 0, 0, cw, ch, rad)
  ctx.fillStyle = "rgba(9,10,12,0.95)"
  ctx.fill()
  const sheen = ctx.createLinearGradient(0, 0, 0, ch)
  sheen.addColorStop(0, exec ? rgba(GREEN, flash === 1 ? 0.2 : 0.1) : flash === 1 ? "rgba(214,240,255,0.1)" : "rgba(255,255,255,0.045)")
  sheen.addColorStop(0.6, "rgba(255,255,255,0)")
  ctx.fillStyle = sheen
  ctx.fill()
  ctx.lineWidth = 1 / Math.max(0.3, p.s)
  ctx.strokeStyle = exec
    ? rgba(GREEN, flash === 2 ? 0.4 : 0.85)
    : flash === 0
      ? rgba(CRIMSON, 0.85)
      : flash === 1
        ? "rgba(225,246,255,0.9)"
        : done
          ? rgba(CYAN, 0.42)
          : "rgba(255,255,255,0.14)"
  ctx.stroke()

  // OC-01 · SMART_LOCKS                RUN
  const hy = pad + fs * 0.55
  const dotC = exec ? GREEN : done ? CYAN : AMBER
  const dotA = exec || done || still ? 1 : Math.floor(t * 7 + i) % 2 ? 1 : 0.35
  const dr = fs * 0.3
  const dx = pad + dr
  const glow = ctx.createRadialGradient(dx, hy, 0, dx, hy, dr * 3.4)
  glow.addColorStop(0, rgba(dotC, 0.45 * dotA))
  glow.addColorStop(1, rgba(dotC, 0))
  ctx.fillStyle = glow
  ctx.fillRect(dx - dr * 3.4, hy - dr * 3.4, dr * 6.8, dr * 6.8)
  ctx.beginPath()
  ctx.arc(dx, hy, dr, 0, Math.PI * 2)
  ctx.fillStyle = rgba(dotC, dotA)
  ctx.fill()
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  font(ctx, 700, fs, MONO)
  ctx.fillStyle = "#f3f3f1"
  const idX = dx + dr + fs * 0.45
  const id = "OC-" + pad2(i + 1)
  ctx.fillText(id, idX, hy)
  const idW = ctx.measureText(id).width
  font(ctx, 600, fs * 0.86, MONO)
  ctx.textAlign = "right"
  ctx.fillStyle = rgba(dotC, 0.95)
  const label = exec ? "EXEC" : done ? "OK" : "RUN"
  ctx.fillText(label, cw - pad, hy)
  const lw = ctx.measureText(label).width
  font(ctx, 500, fs, MONO)
  ctx.textAlign = "left"
  ctx.fillStyle = rgba(INK, 0.5)
  ctx.fillText(ellipsize(ctx, "· " + name, cw - pad - lw - fs * 0.5 - (idX + idW + fs * 0.35)), idX + idW + fs * 0.35, hy)

  // Two terminal rows that scroll: the command, its result, then EXECUTED.
  const rowA = ch * 0.47
  const rowB = ch * 0.69
  const step = rowB - rowA
  const lines = [{ text: "$ " + cmd, at: sp + 0.18, kind: "cmd" }]
  if (done) lines.push({ text: "→ " + result, at: dn, kind: "out" })
  if (exec) lines.push({ text: "✓ EXECUTED", at: ex, kind: "exec" })
  const n = lines.length
  const k = n > 1 ? easeOut((t - lines[n - 1].at) / 0.16) : 1
  ctx.save()
  ctx.beginPath()
  ctx.rect(0, hy + fs * 0.62, cw, rowB + fs * 0.62 - (hy + fs * 0.62))
  ctx.clip()
  for (let j = 0; j < n; j++) {
    const rank = n - 1 - j
    const y = n === 1 ? rowA : rowB - rank * step + (1 - k) * step
    if (y < rowA - step * 0.95) continue
    const ln = lines[j]
    const newest = rank === 0
    let text = ln.text
    if (ln.kind === "cmd" && n === 1) text = text.slice(0, Math.ceil(text.length * clamp((t - ln.at) / 0.45, 0, 1)))
    if (!text) continue
    font(ctx, ln.kind === "exec" ? 700 : 500, fs * 0.94, MONO)
    text = ellipsize(ctx, text, cw - pad * 2)
    if (ln.kind === "exec") ctx.fillStyle = rgba(GREEN, still || Math.floor(t * 10) % 2 ? 1 : 0.62)
    else if (ln.kind === "cmd") ctx.fillStyle = newest ? rgba([200, 236, 244], 0.9) : rgba(INK, 0.38)
    else ctx.fillStyle = newest ? rgba(INK, 0.82) : rgba(INK, 0.4)
    ctx.fillText(text, pad, y)
  }
  if (n === 1 && t > lines[0].at + 0.5) {
    font(ctx, 500, fs * 0.94, MONO)
    ctx.fillStyle = rgba(INK, 0.34)
    ctx.fillText("running" + ".".repeat(1 + (Math.floor(t * 6 + i) % 3)), pad, rowB)
  }
  ctx.restore()

  // Progress.
  const py = ch - pad * 0.95
  const bh = Math.max(1.5, ch * 0.045)
  rr(ctx, pad, py - bh / 2, cw - pad * 2, bh, bh / 2)
  ctx.fillStyle = "rgba(255,255,255,0.08)"
  ctx.fill()
  const prog = done ? 1 : 0.94 * easeOut(clamp((t - sp) / Math.max(0.4, dn - sp), 0, 1))
  rr(ctx, pad, py - bh / 2, (cw - pad * 2) * prog, bh, bh / 2)
  ctx.fillStyle = rgba(exec ? GREEN : done ? CYAN : AMBER, 0.95)
  ctx.fill()
  ctx.restore()
}

function drawSwarm(ctx, L, t, F) {
  if (t < T.spawn || t >= T.clean) return
  const fl = finaleLayout(L)
  const { cards, cw, ch, clip, hub } = fl
  const st = F.reduced ? null : strobeState(t) // reduced motion: the cards hold steady
  const poses = cards.map((c, i) => cardPose(c, i, t, hub))
  ctx.save()
  ctx.lineCap = "round"
  // The bar fires: two rings out of it as the agents launch.
  for (const [delay, A] of [
    [0, 1],
    [0.09, 0.6],
  ]) {
    const age = t - T.spawn - delay
    if (age < 0 || age > 0.8) continue
    ctx.beginPath()
    ctx.arc(hub.x, hub.y, easeOut(age / 0.8) * Math.hypot(L.W, L.H) * 0.62, 0, Math.PI * 2)
    ctx.lineWidth = 2
    ctx.strokeStyle = rgba(CYAN, 0.5 * A * (1 - age / 0.8))
    ctx.stroke()
  }
  // Filaments: every agent wired to the live feed, with data running along them.
  poses.forEach((p, i) => {
    if (!p || p.settle < 0.55 || p.a < 0.02) return
    const tx = clamp(p.x, clip.x, clip.x + clip.w)
    const ty = clamp(p.y, clip.y, clip.y + clip.h)
    const ax = clamp(tx, p.x - (cw * p.s) / 2, p.x + (cw * p.s) / 2)
    const ay = clamp(ty, p.y - (ch * p.s) / 2, p.y + (ch * p.s) / 2)
    const len = Math.hypot(tx - ax, ty - ay)
    if (len < 4) return
    const bend = len * 0.18 * (i % 2 ? 1 : -1)
    const mx = (ax + tx) / 2 - ((ty - ay) / len) * bend
    const my = (ay + ty) / 2 + ((tx - ax) / len) * bend
    const col = t >= execAt(i) ? GREEN : CYAN
    const a = p.a * ss(0.55, 0.9, p.settle)
    ctx.beginPath()
    ctx.moveTo(ax, ay)
    ctx.quadraticCurveTo(mx, my, tx, ty)
    ctx.setLineDash([])
    ctx.lineWidth = 3
    ctx.strokeStyle = rgba(col, 0.07 * a)
    ctx.stroke()
    ctx.lineWidth = 1
    ctx.strokeStyle = rgba(col, 0.3 * a)
    ctx.stroke()
    ctx.setLineDash([2, 12])
    ctx.lineDashOffset = -(t * 90 + i * 5)
    ctx.lineWidth = 1.6
    ctx.strokeStyle = rgba(mixc(col, WHITE, 0.5), 0.9 * a)
    ctx.stroke()
    ctx.setLineDash([])
    ctx.beginPath()
    ctx.arc(tx, ty, 1.8, 0, Math.PI * 2)
    ctx.fillStyle = rgba(col, 0.9 * a)
    ctx.fill()
  })
  // Motion trails while they fly.
  poses.forEach((p, i) => {
    if (!p || p.settle >= 1 || t >= T.snap) return
    const q = cardPose(cards[i], i, t - 0.05, hub) || { x: hub.x, y: hub.y }
    const g = ctx.createLinearGradient(q.x, q.y, p.x, p.y)
    g.addColorStop(0, rgba(CYAN, 0))
    g.addColorStop(1, rgba(CYAN, 0.3 * p.a))
    ctx.beginPath()
    ctx.moveTo(q.x, q.y)
    ctx.lineTo(p.x, p.y)
    ctx.lineWidth = Math.max(1.5, ch * 0.14 * p.s)
    ctx.strokeStyle = g
    ctx.stroke()
  })
  ctx.restore()
  poses.forEach((p, i) => {
    if (p && p.a > 0.01) drawAgentCard(ctx, i, p, cw, ch, t, st, F.reduced)
  })
}

// ── deadbolts ──
function bracketPath(ctx, S, th) {
  const r = th * 0.5
  ctx.beginPath()
  ctx.moveTo(r, 0)
  ctx.lineTo(S - th * 0.18, 0)
  ctx.quadraticCurveTo(S, 0, S, th * 0.18)
  ctx.lineTo(S, th - th * 0.18)
  ctx.quadraticCurveTo(S, th, S - th * 0.18, th)
  ctx.lineTo(th, th)
  ctx.lineTo(th, S - th * 0.18)
  ctx.quadraticCurveTo(th, S, th - th * 0.18, S)
  ctx.lineTo(th * 0.18, S)
  ctx.quadraticCurveTo(0, S, 0, S - th * 0.18)
  ctx.lineTo(0, r)
  ctx.quadraticCurveTo(0, 0, r, 0)
  ctx.closePath()
}

function screw(ctx, x, y, r, rot) {
  const g = ctx.createRadialGradient(x - r * 0.3, y - r * 0.3, 0, x, y, r)
  g.addColorStop(0, "#eef0f3")
  g.addColorStop(1, "#5a5f67")
  ctx.beginPath()
  ctx.arc(x, y, r, 0, Math.PI * 2)
  ctx.fillStyle = g
  ctx.fill()
  ctx.strokeStyle = "rgba(0,0,0,0.55)"
  ctx.lineWidth = Math.max(0.6, r * 0.28)
  ctx.beginPath()
  ctx.moveTo(x - Math.cos(rot) * r * 0.7, y - Math.sin(rot) * r * 0.7)
  ctx.lineTo(x + Math.cos(rot) * r * 0.7, y + Math.sin(rot) * r * 0.7)
  ctx.stroke()
}

function drawClamp(ctx, c, S, th, t, idx) {
  const fly = easeIn((t - (T.lock - 0.14)) / 0.14) // accelerating, heavy
  ctx.save()
  ctx.translate(c.x, c.y)
  ctx.scale(c.sx, c.sy)
  if (t < T.lock) {
    // Arming: the target outline blinks where the steel will land.
    const g = ss(T.lockArm, T.lockArm + 0.15, t) * (Math.floor(t * 8) % 2 ? 1 : 0.5) * (1 - fly)
    if (g > 0.01) {
      bracketPath(ctx, S, th)
      ctx.setLineDash([4, 4])
      ctx.lineWidth = 1.2
      ctx.strokeStyle = rgba(CYAN, 0.75 * g)
      ctx.stroke()
      ctx.setLineDash([])
    }
  }
  if (fly <= 0) {
    ctx.restore()
    return
  }
  let off = (1 - fly) * S * 1.7
  if (t >= T.lock) {
    const d = t - T.lock
    off = -S * 0.06 * Math.exp(-d * 12) * Math.sin(d * 42) // the rebound off the frame
  }
  if (t >= T.snap) off += easeIn((t - T.snap) / SNAP) * S * 1.9
  ctx.translate(-off, -off)

  // The bolt shoots out of the horizontal arm just after impact.
  const bk = t < T.lock + 0.03 ? 0 : easeOutBack((t - T.lock - 0.03) / 0.1)
  const boltL = S * 0.55
  const bh = th * 0.52
  if (bk > 0) {
    const bx0 = S * 0.55
    const bx1 = S + boltL * bk
    const g = ctx.createLinearGradient(0, th / 2 - bh / 2, 0, th / 2 + bh / 2)
    g.addColorStop(0, "#f3f5f8")
    g.addColorStop(0.35, "#a4abb5")
    g.addColorStop(0.7, "#525861")
    g.addColorStop(1, "#c3c8cf")
    rr(ctx, bx0, th / 2 - bh / 2, bx1 - bx0, bh, bh * 0.35)
    ctx.fillStyle = g
    ctx.fill()
    ctx.strokeStyle = "rgba(0,0,0,0.45)"
    ctx.lineWidth = 0.8
    ctx.stroke()
  }
  // Machined steel.
  bracketPath(ctx, S, th)
  const mg = ctx.createLinearGradient(0, 0, S * 0.75, S * 0.75)
  mg.addColorStop(0, "#d6dae0")
  mg.addColorStop(0.16, "#8d939c")
  mg.addColorStop(0.5, "#4a4f57")
  mg.addColorStop(1, "#24272c")
  ctx.fillStyle = mg
  ctx.fill()
  ctx.lineWidth = 1
  ctx.strokeStyle = "rgba(255,255,255,0.32)"
  ctx.stroke()
  ctx.save()
  bracketPath(ctx, S, th)
  ctx.clip()
  ctx.lineWidth = 0.8
  for (const f of [0.34, 0.66]) {
    ctx.strokeStyle = "rgba(0,0,0,0.28)"
    ctx.beginPath()
    ctx.moveTo(th * 1.25, th * f)
    ctx.lineTo(S * 0.94, th * f)
    ctx.moveTo(th * f, th * 1.25)
    ctx.lineTo(th * f, S * 0.94)
    ctx.stroke()
    ctx.strokeStyle = "rgba(255,255,255,0.1)"
    ctx.beginPath()
    ctx.moveTo(th * 1.25, th * f + 0.8)
    ctx.lineTo(S * 0.94, th * f + 0.8)
    ctx.moveTo(th * f + 0.8, th * 1.25)
    ctx.lineTo(th * f + 0.8, S * 0.94)
    ctx.stroke()
  }
  ctx.strokeStyle = "rgba(0,0,0,0.5)"
  ctx.lineWidth = 1.5
  ctx.beginPath()
  ctx.moveTo(S, th)
  ctx.lineTo(th, th)
  ctx.lineTo(th, S)
  ctx.stroke()
  ctx.restore()
  screw(ctx, S * 0.8, th * 0.5, th * 0.2, 0.7 + idx)
  screw(ctx, th * 0.5, S * 0.8, th * 0.2, 2.1 + idx)
  // Status LED: amber while it lands, green once it holds.
  const locked = t >= T.lock
  const lc = locked ? GREEN : AMBER
  const lg = ctx.createRadialGradient(th * 0.5, th * 0.5, 0, th * 0.5, th * 0.5, th * 0.9)
  lg.addColorStop(0, rgba(lc, 0.7))
  lg.addColorStop(1, rgba(lc, 0))
  ctx.fillStyle = lg
  ctx.fillRect(-th * 0.4, -th * 0.4, th * 1.8, th * 1.8)
  ctx.beginPath()
  ctx.arc(th * 0.5, th * 0.5, th * 0.17, 0, Math.PI * 2)
  ctx.fillStyle = rgba(mixc(lc, WHITE, 0.35), 1)
  ctx.fill()
  ctx.restore()

  // Impact: a white flash, two metal shock arcs and sparks thrown off the corner.
  const d = t - T.lock
  if (d < 0 || d > 0.8 || t >= T.snap) return
  const dir = Math.atan2(c.sy, c.sx)
  ctx.save()
  const fl = 0.55 * decay(t, T.lock, 10)
  if (fl > 0.005) {
    const g = ctx.createRadialGradient(c.x, c.y, 0, c.x, c.y, S * 2.2)
    g.addColorStop(0, rgba(WHITE, fl))
    g.addColorStop(1, rgba(WHITE, 0))
    ctx.fillStyle = g
    ctx.fillRect(c.x - S * 2.2, c.y - S * 2.2, S * 4.4, S * 4.4)
  }
  for (const k of [0, 0.07]) {
    const age = d - k
    if (age < 0 || age > 0.6) continue
    const fade = Math.pow(1 - age / 0.6, 2)
    ctx.beginPath()
    ctx.arc(c.x, c.y, S * 0.6 + age * S * 7, dir - 1.15, dir + 1.15)
    ctx.lineWidth = 3 * fade + 0.5
    ctx.strokeStyle = rgba([235, 242, 250], 0.65 * fade)
    ctx.stroke()
  }
  ctx.lineCap = "round"
  for (let j = 0; j < 12; j++) {
    const life = 0.35 + hash(j * 1.7 + idx * 9.1) * 0.35
    if (d > life) continue
    const a = dir + (hash(j * 2.3 + idx * 4.7) - 0.5) * 1.9
    const v = 260 + hash(j * 3.1 + idx * 1.3) * 520
    const pos = (q) => [c.x + Math.cos(a) * v * q, c.y + Math.sin(a) * v * q + 600 * q * q]
    const [x1, y1] = pos(d)
    const [x0, y0] = pos(Math.max(0, d - 0.03))
    const k = d / life
    ctx.beginPath()
    ctx.moveTo(x0, y0)
    ctx.lineTo(x1, y1)
    ctx.lineWidth = 1.8 * (1 - k) + 0.4
    ctx.strokeStyle = rgba(mixc([255, 250, 230], AMBER, k), 1 - k)
    ctx.stroke()
  }
  ctx.restore()
}

function drawLockBadge(ctx, b, fs, t) {
  const d = t - (T.lock + 0.06)
  if (d < 0) return
  const a = ss(0, 0.05, d) * chaosK(t)
  if (a <= 0.001) return
  const sc = lerp(1.35, 1, easeOutBack(d / 0.24))
  ctx.save()
  ctx.globalAlpha *= a
  font(ctx, 700, fs, MONO)
  const head = b.text + ": "
  const hw = ctx.measureText(head).width
  const lw = ctx.measureText("LOCKED").width
  const w = fs * 2.2 + hw + lw + fs * 0.9
  const h = fs * 2.2
  const x = b.align === "left" ? b.x : b.x - w
  ctx.translate(x + w / 2, b.y + h / 2)
  ctx.scale(sc, sc)
  ctx.translate(-w / 2, -h / 2)
  rr(ctx, 0, 0, w, h, 4)
  ctx.fillStyle = "rgba(7,10,8,0.94)"
  ctx.fill()
  ctx.lineWidth = 1
  ctx.strokeStyle = rgba(GREEN, 0.6)
  ctx.stroke()
  const lg = ctx.createRadialGradient(fs * 1.05, h / 2, 0, fs * 1.05, h / 2, fs * 0.9)
  lg.addColorStop(0, rgba(GREEN, 0.6))
  lg.addColorStop(1, rgba(GREEN, 0))
  ctx.fillStyle = lg
  ctx.fillRect(fs * 0.15, h / 2 - fs * 0.9, fs * 1.8, fs * 1.8)
  ctx.beginPath()
  ctx.arc(fs * 1.05, h / 2, fs * 0.28, 0, Math.PI * 2)
  ctx.fillStyle = rgba(mixc(GREEN, WHITE, 0.3), 1)
  ctx.fill()
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  ctx.fillStyle = "rgba(236,247,238,0.92)"
  ctx.fillText(head, fs * 1.9, h / 2 + 0.5)
  ctx.fillStyle = rgba(GREEN, 1)
  ctx.fillText("LOCKED", fs * 1.9 + hw, h / 2 + 0.5)
  const fl = decay(t, T.lock + 0.06, 12)
  if (fl > 0.01) {
    rr(ctx, 0, 0, w, h, 4)
    ctx.fillStyle = rgba(WHITE, 0.7 * fl)
    ctx.fill()
  }
  ctx.restore()
}

function drawLocks(ctx, L, t) {
  if (t < T.lockArm || t >= T.clean) return
  const fl = finaleLayout(L)
  fl.clamps.forEach((c, i) => drawClamp(ctx, c, fl.cs, fl.th, t, i))
  for (const b of fl.badges) drawLockBadge(ctx, b, fl.bfs, t)
}

// ── HomePods at 100 dB ──
const POD_EMITS = (() => {
  const list = [
    [T.db1, 1],
    [T.db2, 1],
    [T.db3, 1.3],
  ]
  for (let i = 1; T.db3 + i * 0.32 < T.slam; i++) list.push([T.db3 + i * 0.32, 0.5])
  return list
})()

function drawPod(ctx, p, ps, t, side, still) {
  const sc = easeOutBack((t - T.pods - side * 0.08) / 0.32) * chaosK(t)
  if (sc <= 0.01) return
  const alarm = t >= T.db1
  const b = Math.floor(t * 30)
  const jx = alarm && !still ? (hash(b * 1.1 + side * 7.7) - 0.5) * ps * 0.06 : 0
  const jy = alarm && !still ? (hash(b * 2.3 + side * 3.1) - 0.5) * ps * 0.04 : 0
  const w = ps * 0.8
  const h = ps
  ctx.save()
  ctx.translate(p.x + jx, p.y + jy)
  ctx.scale(sc, sc)
  const sh = ctx.createRadialGradient(0, h * 0.52, 0, 0, h * 0.52, w * 0.8)
  sh.addColorStop(0, "rgba(0,0,0,0.6)")
  sh.addColorStop(1, "rgba(0,0,0,0)")
  ctx.fillStyle = sh
  ctx.fillRect(-w, h * 0.3, w * 2, h * 0.5)
  rr(ctx, -w / 2, -h / 2, w, h, w * 0.42)
  const bg = ctx.createLinearGradient(-w / 2, 0, w / 2, 0)
  bg.addColorStop(0, "#0e0f11")
  bg.addColorStop(0.38, "#2f3036")
  bg.addColorStop(0.55, "#3b3d43")
  bg.addColorStop(1, "#111215")
  ctx.fillStyle = bg
  ctx.fill()
  ctx.save()
  ctx.clip()
  ctx.fillStyle = "rgba(255,255,255,0.05)"
  for (let y = -h / 2 + 3; y < h / 2; y += 3) ctx.fillRect(-w / 2, y, w, 1)
  ctx.restore()
  ctx.lineWidth = 1
  ctx.strokeStyle = "rgba(255,255,255,0.1)"
  ctx.stroke()
  // The touch surface on top, glowing with the alarm.
  const ty = -h / 2 + h * 0.08
  ctx.beginPath()
  ctx.ellipse(0, ty, w * 0.4, w * 0.11, 0, 0, Math.PI * 2)
  ctx.fillStyle = "#050506"
  ctx.fill()
  const pulse = alarm && !still ? 0.6 + 0.4 * Math.abs(Math.sin(t * 19)) : alarm ? 0.85 : 0.6
  const tg = ctx.createRadialGradient(0, ty, 0, 0, ty, w * 0.38)
  tg.addColorStop(0, alarm ? rgba([255, 230, 225], pulse) : rgba(CYAN, 0.8))
  tg.addColorStop(0.5, alarm ? rgba(CRIMSON, 0.8 * pulse) : rgba([190, 90, 255], 0.6))
  tg.addColorStop(1, rgba(CRIMSON, 0))
  ctx.fillStyle = tg
  ctx.beginPath()
  ctx.ellipse(0, ty, w * 0.36, w * 0.09, 0, 0, Math.PI * 2)
  ctx.fill()
  // 100 dB and a level meter.
  const ly = h / 2 + ps * 0.3
  font(ctx, 700, ps * 0.22, MONO)
  ctx.textAlign = "center"
  ctx.textBaseline = "middle"
  ctx.fillStyle = alarm ? rgba([255, 214, 208], still || Math.floor(t * 8) % 2 ? 1 : 0.7) : rgba(INK, 0.6)
  ctx.fillText(alarm ? "100 dB" : "HomePod", 0, ly)
  if (alarm) {
    const n = 8
    const mw = w * 0.9
    for (let i = 0; i < n; i++) {
      const lv = clamp(0.75 + 0.25 * hash(b * 0.7 + i * 1.3 + side), 0, 1)
      const on = i / n < lv
      ctx.fillStyle = on ? rgba(i > 5 ? CRIMSON : i > 3 ? AMBER : GREEN, 0.95) : "rgba(255,255,255,0.1)"
      ctx.fillRect(-mw / 2 + (i * mw) / n, ly + ps * 0.2, mw / n - 1.5, Math.max(2, ps * 0.06))
    }
  }
  ctx.restore()
}

function drawPods(ctx, L, t, F) {
  if (t < T.pods || t >= T.clean) return
  const fl = finaleLayout(L)
  const ck = chaosK(t)
  const V = Math.hypot(L.W, L.H) * 0.75
  ctx.save()
  for (const p of fl.pods) {
    for (const [at, A] of POD_EMITS) {
      const life = A >= 1 ? 1.25 : 0.9
      const age0 = t - at
      if (age0 < 0 || age0 > life + 0.14) continue
      if (A >= 1 && age0 < 0.3) {
        const fl0 = 0.4 * Math.exp(-age0 * 9) * ck
        const g = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, fl.ps * 3)
        g.addColorStop(0, rgba([255, 235, 230], fl0))
        g.addColorStop(1, rgba(CRIMSON, 0))
        ctx.fillStyle = g
        ctx.fillRect(p.x - fl.ps * 3, p.y - fl.ps * 3, fl.ps * 6, fl.ps * 6)
      }
      for (let j = 0; j < 3; j++) {
        const age = age0 - j * 0.06
        if (age < 0 || age > life) continue
        const fade = Math.pow(1 - age / life, 2) * ck
        const r = fl.ps * 0.55 + age * V * (A >= 1 ? 1 : 0.7)
        ctx.beginPath()
        ctx.arc(p.x, p.y, r, 0, Math.PI * 2)
        ctx.lineWidth = (A >= 1 ? 11 : 6) * (1 - age / life) + 1
        ctx.strokeStyle = rgba(CRIMSON, 0.16 * fade * Math.min(1, A))
        ctx.stroke()
        ctx.lineWidth = j ? 1 : 1.8
        ctx.strokeStyle = rgba([255, 236, 232], (j ? 0.3 : 0.6) * fade * Math.min(1, A))
        ctx.stroke()
      }
    }
  }
  ctx.restore()
  fl.pods.forEach((p, i) => drawPod(ctx, p, fl.ps, t, i, F.reduced))
}

// ── fire sprinklers ──
function lensDrop(ctx, x, y, r, y0, a, stretch) {
  if (a <= 0.01) return
  if (y - y0 > r) {
    ctx.beginPath()
    ctx.moveTo(x, y0)
    ctx.lineTo(x, y - r * 0.6)
    ctx.lineWidth = r * 0.55
    ctx.strokeStyle = rgba([215, 235, 255], 0.12 * a)
    ctx.stroke()
  }
  ctx.save()
  ctx.translate(x, y)
  ctx.scale(1, 1 + stretch)
  const g = ctx.createRadialGradient(r * 0.15, r * 0.25, r * 0.1, 0, 0, r)
  g.addColorStop(0, rgba([240, 248, 255], 0.3 * a))
  g.addColorStop(0.7, rgba([120, 150, 180], 0.1 * a))
  g.addColorStop(1, rgba([8, 12, 18], 0.45 * a))
  ctx.beginPath()
  ctx.arc(0, 0, r, 0, Math.PI * 2)
  ctx.fillStyle = g
  ctx.fill()
  ctx.lineWidth = Math.max(0.6, r * 0.1)
  ctx.strokeStyle = rgba(WHITE, 0.24 * a)
  ctx.stroke()
  ctx.beginPath()
  ctx.arc(0, 0, r * 0.78, Math.PI * 0.15, Math.PI * 0.65)
  ctx.lineWidth = Math.max(0.6, r * 0.12)
  ctx.strokeStyle = rgba(WHITE, 0.35 * a)
  ctx.stroke()
  ctx.beginPath()
  ctx.ellipse(-r * 0.34, -r * 0.38, r * 0.26, r * 0.17, -0.6, 0, Math.PI * 2)
  ctx.fillStyle = rgba(WHITE, 0.9 * a)
  ctx.fill()
  ctx.restore()
}

function drawWater(ctx, L, t, F) {
  if (t < T.spray || t >= T.clean) return
  const { W, H } = L
  const ck = chaosK(t)
  const d = t - T.spray
  const front = d * H * 3.4 // the sheet erupts down the page from the top
  const sc = clamp(W / 1440, 0.55, 1.3)
  const slope = -0.34 // falling down and to the left
  ctx.save()
  // Mist that rolls down with the spray, its leading edge soft.
  const reach = Math.min(H, front)
  if (reach > 1) {
    const mist = ctx.createLinearGradient(0, 0, 0, reach)
    mist.addColorStop(0, rgba([205, 228, 246], 0.11 * ck))
    mist.addColorStop(clamp(1 - 90 / reach, 0, 1), rgba([205, 228, 246], (front > H ? 0.05 : 0.07) * ck))
    mist.addColorStop(1, rgba([205, 228, 246], front > H ? 0.04 * ck : 0))
    ctx.fillStyle = mist
    ctx.fillRect(0, 0, W, reach)
  }
  ctx.beginPath()
  ctx.rect(0, 0, W, reach)
  ctx.clip()
  ctx.lineCap = "round"
  const N = F.reduced ? 36 : L.small ? 90 : 170
  for (let i = 0; i < N; i++) {
    const h1 = hash(i * 1.37 + 0.11)
    const h2 = hash(i * 2.71 + 0.53)
    const h3 = hash(i * 3.97 + 0.29)
    const h4 = hash(i * 5.13 + 0.77)
    const sheet = i < 6 // a few wide, soft curtains of spray
    const speed = H * (sheet ? 1.1 + h1 * 0.5 : 1.7 + h1 * 1.5) * (F.reduced ? 0.35 : 1)
    const len = H * (sheet ? 0.35 + h2 * 0.3 : 0.05 + h2 * 0.15)
    const span = H + len * 2
    const yh = ((d * speed + h3 * span) % span) - len * 0.2
    const xh = h4 * (W + H * 0.4) + yh * slope
    const xt = xh - len * slope
    const yt = yh - len
    const a = (sheet ? 0.07 : 0.16 + h2 * 0.34) * ck
    ctx.beginPath()
    ctx.moveTo(xt, yt)
    ctx.lineTo(xh, yh)
    if (sheet) {
      ctx.lineWidth = (30 + h1 * 60) * sc
      ctx.strokeStyle = rgba([210, 232, 250], a)
    } else if (i % 3 === 0) {
      const g = ctx.createLinearGradient(xt, yt, xh, yh)
      g.addColorStop(0, rgba([215, 236, 255], 0))
      g.addColorStop(1, rgba([235, 246, 255], a * 1.5))
      ctx.lineWidth = (1 + h1 * 1.6) * sc
      ctx.strokeStyle = g
    } else {
      ctx.lineWidth = (0.7 + h1 * 1.2) * sc
      ctx.strokeStyle = rgba([205, 228, 250], a)
    }
    ctx.stroke()
    if (!sheet && i % 3 === 0) {
      ctx.beginPath()
      ctx.arc(xh, yh, 1.4 * sc, 0, Math.PI * 2)
      ctx.fillStyle = rgba(WHITE, Math.min(1, a * 2.4))
      ctx.fill()
    }
  }
  ctx.restore()
  // Drops landing on the lens, then sliding.
  const ND = F.reduced ? 14 : L.small ? 18 : 36
  for (let j = 0; j < ND; j++) {
    const life = 1.5 + hash(j * 1.91 + 0.3) * 2.0
    const tt = d + hash(j * 3.17 + 0.6) * life
    const cyc = Math.floor(tt / life)
    const age = tt - cyc * life
    if (t - age < T.spray + 0.08 + hash(j * 7.3) * 0.5) continue
    const sd = j * 13.7 + cyc * 3.91
    const x = hash(sd) * W
    const y0 = hash(sd + 1.3) * H * 0.85
    if (y0 > front) continue
    const r = (3.5 + hash(sd + 2.9) * 9) * sc
    const slide = age > 0.35 ? Math.pow(age - 0.35, 2) * H * (0.04 + hash(sd + 4.1) * 0.22) : 0
    const a = ss(0, 0.05, age) * (1 - ss(life - 0.3, life, age)) * ck
    lensDrop(ctx, x, y0 + slide, r, y0, a, Math.min(0.5, slide / (r * 12)))
  }
}

// ── the breaker, then aux power ──
function drawPower(ctx, L, t, poses, tilt) {
  if (t < T.breaker || t >= T.clean) return
  const { W, H } = L
  const fl = finaleLayout(L)
  ctx.save()
  if (t < T.power) {
    // The page loses power: one hot line, then dark, with only battery LEDs left glowing.
    const d = t - T.breaker
    ctx.fillStyle = rgba(BLACK, 0.95)
    ctx.fillRect(0, 0, W, H)
    if (d < 0.08) {
      const k = d / 0.08
      const lw = W * (1 - easeOut(k))
      ctx.fillStyle = rgba(WHITE, 0.85 * (1 - k))
      ctx.fillRect(W / 2 - lw / 2, H / 2 - 1.5, lw, 3)
    }
    const blink = Math.floor(t * 9) % 2 ? 0.95 : 0.45
    const led = (x, y, c, a) => {
      const g = ctx.createRadialGradient(x, y, 0, x, y, 9)
      g.addColorStop(0, rgba(c, 0.55 * a))
      g.addColorStop(1, rgba(c, 0))
      ctx.fillStyle = g
      ctx.fillRect(x - 9, y - 9, 18, 18)
      ctx.beginPath()
      ctx.arc(x, y, 1.8, 0, Math.PI * 2)
      ctx.fillStyle = rgba(c, a)
      ctx.fill()
    }
    ctx.save()
    ctx.translate(W / 2, H / 2)
    ctx.rotate(tilt || 0)
    ctx.translate(-W / 2, -H / 2)
    poses.forEach((p) => {
      if (p && p.a > 0.1) led(p.x - (fl.cw * p.s) / 2 + Math.max(4, fl.cw * 0.065) + fl.cw * 0.02, p.y - (fl.ch * p.s) / 2 + fl.cw * 0.1, AMBER, blink)
    })
    ctx.restore()
    for (const c of fl.clamps) led(c.x + c.sx * fl.th * 0.5, c.y + c.sy * fl.th * 0.5, GREEN, 1)
    ctx.restore()
    return
  }
  const d = t - T.power
  const ck = chaosK(t)
  // Blinding emergency light, then a cold HUD frame that holds until the snap.
  const flare = 0.62 * Math.exp(-d * 6.5)
  if (flare > 0.003) {
    ctx.fillStyle = rgba([205, 242, 255], flare)
    ctx.fillRect(0, 0, W, H)
  }
  if (d < 0.5) {
    const y = easeOut(d / 0.5) * H
    const g = ctx.createLinearGradient(0, y - 30, 0, y + 2)
    g.addColorStop(0, rgba(CYAN, 0))
    g.addColorStop(1, rgba(CYAN, 0.5 * (1 - d / 0.5)))
    ctx.fillStyle = g
    ctx.fillRect(0, y - 30, W, 32)
  }
  const a = ss(0, 0.2, d) * ck
  if (a > 0.01) {
    const m = 6
    ctx.lineWidth = 1
    ctx.strokeStyle = rgba(CYAN, 0.16 * a)
    ctx.strokeRect(m + 0.5, m + 0.5, W - m * 2 - 1, H - m * 2 - 1)
    ctx.lineWidth = 2
    ctx.strokeStyle = rgba(CYAN, 0.7 * a)
    const tk = 18
    for (const [x, y, sx, sy] of [
      [m, m, 1, 1],
      [W - m, m, -1, 1],
      [m, H - m, 1, -1],
      [W - m, H - m, -1, -1],
    ]) {
      ctx.beginPath()
      ctx.moveTo(x + sx * tk, y)
      ctx.lineTo(x, y)
      ctx.lineTo(x, y + sy * tk)
      ctx.stroke()
    }
  }
  // "AUX POWER · DEFENSE GRID ONLINE", briefly, over the feed.
  const la = ss(0.04, 0.12, d) * (1 - ss(1.15, 1.4, d)) * (d < 0.4 ? (Math.floor(t * 24) % 3 ? 1 : 0.4) : 1)
  if (la > 0.01) {
    const fs = clamp(W * 0.0085, 10, 12.5)
    font(ctx, 600, fs, MONO)
    const label = "AUX POWER · DEFENSE GRID ONLINE"
    const tw = ctx.measureText(label).width
    const x = fl.clip.x + fl.clip.w / 2
    const y = fl.clip.y + fs * 2.4
    rr(ctx, x - tw / 2 - fs * 1.1, y - fs * 1.05, tw + fs * 2.2, fs * 2.1, fs * 0.4)
    ctx.fillStyle = rgba([6, 10, 12], 0.9 * la)
    ctx.fill()
    ctx.lineWidth = 1
    ctx.strokeStyle = rgba(CYAN, 0.55 * la)
    ctx.stroke()
    ctx.fillStyle = rgba([200, 240, 248], la)
    ctx.textAlign = "center"
    ctx.textBaseline = "middle"
    ctx.fillText(label, x, y + 0.5)
  }
  ctx.restore()
}

// ── the 666 badge bursts ──
function drawSparks(ctx, t, anchor) {
  const d = t - T.spark
  if (d < 0 || d > 1.3 || t >= T.snap) return
  const { x, y } = anchor
  ctx.save()
  ctx.lineCap = "round"
  if (d < 0.5) {
    ctx.beginPath()
    ctx.arc(x, y, 6 + d * 170, 0, Math.PI * 2)
    ctx.lineWidth = 2
    ctx.strokeStyle = rgba([255, 220, 200], 0.75 * Math.pow(1 - d / 0.5, 2))
    ctx.stroke()
    const g = ctx.createRadialGradient(x, y, 0, x, y, 40)
    g.addColorStop(0, rgba([255, 240, 225], 0.9 * Math.exp(-d * 14)))
    g.addColorStop(1, rgba(CRIMSON, 0))
    ctx.fillStyle = g
    ctx.fillRect(x - 40, y - 40, 80, 80)
  }
  for (let i = 0; i < 30; i++) {
    const life = 0.55 + hash(i * 3.3 + 0.9) * 0.7
    if (d > life) continue
    const a = hash(i * 1.31 + 0.2) * Math.PI * 2
    const v = 160 + hash(i * 2.17 + 0.5) * 520
    const pos = (q) => [x + Math.cos(a) * v * q, y + (Math.sin(a) * v - 120) * q + 550 * q * q]
    const [x1, y1] = pos(d)
    const [x0, y0] = pos(Math.max(0, d - 0.035))
    const k = d / life
    ctx.beginPath()
    ctx.moveTo(x0, y0)
    ctx.lineTo(x1, y1)
    ctx.lineWidth = 1.8 * (1 - k) + 0.4
    ctx.strokeStyle = rgba(k < 0.4 ? mixc(WHITE, AMBER, k / 0.4) : mixc(AMBER, CRIMSON, (k - 0.4) / 0.6), 1 - k)
    ctx.stroke()
  }
  ctx.restore()
}

// ── SIGNAL LOST ──
let noiseTiles = null
function getNoise() {
  if (noiseTiles) return noiseTiles
  const tiles = []
  for (let n = 0; n < 4; n++) {
    const c = makeCanvas(320, 200)
    const g = c && c.getContext("2d")
    if (!g) return null
    const img = g.createImageData(320, 200)
    const rnd = mulberry32(1000 + n * 77)
    for (let i = 0; i < img.data.length; i += 4) {
      const v = rnd() < 0.5 ? rnd() * 80 : 110 + rnd() * 145
      img.data[i] = v
      img.data[i + 1] = v
      img.data[i + 2] = v
      img.data[i + 3] = 255
    }
    g.putImageData(img, 0, 0)
    tiles.push(c)
  }
  noiseTiles = tiles
  return tiles
}

function drawStatic(ctx, L, t, F) {
  if (t < T.slam || t >= T.snap) return
  const { W, H } = L
  const d = t - T.slam
  ctx.save()
  ctx.fillStyle = "#0b0b0c"
  ctx.fillRect(0, 0, W, H)
  const tiles = getNoise()
  if (tiles) {
    ctx.imageSmoothingEnabled = false
    const f = F.reduced ? 0 : Math.floor(t * 45) // reduced motion: one still frame of snow
    ctx.translate(f % 2 ? W : 0, 0)
    ctx.scale(f % 2 ? -1 : 1, 1)
    ctx.drawImage(tiles[f % 4], 0, 0, W, H)
  }
  ctx.restore()
  ctx.save()
  for (let k = 0; k < (F.reduced ? 0 : 3); k++) {
    const y = ((d * 1.7 + k * 0.37) % 1) * H
    ctx.fillStyle = "rgba(255,255,255,0.1)"
    ctx.fillRect(0, y, W, H * 0.035)
  }
  const flash = 1 - ss(0, 0.06, d)
  if (flash > 0) {
    ctx.fillStyle = rgba(WHITE, 0.85 * flash)
    ctx.fillRect(0, 0, W, H)
  }
  const fs = clamp(W * 0.016, 12, 22)
  font(ctx, 700, fs, MONO)
  const a1 = "SIGNAL LOST · "
  const a2 = "INTRUDER EJECTED"
  const w1 = ctx.measureText(a1).width
  const w2 = ctx.measureText(a2).width
  const tw = fs * 1.4 + w1 + w2
  const x = W / 2 - tw / 2
  const y = H / 2
  rr(ctx, x - fs, y - fs * 1.2, tw + fs * 2, fs * 2.4, fs * 0.3)
  ctx.fillStyle = "rgba(0,0,0,0.88)"
  ctx.fill()
  ctx.beginPath()
  ctx.arc(x + fs * 0.4, y, fs * 0.28, 0, Math.PI * 2)
  ctx.fillStyle = rgba(CRIMSON, 1)
  ctx.fill()
  ctx.textBaseline = "middle"
  ctx.textAlign = "left"
  ctx.fillStyle = "#f3f3f1"
  ctx.fillText(a1, x + fs * 1.4, y + 0.5)
  ctx.fillStyle = rgba(GREEN, 1)
  ctx.fillText(a2, x + fs * 1.4 + w1, y + 0.5)
  ctx.restore()
}

// ── OpenCode's bar: Dax drives the whole defense from here, then reports back ──
const DAX_HEARD = wordsBetween(RYAN_WORDS, 89.3, 92.2) // lock the doors, call 911, do something!
const DAX_STEPS = [
  { at: T.hold, text: "Hold on" },
  { at: T.spawn, text: "Spawning 40 sub-agents" },
  { at: T.lockArm, text: "Overriding smart locks" },
  { at: 96.998, text: "Breaker → off" },
  { at: 98.339, text: "Hue lights → 20 Hz strobe" },
  { at: T.pods, text: "HomePods → 100 dB alarm" },
  { at: 103.223, text: "Fire sprinklers → on" },
  { at: T.chaos, text: "40/40 sub-agents executed", ok: true },
]
const DAX_ROWS = [
  { at: T.check1, text: "Thread marked done" },
  { at: T.check2, text: "Sender blocked" },
  { at: T.check3, text: "Ordered: Wi-Fi 7 Router", sub: "Arriving tomorrow" },
]
const DAX_ROW_H = 25
const DAX_LIST = 10 + DAX_ROWS.length * DAX_ROW_H + 8

// Pane coordinates. Under the feed it spans the feed; after the snap it sits in Crypt's thread column.
function daxRect(t, w, h, u) {
  const bh = 38 * u
  const calm = t < T.snap ? 0 : easeInOut((t - T.snap) / SNAP)
  const open = clamp(easeInOut((t - 113.35) / 0.45), 0, 1)
  const dh = bh + DAX_LIST * u * open
  return { x: lerp(0.1 * w, 0.1228 * w, calm), y: 0.962 * h - dh, w: lerp(0.8 * w, 0.56 * w, calm), h: dh, bh }
}

function drawDax(ctx, t, w, h, u) {
  if (t < T.dax) return
  const kin = easeOut((t - T.dax) / 0.34)
  const a = kin * (1 - ss(T.home, T.home + 0.5, t))
  if (a <= 0.001) return
  const R = daxRect(t, w, h, u)
  const y = R.y + (1 - kin) * 0.1 * h
  const who = speakerAt(t)
  const speaking = who === "opencode"
  const talk = smoothEnv(ocEnvAt, t)
  const war = t >= T.spawn && t < T.snap
  ctx.save()
  ctx.globalAlpha *= a
  rr(ctx, R.x, y, R.w, R.h, 12 * u)
  ctx.fillStyle = "rgba(10,11,13,0.97)"
  ctx.fill()
  ctx.lineWidth = 1
  ctx.strokeStyle = war ? rgba(t >= T.chaos ? GREEN : CYAN, 0.3 + 0.15 * Math.sin(t * 9)) : "rgba(255,255,255,0.11)"
  ctx.stroke()
  if (talk > 0.01) {
    const g = ctx.createLinearGradient(R.x, 0, R.x + R.w, 0)
    g.addColorStop(0, rgba(CYAN, 0))
    g.addColorStop(0.5, rgba(CYAN, 0.6 * clamp(talk * 1.6, 0, 1)))
    g.addColorStop(1, rgba(CYAN, 0))
    ctx.fillStyle = g
    ctx.fillRect(R.x + 14 * u, y, R.w - 28 * u, Math.max(1, 1.2 * u))
  }
  const px = R.x + 16 * u
  const hy = y + R.bh / 2
  ctx.fillStyle = rgba(CYAN, speaking ? 0.95 : 0.45 + 0.2 * Math.sin(t * 3))
  ctx.beginPath()
  ctx.arc(px + 3 * u, hy, 3 * u, 0, Math.PI * 2)
  ctx.fill()
  font(ctx, 600, 12 * u, MONO)
  ctx.textAlign = "left"
  ctx.textBaseline = "middle"
  ctx.fillStyle = "#f3f3f1"
  ctx.fillText("OpenCode", px + 13 * u, hy)
  const cx = px + 13 * u + ctx.measureText("OpenCode").width + 10 * u
  let label = "home.local"
  if (t >= T.snap) label = "unknown"
  else if (t >= T.spawn) label = "agents " + pad2(clamp(Math.floor(((t - T.spawn - 0.05) / 0.92) * 40) + 1, 0, 40)) + "/40"
  const cwid = chip(ctx, cx, hy, label, u)
  // Right: state and the waveform.
  const ww = 104 * u
  const wx = R.x + R.w - 16 * u - ww
  drawWave(ctx, wx, hy, ww, 18 * u, t, 21, true)
  const state = speaking
    ? "Speaking"
    : who === "ryan"
      ? "Listening"
      : t >= T.snap
        ? t >= T.check3 + 0.3
          ? "Done"
          : "Ready"
        : t >= T.chaos
          ? "Executed"
          : t >= T.hold
            ? "Running"
            : "Ready"
  font(ctx, 500, 10.5 * u, MONO)
  ctx.textAlign = "right"
  ctx.fillStyle = rgba(INK, 0.42)
  ctx.fillText(state, wx - 10 * u, hy)
  const sx0 = wx - 10 * u - ctx.measureText(state).width - 14 * u
  // Middle: what it heard, then what it's doing right now.
  const ax = cx + cwid + 12 * u
  const aw = sx0 - ax
  ctx.textAlign = "left"
  if (aw > 20 * u) {
    if (t < T.hold) {
      const heard = joined(DAX_HEARD)
      const { n } = typedCount(DAX_HEARD, t)
      font(ctx, 400, 11.5 * u, MONO)
      ctx.fillStyle = n > 0 ? rgba(INK, 0.6) : rgba(INK, 0.3)
      ctx.fillText(ellipsize(ctx, n > 0 ? "“" + heard.slice(0, n) + (n >= heard.length ? "”" : "") : "Listening…", aw), ax, hy)
    } else if (t < T.snap) {
      let k = 0
      while (k + 1 < DAX_STEPS.length && t >= DAX_STEPS[k + 1].at) k++
      const s = DAX_STEPS[k]
      const la = ss(s.at - 0.02, s.at + 0.12, t)
      ctx.save()
      ctx.globalAlpha *= la
      const sx = ax + (1 - la) * 6 * u
      if (s.ok) checkIcon(ctx, sx + 5 * u, hy, 10 * u, rgba(GREEN, 1), clamp((t - s.at) / 0.2, 0, 1))
      else spinner(ctx, sx + 5 * u, hy, 4.5 * u, t, rgba(CYAN, 0.95), 1.4 * u)
      font(ctx, 600, 11.5 * u, MONO)
      ctx.fillStyle = s.ok ? rgba(mixc(GREEN, WHITE, 0.45), 1) : "#eef3f4"
      ctx.fillText(ellipsize(ctx, s.text, aw - 18 * u), sx + 18 * u, hy)
      ctx.restore()
    } else if (t >= 113.09) {
      // "handled"
      const la = ss(113.09, 113.25, t)
      ctx.save()
      ctx.globalAlpha *= la
      checkIcon(ctx, ax + 5 * u, hy, 10 * u, rgba(CYAN, 1), clamp((t - 113.09) / 0.2, 0, 1))
      font(ctx, 600, 11.5 * u, MONO)
      ctx.fillStyle = "#eef3f4"
      ctx.fillText("Handled", ax + 18 * u, hy)
      ctx.restore()
    }
  }
  // The report, in Inter, ticking on as he says each one.
  if (R.h > R.bh + 1) {
    ctx.save()
    rr(ctx, R.x, y, R.w, R.h, 12 * u)
    ctx.clip()
    ctx.fillStyle = "rgba(255,255,255,0.07)"
    ctx.fillRect(R.x + 1, y + R.bh, R.w - 2, 1)
    const ly0 = y + R.bh + 10 * u + (DAX_ROW_H * u) / 2
    DAX_ROWS.forEach((row, i) => {
      const k = ss(row.at - 0.04, row.at + 0.16, t)
      if (k <= 0) return
      const ry = ly0 + i * DAX_ROW_H * u
      const sx = px + (1 - k) * 6 * u
      ctx.save()
      ctx.globalAlpha *= k
      checkIcon(ctx, sx + 5 * u, ry, 12 * u, rgba(CYAN, 1), clamp((t - row.at) / 0.22, 0, 1))
      font(ctx, 500, 13 * u)
      ctx.textAlign = "left"
      ctx.fillStyle = "#eef3f4"
      ctx.fillText(row.text, sx + 21 * u, ry)
      if (row.sub) {
        const tw = ctx.measureText(row.text).width
        font(ctx, 400, 13 * u)
        ctx.fillStyle = GRAY
        ctx.fillText(" · " + row.sub, sx + 21 * u + tw, ry)
      }
      ctx.restore()
    })
    ctx.restore()
  }
  ctx.restore()
}

// Global camera kicks for the finale (the pane has its own smaller shake).
const CAM_KICKS = [
  [T.lock, 11],
  [T.breaker, 5],
  [T.power, 6],
  [T.db1, 9],
  [T.db2, 8],
  [T.db3, 13],
  [T.spray, 6],
  [T.chaos, 5],
  [T.slam, 18],
]
function camAt(t, L, reduced) {
  if (t < T.lock - 0.01 || t >= T.snap) return [0, 0]
  const u = Math.min(L.W, 1600) / 1000
  let x = 0
  let y = 0
  for (const [at, A] of CAM_KICKS) {
    const d = t - at
    if (d < 0 || d > 1) continue
    const e = Math.exp(-d * 8) * A * u
    x += e * Math.sin(d * 57 + at)
    y += e * Math.cos(d * 49 + at * 1.7)
  }
  if (t >= T.db1) {
    // The alarm never stops rumbling.
    const b = Math.floor(t * 30)
    const r = 2.4 * u * ss(T.db1, T.db3, t)
    x += (hash(b * 1.3) - 0.5) * 2 * r
    y += (hash(b * 2.7 + 0.4) - 0.5) * 2 * r
  }
  const m = reduced ? 0.15 : 1
  return [x * m, y * m]
}

// ───────────────────────────── scene ─────────────────────────────

export function createScene(IM) {
  let L = computeLayout(1, 1, 300)
  let lastHead = L.restHead
  // Where the real unread badge sits, measured from the DOM by main.js (the sparks fly from it).
  let anchors = { badge: { x: 48, y: 24 } }
  return {
    layout(W, H, heroBottom) {
      L = computeLayout(W, H, heroBottom)
      return L
    },
    setAnchors(a) {
      anchors = { ...anchors, ...a }
    },
    get L() {
      return L
    },
    get head() {
      return lastHead
    },
    draw(ctx, f) {
      const { t } = f
      const reduced = !!f.reduced
      const F = { reduced }
      ctx.setTransform(f.dpr, 0, 0, f.dpr, 0, 0)
      ctx.clearRect(0, 0, L.W, L.H)
      ctx.imageSmoothingEnabled = true
      ctx.imageSmoothingQuality = "high"
      ctx.globalAlpha = 1
      ctx.globalCompositeOperation = "source-over"
      if ("letterSpacing" in ctx) ctx.letterSpacing = "0px"
      const [camX, camY] = camAt(t, L, reduced)
      ctx.save()
      if (camX || camY) ctx.translate(camX, camY)
      // The whole page goes crooked, not just the pane: feed, agents and Ryan tilt together.
      const tilt = tiltAt(t) * (reduced ? 0.5 : 1)
      ctx.save()
      if (tilt) {
        ctx.translate(L.W / 2, L.H / 2)
        ctx.rotate(tilt)
        ctx.translate(-L.W / 2, -L.H / 2)
      }
      const P = paneAt(L, t, reduced)
      drawPane(ctx, P, t, IM)
      drawSwarm(ctx, L, t, F)
      drawPods(ctx, L, t, F)
      lastHead = drawRyan(ctx, L, P, t, f)
      ctx.restore()
      drawScreenFx(ctx, L, t)
      // The house fights back in screen space: deadbolts on the frame, water on the lens, light everywhere.
      drawLocks(ctx, L, t)
      drawWater(ctx, L, t, F)
      drawStrobe(ctx, L, t, F)
      drawSparks(ctx, t, anchors.badge)
      if (t >= T.breaker && t < T.clean) {
        const fl = finaleLayout(L)
        const poses = t < T.power ? fl.cards.map((c, i) => cardPose(c, i, t, fl.hub)) : []
        drawPower(ctx, L, t, poses, tiltAt(t) * (reduced ? 0.5 : 1))
      }
      ctx.restore()
      drawStatic(ctx, L, t, F)
      if (!reduced) drawGlitchBands(ctx, t, f.dpr)
    },
  }
}
