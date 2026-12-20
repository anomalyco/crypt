// "Watching You", the homepage's hidden film. boot.js imports this module only when the character on the homepage
// is pressed (or at once with ?capture, ?autoplay or ?at), so nothing here, and none of the film's media, loads
// with the page. launchShow() lays a full-screen stage over the page, plays the film on a canvas under the real
// top bar (which glitches with it), then fades away and leaves the page exactly as it was.
//
// Everything the film draws is a function of t (see scene.js), so window.__cryptShow.seek(t) lands on the exact
// frame. The stage opens and closes on the page's own character: the canvas draws him over the <img>.
import showCss from "./show.css?inline"
import { createShowController } from "./stage.js"
import { DURATION, VOICE_URL, WORDS, lineAt } from "./tape.js"
import { CLIP_FILES, END, KEYS, PEAKS, SHOT_FILES, T, TAIL, clamp, clipTimesAt, createScene, domAt, ss } from "./scene.js"

// Ambience stays low so the whisper and the assistant's calm voice stay clear. Finale hits are placed by each
// file's measured onset (vault-slam 0.20 s, grid-blackout 0.15 s, homepod-chaos 0.30 s, swarm-alarm's burst at
// 1.95 s) so they land on the spoken words, and every cue ends by T.snap + 0.02: the page snaps clean in silence.
const SFX_CUES = [
  { t: 33.8, file: "message-sting.mp3", vol: 0.35, dur: 2.5, fadeOut: 0.8 }, // "Nice gray shirt."
  { t: 41.0, file: "grid-blackout.mp3", vol: 0.24, dur: 1.1, fadeOut: 0.3 }, // Wi-Fi drops
  { t: 51.8, file: "message-sting.mp3", vol: 0.72, dur: 3.5, fadeOut: 0.6 }, // the video attachment
  { t: 53.8, file: "dark-drone.mp3", vol: 0.24, dur: 24.7, fadeIn: 1.5, fadeOut: 1.0 }, // dread bed, to 78.5
  { t: 77.5, file: "dark-drone.mp3", vol: 0.34, dur: 15.8, fadeIn: 0.8, fadeOut: 1.4 }, // heavier pass, gone by "Hold on."
  { t: 81.8, file: "coffin-scratch.mp3", vol: 0.28, dur: 5.2, fadeOut: 0.3 }, // the hallway
  { t: 82.6, file: "swarm-alarm.mp3", vol: 0.32, dur: 4.1, fadeOut: 0.2 }, // the homepage fractures
  { t: 93.42, file: "swarm-alarm.mp3", startOffset: 1.85, vol: 0.36, dur: 1.5, fadeOut: 0.6 }, // 40 sub-agents ignite (93.52)
  { t: T.lock - 0.2, file: "vault-slam.mp3", vol: 0.78, dur: 1.4, fadeOut: 0.5 }, // deadbolts land as "locks" ends (96.62)
  { t: T.breaker - 0.15, file: "grid-blackout.mp3", vol: 0.65, dur: 0.85, fadeOut: 0.3 }, // "breaker" (97.56)
  // Siren, locks, breaker, spray: from "hundred" (100.94) to the snap, ~9 LU under the voice so no word is masked.
  { t: T.db1 - 0.3, file: "homepod-chaos.mp3", vol: 0.42, dur: T.snap + 0.02 - (T.db1 - 0.3), fadeOut: 0.3 },
  { t: T.spark, file: "meteor-shatter.mp3", vol: 0.45, dur: 1.0, fadeOut: 0.6 }, // the 666 badge bursts, clear of "I'm leaving."
  { t: T.slam - 0.2, file: "vault-slam.mp3", vol: 0.88, dur: T.snap + 0.02 - (T.slam - 0.2), fadeOut: 0.06 }, // the front door (111.10), cut dead
]

const BASE = import.meta.env.BASE_URL
// A press that arrives before the media has loaded waits this long at most, then plays with what it has.
const START_WAIT_MS = 10000
// The egg fills this share of head-idle.webp's height, centred (168 of 440 px is his radius).
const EGG_R = 168 / 440
const FADE_MS = 220

const root = document.documentElement
const $ = (id) => document.getElementById(id)
const topbar = $("topbar")
const badge = $("badge")
const egg = $("egg-trigger")

const params = new URLSearchParams(location.search)
const capture = params.has("capture")
const eager = capture || params.has("autoplay") || params.has("at")
const reducedQuery = matchMedia("(prefers-reduced-motion: reduce)")

// ───────────────────────────── the stage ─────────────────────────────

function h(tag, props, ...kids) {
  const el = document.createElement(tag)
  for (const [k, v] of Object.entries(props)) {
    if (k === "text") el.textContent = v
    else el.setAttribute(k, v)
  }
  el.append(...kids)
  return el
}
const canvas = h("canvas", { class: "show-canvas", id: "show-canvas", "aria-hidden": "true" })
const dot = h("span", { class: "show-dot", id: "show-dot", "aria-hidden": "true", hidden: "" })
const caption = h("p", { class: "caption-bar", id: "show-caption", "aria-live": "off" })
const mute = h("button", { class: "ctrl-btn", id: "show-mute", type: "button", "aria-pressed": "false", text: "Mute" })
const replay = h("button", { class: "ctrl-btn", id: "show-replay", type: "button", text: "Replay" })
const exit = h("button", { class: "ctrl-btn", id: "show-exit", type: "button", text: "Exit" })
const controls = h("div", { class: "controls-bar", id: "show-controls" }, mute, replay, exit)
const overlay = h(
  "div",
  { id: "show-overlay", role: "dialog", "aria-modal": "true", "aria-label": "Watching You", tabindex: "-1" },
  canvas,
  dot,
  caption,
  controls,
)

// ───────────────────────────── media, fetched only once the film is launched ─────────────────────────────

const decoded = (img) =>
  new Promise((resolve) => {
    if (img.complete) return resolve()
    img.addEventListener("load", resolve, { once: true })
    img.addEventListener("error", resolve, { once: true })
  }).then(() => (img.decode ? img.decode().catch(() => {}) : undefined))

function loadImage(src) {
  const img = new Image()
  img.decoding = "async"
  img.src = src
  return { img, ready: decoded(img) }
}

function makeVideo(base) {
  const v = document.createElement("video")
  v.muted = true
  v.playsInline = true
  v.preload = "none"
  v.crossOrigin = "anonymous"
  for (const [ext, type] of [
    ["webm", "video/webm"],
    ["mp4", "video/mp4"],
  ]) {
    const s = document.createElement("source")
    s.src = base + "." + ext
    s.type = type
    v.appendChild(s)
  }
  return v
}

function videoReady(v) {
  return new Promise((resolve) => {
    const done = () => {
      v.removeEventListener("canplaythrough", done)
      v.removeEventListener("loadeddata", done)
      v.removeEventListener("error", done)
      resolve()
    }
    v.addEventListener("canplaythrough", done)
    v.addEventListener("loadeddata", done)
    v.addEventListener("error", done)
    v.preload = "auto"
    v.load()
  })
}

const IM = {}
const VIDEOS = {}
for (const [key, file] of Object.entries(CLIP_FILES)) {
  IM[key] = VIDEOS[key] = makeVideo(BASE + "show/clips/" + file.replace(/\.mp4$/, ""))
}

let showCtl = null
let assets = null
let assetsDone = false
function preload() {
  if (assets) return assets
  const waits = []
  for (const [key, file] of Object.entries(SHOT_FILES)) {
    const l = loadImage(BASE + "show/shots/" + file)
    IM[key] = l.img
    waits.push(l.ready)
  }
  for (const v of Object.values(VIDEOS)) waits.push(videoReady(v))
  if (showCtl) waits.push(showCtl.preloadVoice())
  // Into the HTTP cache, so each cue's <audio> starts without a wait. They never hold up the start.
  if (!capture) {
    for (const file of new Set(SFX_CUES.map((c) => c.file))) {
      fetch(BASE + "show/sfx/" + file)
        .then((r) => r.blob())
        .catch(() => {})
    }
  }
  assets = Promise.all(waits).then(() => {
    assetsDone = true
  })
  return assets
}

function syncVideosLive(t, phase) {
  const times = phase === "playing" && t >= 0 ? clipTimesAt(t) : { porch: null, hallway: null, chaos: null }
  for (const key of ["porch", "hallway", "chaos"]) {
    const v = VIDEOS[key]
    if (!v || v.readyState < 2) continue
    const target = times[key]
    if (target === null) {
      if (!v.paused) v.pause()
      continue
    }
    // Hold cleanly on the first and last frames; play natively at 24 fps in between.
    const atHold = target <= 0.06 || target >= 5.9
    if (atHold) {
      if (!v.paused) v.pause()
      if (Math.abs(v.currentTime - target) > 0.08) v.currentTime = target
    } else {
      if (Math.abs(v.currentTime - target) > 0.24) v.currentTime = target
      if (v.paused) v.play().catch(() => {})
    }
  }
}

async function prepareVideosForCapture(t) {
  const times = t >= 0 ? clipTimesAt(t) : { porch: null, hallway: null, chaos: null }
  const waits = []
  for (const key of ["porch", "hallway", "chaos"]) {
    const v = VIDEOS[key]
    const target = times[key]
    if (!v || target === null || v.readyState < 1) continue
    if (!v.paused) v.pause()
    if (Math.abs(v.currentTime - target) > 0.008) {
      waits.push(
        new Promise((resolve) => {
          const done = () => resolve()
          v.addEventListener("seeked", done, { once: true })
          setTimeout(done, 120)
          v.currentTime = target
        }),
      )
    }
  }
  if (waits.length) await Promise.all(waits)
}

// ───────────────────────────── layout ─────────────────────────────

const scene = createScene(IM)
const ctx = canvas.getContext("2d")
let W = 1
let H = 1
let dpr = 1

// The film's own layout, except where it rests: he rests exactly on the page's <img> (the button's box, which
// the hover lift never moves), and the inbox rests folded away behind him, so it grows out of him as the film
// starts and goes back into him at the end.
function resize() {
  W = Math.max(1, overlay.clientWidth || innerWidth)
  H = Math.max(1, overlay.clientHeight || innerHeight)
  dpr = Math.min(window.devicePixelRatio || 1, 2)
  const w = Math.round(W * dpr)
  const hh = Math.round(H * dpr)
  if (canvas.width !== w || canvas.height !== hh) {
    canvas.width = w
    canvas.height = hh
  }
  const L = scene.layout(W, H, H * 0.3)
  const r = egg ? egg.getBoundingClientRect() : null
  if (r && r.height > 0) L.restHead = { x: r.left + r.width / 2, y: r.top + r.height / 2, R: r.height * EGG_R }
  const head = L.restHead
  const pw = head.R * 1.2
  L.rest = { x: head.x - pw / 2, y: head.y - pw / 3.2, w: pw, h: pw / 1.6 }
  dot.style.left = head.x + head.R * 0.9 + "px"
  dot.style.top = head.y - head.R * 1.05 + "px"
  measureBadge()
}

// Where the unread badge sits on the real top bar, without the film's glitch transforms, so the canvas can throw
// sparks from it. "666" is ~28px wide and grows leftwards from the badge's right edge.
function measureBadge() {
  const tb = topbar.style.transform
  const bt = badge.style.transform
  topbar.style.transform = ""
  badge.style.transform = ""
  const r = badge.getBoundingClientRect()
  topbar.style.transform = tb
  badge.style.transform = bt
  if (r.width || r.height) scene.setAnchors({ badge: { x: r.right - 14, y: r.top + r.height / 2 } })
}

// ───────────────────────────── idle: he watches the pointer ─────────────────────────────

const look = { x: 0, y: 0, on: 0 }
const pointer = { x: 0, y: 0, seen: false }
let lastFrame = performance.now()
function onPointer(e) {
  if (e.pointerType === "touch") return
  pointer.x = e.clientX
  pointer.y = e.clientY
  pointer.seen = true
}

function follow() {
  const now = performance.now()
  const dt = Math.min(0.05, (now - lastFrame) / 1000)
  lastFrame = now
  const head = scene.head
  const dx = pointer.x - head.x
  const dy = pointer.y - head.y
  const d = Math.hypot(dx, dy) || 1
  const reach = clamp(d / (head.R * 1.6), 0, 1)
  const k = 1 - Math.exp(-dt * 11)
  look.x += ((dx / d) * reach - look.x) * k
  look.y += ((dy / d) * reach - look.y) * k
  look.on += ((pointer.seen ? 1 : 0) - look.on) * (1 - Math.exp(-dt * 7))
}

// ───────────────────────────── DOM, written only when a value changes ─────────────────────────────

const written = new Map()
function setStyle(el, name, value) {
  const key = el.id + ":" + name
  if (written.get(key) === value) return
  written.set(key, value)
  if (name.startsWith("--")) el.style.setProperty(name, value)
  else el.style[name] = value
}
function show(el, opacity) {
  setStyle(el, "opacity", opacity.toFixed(3))
  setStyle(el, "visibility", opacity > 0.01 ? "visible" : "hidden")
}

// Captions: one line at a time, styled by who is speaking, each word lit as it is spoken.
let captionIndex = -1
let captionWords = []
function setCaption(line) {
  const index = line ? line.index : -1
  if (index === captionIndex) return
  captionIndex = index
  caption.textContent = ""
  captionWords = []
  if (!line) return
  caption.dataset.speaker = line.speaker
  if (line.speaker === "opencode") {
    const who = document.createElement("span")
    who.className = "who"
    who.textContent = "OpenCode"
    caption.append(who)
  }
  const spoken = WORDS.filter((w) => w[3] === line.speaker && w[1] >= line.start - 0.02 && w[1] < line.end + 0.001)
  // The transcript hears "open code"; on screen it is one word, lit on "open".
  const tokens = []
  line.text.split(/\s+/).forEach((token, i) => {
    const at = spoken[Math.min(i, spoken.length - 1)]?.[1] ?? line.start
    const prev = tokens[tokens.length - 1]
    if (prev && /^open$/i.test(prev.text) && /^code\b/i.test(token)) prev.text = "OpenCode" + token.slice(4)
    else tokens.push({ text: token, at })
  })
  tokens.forEach(({ text, at }, i) => {
    const span = document.createElement("span")
    span.className = "w"
    span.textContent = text
    captionWords.push({ span, at, on: false })
    if (i) caption.append(" ")
    caption.append(span)
  })
}
function updateCaption(t) {
  // Hidden while idle and once the film has ended.
  const line = t >= 0 && t < END ? lineAt(t) : null
  setCaption(line)
  if (!line) return show(caption, 0)
  for (const w of captionWords) {
    const on = t >= w.at - 0.03
    if (on === w.on) continue
    w.on = on
    w.span.className = on ? "w on" : "w"
  }
  show(caption, ss(line.start - 0.08, line.start + 0.02, t) * (1 - ss(line.end + 0.22, line.end + 0.35, t)))
}

function updateDom(t, phase) {
  const s = domAt(t)
  const tb = s.topbar
  setStyle(
    topbar,
    "transform",
    tb
      ? "translate3d(" + tb.tx.toFixed(2) + "px," + tb.ty.toFixed(2) + "px,0) skewX(" + tb.sk.toFixed(2) + "deg) rotate(" + tb.rot.toFixed(3) + "deg)"
      : "",
  )
  setStyle(topbar, "--split", tb ? tb.split.toFixed(2) + "px" : "0px")
  setStyle(topbar, "--red", tb ? tb.red.toFixed(3) : "0")
  setStyle(topbar, "--scan", tb ? tb.scan.toFixed(3) : "0")
  show(topbar, s.barO * (tb ? tb.o : 1))

  if (s.badge) {
    if (badge.textContent !== s.badge.text) badge.textContent = s.badge.text
    setStyle(badge, "transform", "scale(" + s.badge.scale.toFixed(3) + ")")
    setStyle(badge, "--glow", s.badge.glow.toFixed(3))
    setStyle(badge, "opacity", s.badge.o.toFixed(3))
    setStyle(badge, "visibility", "visible")
  } else {
    setStyle(badge, "visibility", "hidden")
  }

  // While the media loads, Exit is already there.
  show(controls, pending ? 1 : s.controlsO)
  const ended = phase === "ended" || t >= END
  if (mute.hidden !== ended) mute.hidden = ended
  if (exit.hidden !== ended) exit.hidden = ended
  updateCaption(t)
}

// Small procedural key clicks under the recordings, only while the tape runs and only near their moment.
let live = false
const CUES = KEYS.map((k) => [
  k.at,
  (s) => {
    if (k.cap === "⌘↵") {
      s.click(540, 0.13)
      s.click(860, 0.07)
    } else s.click(640, 0.14)
  },
])
CUES.push([T.ocOk, (s) => s.ping(1320, 0.04, 0.24)]) // patched & pushed
CUES.push([T.select, (s) => s.click(1150, 0.035)])
CUES.push([T.lock + 0.03, (s) => s.metalLock(0.14)]) // the bolts shoot home
// After the silence, the report ticks on softly.
for (const at of [T.check1, T.check2, T.check3]) CUES.push([at, (s) => s.ping(1320, 0.03, 0.2)])
function sound(t, sfx, fireCue) {
  CUES.forEach(([at, fn], i) => {
    if (t >= at && t < at + 0.25) fireCue("c" + i, () => fn(sfx))
  })
}

// ───────────────────────────── painting ─────────────────────────────

let last = null
function paint(f) {
  last = f
  const { t } = f
  if (!capture && (t < 0 || f.phase === "ended")) follow()
  if (!capture) syncVideosLive(t, f.phase)
  scene.draw(ctx, {
    t,
    idleTime: f.idleTime,
    phase: f.phase,
    capture,
    dpr,
    look: capture ? null : look,
    hover: 0,
    reduced: !capture && reducedQuery.matches,
  })
  updateDom(t, f.phase)
}
function repaint() {
  if (last) paint(last)
}
function relayout() {
  resize()
  repaint()
}

// ───────────────────────────── open, play, close ─────────────────────────────

let mounted = false
let closing = 0
let pending = 0
let seq = 0

function injectStyle() {
  if ($("show-style")) return
  const style = document.createElement("style")
  style.id = "show-style"
  style.textContent = showCss
  document.head.append(style)
}

const page = () => document.querySelectorAll("body > main, body > footer")

function mount() {
  if (mounted) {
    if (closing) {
      clearTimeout(closing)
      closing = 0
      overlay.dataset.state = "open"
    }
    return
  }
  mounted = true
  root.dataset.show = showCtl ? showCtl.phase : "idle"
  if (capture) root.dataset.capture = ""
  // The page under the stage is out of reach until it closes; the top bar stays on top of it.
  for (const el of page()) el.inert = true
  document.body.append(overlay)
  if (scrollX || scrollY) scrollTo(0, 0)
  resize()
  overlay.getBoundingClientRect() // commit opacity 0, so the stage fades in
  overlay.dataset.state = "open"
  addEventListener("keydown", onKey)
  addEventListener("resize", relayout)
  addEventListener("pointermove", onPointer, { passive: true })
  if (!capture) overlay.focus({ preventScroll: true })
}

function settlePending() {
  pending = 0
  dot.hidden = true
}

function begin() {
  settlePending()
  live = true
  showCtl.start()
}

function start() {
  if (capture || pending) return
  const ready = preload()
  if (assetsDone) return begin()
  // Not loaded yet: unlock the voice inside this press (if boot.js didn't), show a quiet dot beside him, and go
  // when it's here.
  showCtl.prime()
  const id = ++seq
  pending = id
  dot.hidden = false
  repaint()
  Promise.race([ready, new Promise((resolve) => setTimeout(resolve, START_WAIT_MS))]).then(() => {
    if (pending === id) begin()
  })
}

// Exit, Escape or the film's end: everything stops, the stage fades, and the page is the page again.
function close() {
  if (!mounted || closing) return
  live = false
  settlePending()
  showCtl.stop()
  for (const v of Object.values(VIDEOS)) v.pause()
  overlay.dataset.state = "closing"
  closing = setTimeout(finishClose, reducedQuery.matches ? 0 : FADE_MS)
}

function finishClose() {
  clearTimeout(closing)
  closing = 0
  const refocus = overlay.contains(document.activeElement) || document.activeElement === document.body
  mounted = false
  overlay.remove()
  delete overlay.dataset.state
  removeEventListener("keydown", onKey)
  removeEventListener("resize", relayout)
  removeEventListener("pointermove", onPointer)
  delete root.dataset.show
  delete root.dataset.phase
  for (const el of page()) el.inert = false
  // The top bar and its badge go back to exactly what the page drew.
  topbar.removeAttribute("style")
  badge.removeAttribute("style")
  badge.textContent = ""
  written.clear()
  captionIndex = -1
  caption.textContent = ""
  if (refocus && egg) egg.focus({ preventScroll: true })
}

function onKey(e) {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  if (e.key === "Escape") {
    e.preventDefault()
    close()
  } else if (e.key === " " && !(e.target instanceof Element && e.target.closest("button"))) {
    e.preventDefault()
  }
}

replay.addEventListener("click", start)
exit.addEventListener("click", close)
mute.addEventListener("click", () => {
  showCtl.setMuted(!showCtl.muted)
  mute.textContent = showCtl.muted ? "Unmute" : "Mute"
  mute.setAttribute("aria-pressed", String(showCtl.muted))
})

function onPhase(next) {
  if (!mounted || closing) return
  root.dataset.show = next
  if (next === "ended" && live && !capture) close()
}

/**
 * Opens the stage and plays the film. audio, unlock and audioContext come from boot.js, made inside the user's
 * press so Safari lets the voice and the effects play. With ?capture, ?autoplay or ?at the controller drives
 * itself (capture tooling seeks through window.__cryptShow).
 */
export function launchShow({ audio = null, unlock = null, audioContext = null } = {}) {
  injectStyle()
  mount()
  if (!showCtl) {
    showCtl = createShowController({
      voiceUrl: VOICE_URL,
      audio,
      unlock,
      audioContext,
      duration: DURATION,
      tailSeconds: TAIL,
      sfxCues: SFX_CUES,
      onPhaseChange: onPhase,
      onRender(f) {
        paint(f)
        if (live && f.phase === "playing") sound(f.t, f.sfx, f.fireCue)
      },
    })
    root.dataset.show = showCtl.phase
    window.__cryptShow.prepareFrame = prepareVideosForCapture
    window.__cryptShow.preload = preload
    window.__cryptShow.close = close
    window.__cryptPeaks = PEAKS
    // Headless capture waits on this before its first frame: every film asset, plus Inter Variable at the
    // weights the canvas draws with.
    const fontLoads = document.fonts
      ? ['400 16px "Inter Variable"', '600 64px "Inter Variable"'].map((f) => document.fonts.load(f).catch(() => null))
      : []
    window.__cryptReady = Promise.all([preload(), ...fontLoads])
      .then(() => (document.fonts ? document.fonts.ready : null))
      .then(() => {
        relayout()
        return true
      })
    // ?autoplay=1 starts inside the controller.
    if (showCtl.phase === "playing" && params.has("autoplay") && !params.has("at")) live = true
    if (eager) return
  }
  start()
}
