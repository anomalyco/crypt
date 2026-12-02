// The homepage stage. At rest it is Crypt's hero: the copy, the real inbox capture and the little character
// perched on it. Clicking him (or E / Space near the top) plays "Watching You" over the whole viewport, then the
// page becomes a page again. Everything the show draws is a function of t (see scene.js), so
// window.__cryptShow.seek(t) lands on the exact frame.
//
// Only the resting capture and the font load with the page. The voice, the clips, the other captures and the
// sound effects start loading when the character is hovered, focused or pressed (or at once with ?capture,
// ?autoplay or ?at).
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
// A click that arrives before the media has loaded waits this long at most, then plays with what it has.
const START_WAIT_MS = 10000

const $ = (id) => document.getElementById(id)
const root = document.documentElement
const stage = $("hero-stage")
const canvas = $("canvas")
const home = $("home")
const hero = $("hero")
const restShot = $("rest-shot")
const trigger = $("trigger")
const hint = $("hint")
const topbar = $("topbar")
const badge = $("badge")
const caption = $("caption")
const controls = $("controls")
const mute = $("mute")
const replay = $("replay")
const exit = $("exit")

const params = new URLSearchParams(location.search)
const capture = params.has("capture")
const eager = capture || params.has("autoplay") || params.has("at")
if (capture) root.dataset.capture = ""
root.dataset.show = "idle"
const reducedQuery = matchMedia("(prefers-reduced-motion: reduce)")

// ───────────────────────────── media ─────────────────────────────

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

function loadVideo(base) {
  const v = document.createElement("video")
  v.muted = true
  v.playsInline = true
  v.preload = "auto"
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
  const ready = new Promise((resolve) => {
    if (v.readyState >= 3) return resolve()
    const done = () => {
      v.removeEventListener("canplaythrough", done)
      v.removeEventListener("loadeddata", done)
      v.removeEventListener("error", done)
      resolve()
    }
    v.addEventListener("canplaythrough", done, { once: true })
    v.addEventListener("loadeddata", done, { once: true })
    v.addEventListener("error", done, { once: true })
    v.load()
  })
  return { img: v, ready }
}

// The resting capture is the page's own <img>: it loads with the page and the canvas draws from it.
const IM = { openFirst: restShot }
const VIDEOS = {}
const firstReady = decoded(restShot)
const shown = (im) => !!(im && im.complete && im.naturalWidth > 0)

let showCtl = null
let assets = null
let assetsDone = false
function preload() {
  if (assets) return assets
  const waits = [firstReady]
  for (const [key, file] of Object.entries(SHOT_FILES)) {
    if (IM[key]) continue
    const l = loadImage(BASE + "show/shots/" + file)
    IM[key] = l.img
    waits.push(l.ready)
  }
  for (const [key, file] of Object.entries(CLIP_FILES)) {
    const l = loadVideo(BASE + "show/clips/" + file.replace(/\.mp4$/, ""))
    IM[key] = VIDEOS[key] = l.img
    waits.push(l.ready)
  }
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
const px = (el, name, value) => {
  el.style[name] = value + "px"
}

// CSS lays out the hero and the resting capture; the canvas draws the pane exactly where the <img> sits.
function resize() {
  W = Math.max(1, stage.clientWidth)
  H = Math.max(1, stage.clientHeight)
  dpr = Math.min(window.devicePixelRatio || 1, 2)
  const w = Math.round(W * dpr)
  const h = Math.round(H * dpr)
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w
    canvas.height = h
  }
  const s = stage.getBoundingClientRect()
  const r = restShot.getBoundingClientRect()
  const L = scene.layout(W, H, r.top - s.top - (W < 760 ? 44 : 64))
  if (r.width > 0) {
    L.rest = { x: r.left - s.left, y: r.top - s.top, w: r.width, h: r.width / 1.6 }
    const R = L.small ? 24 : 32
    L.restHead = { x: L.rest.x + L.rest.w - (L.small ? 42 : 78), y: L.rest.y - R * 0.74, R }
  }
  measureBadge()
  const head = L.restHead
  px(trigger, "left", head.x - head.R * 1.05)
  px(trigger, "top", head.y - head.R * 1.15)
  px(trigger, "width", head.R * 2.1)
  px(trigger, "height", head.R * 2.25)
  px(hint, "right", W - (head.x - head.R * 1.3))
  px(hint, "top", head.y - 10)
}

// Where the unread badge sits on the real top bar, without the show's glitch transforms, so the canvas can
// throw sparks from it. "666" is ~28px wide and grows leftwards from the badge's right edge.
function measureBadge() {
  const tb = topbar.style.transform
  const bt = badge.style.transform
  topbar.style.transform = ""
  badge.style.transform = ""
  const r = badge.getBoundingClientRect()
  const s = stage.getBoundingClientRect()
  topbar.style.transform = tb
  badge.style.transform = bt
  if (r.width || r.height) scene.setAnchors({ badge: { x: r.right - s.left - 14, y: r.top - s.top + r.height / 2 } })
}

// ───────────────────────────── idle: he watches the pointer ─────────────────────────────

const look = { x: 0, y: 0, on: 0 }
const pointer = { x: 0, y: 0, seen: false }
const hover = { v: 0, target: 0 }
let lastFrame = performance.now()
addEventListener(
  "pointermove",
  (e) => {
    if (e.pointerType === "touch") return
    pointer.x = e.clientX
    pointer.y = e.clientY
    pointer.seen = true
  },
  { passive: true },
)
document.addEventListener("pointerleave", () => {
  pointer.seen = false
})
const lean = (on) => () => {
  hover.target = on
  if (on) preload()
}
trigger.addEventListener("pointerenter", lean(1))
trigger.addEventListener("pointerleave", lean(0))
trigger.addEventListener("focus", lean(1))
trigger.addEventListener("blur", lean(0))
trigger.addEventListener("pointerdown", () => preload(), { passive: true })

function follow() {
  const now = performance.now()
  const dt = Math.min(0.05, (now - lastFrame) / 1000)
  lastFrame = now
  const s = stage.getBoundingClientRect()
  const head = scene.head
  const dx = pointer.x - s.left - head.x
  const dy = pointer.y - s.top - head.y
  const d = Math.hypot(dx, dy) || 1
  const reach = clamp(d / (head.R * 1.6), 0, 1)
  const k = 1 - Math.exp(-dt * 11)
  look.x += ((dx / d) * reach - look.x) * k
  look.y += ((dy / d) * reach - look.y) * k
  look.on += ((pointer.seen ? 1 : 0) - look.on) * (1 - Math.exp(-dt * 7))
  hover.v += (hover.target - hover.v) * (1 - Math.exp(-dt * 14))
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
  // Hidden while idle and once the show has ended.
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

let surface = ""
function updateDom(t, phase) {
  const s = domAt(t)
  setStyle(hero, "transform", s.heroY ? "translate3d(0," + s.heroY.toFixed(2) + "px,0)" : "")
  show(hero, s.heroO)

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

  show(controls, s.controlsO)
  // The page is a page again once the hero is back: he can be clicked to go again.
  const next = t < 0 ? "idle" : t >= T.home ? "home" : "show"
  if (next !== surface) {
    surface = next
    home.inert = next === "show"
    setStyle(trigger, "visibility", next === "show" ? "hidden" : "visible")
  }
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

// Off screen and not playing, the idle loop skips the canvas entirely.
let visible = true
if ("IntersectionObserver" in window) {
  new IntersectionObserver((entries) => {
    visible = entries[entries.length - 1].isIntersecting
    if (visible) repaint()
  }).observe(stage)
}

let last = null
let painted = false
function paint(f) {
  last = f
  if (!capture && !visible && f.phase !== "playing") return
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
    hover: capture ? 0 : hover.v,
    reduced: !capture && reducedQuery.matches,
  })
  updateDom(t, f.phase)
  // The canvas now shows the capture, so the <img> under it steps aside (it keeps its place in the layout).
  if (!painted && shown(restShot)) {
    painted = true
    stage.dataset.live = ""
  }
}
function repaint() {
  if (last) paint(last)
}

// While the show plays, the page is locked and the stage holds the whole viewport (CSS keys off data-show).
function onPhase(next) {
  root.dataset.show = next
  resize()
}

resize()
trigger.hidden = false
showCtl = createShowController({
  voiceUrl: VOICE_URL,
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

// ───────────────────────────── start, stop ─────────────────────────────

let pending = 0
let seq = 0
function settlePending() {
  pending = 0
  delete trigger.dataset.loading
}
function begin() {
  settlePending()
  // The hero goes inert under the show; keep keyboard focus on the stage so Escape and Space still work.
  const refocus = home.contains(document.activeElement)
  if (window.scrollY || window.scrollX) window.scrollTo(0, 0)
  live = true
  hover.target = 0
  showCtl.start()
  if (refocus) stage.focus({ preventScroll: true })
}
function start() {
  if (capture || pending) return
  const ready = preload()
  if (assetsDone) return begin()
  // Not loaded yet: unlock the voice inside this gesture, show a quiet dot on him, and go when it's here.
  showCtl.prime()
  const id = ++seq
  pending = id
  trigger.dataset.loading = ""
  Promise.race([ready, new Promise((resolve) => setTimeout(resolve, START_WAIT_MS))]).then(() => {
    if (pending === id) begin()
  })
}
function reset() {
  settlePending()
  if (capture) return
  live = false
  showCtl.reset()
}

// ?autoplay=1 starts inside the controller.
if (showCtl.phase === "playing" && params.has("autoplay") && !params.has("at")) live = true

trigger.addEventListener("click", start)
replay.addEventListener("click", start)
exit.addEventListener("click", () => {
  reset()
  trigger.focus({ preventScroll: true })
})
mute.addEventListener("click", () => {
  showCtl.setMuted(!showCtl.muted)
  mute.textContent = showCtl.muted ? "Unmute" : "Mute"
  mute.setAttribute("aria-pressed", String(showCtl.muted))
})

// E or Space starts it, but only with the stage in view and never from a field, link or button.
const nearTop = () => window.scrollY < Math.max(120, stage.offsetHeight * 0.5)
addEventListener("keydown", (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey || e.repeat) return
  const key = e.key || ""
  if (key === "Escape") {
    if (!pending && showCtl.phase === "idle") return
    const refocus = !!pending || showCtl.phase === "playing"
    reset()
    if (refocus) trigger.focus({ preventScroll: true })
    return
  }
  const space = key === " "
  if (!space && key.toLowerCase() !== "e") return
  const el = e.target instanceof Element ? e.target : null
  if (el && el.closest("a, button, input, textarea, select, summary, [contenteditable]")) return
  if (showCtl.phase === "playing" && live) {
    if (space) e.preventDefault()
    return
  }
  if (!nearTop()) return
  e.preventDefault()
  start()
})

// A link followed mid-show ends the show first, so the page can scroll to where it points.
document.addEventListener(
  "click",
  (e) => {
    if (showCtl.phase !== "playing") return
    const a = e.target instanceof Element ? e.target.closest("a[href]") : null
    if (a) reset()
  },
  true,
)

function relayout() {
  resize()
  repaint()
}
addEventListener("resize", relayout)
if ("ResizeObserver" in window) {
  const ro = new ResizeObserver(relayout)
  ro.observe(stage)
  ro.observe(hero)
}

// Peak frames for capture tooling: the porch palm, the hallway figure, the swarm, the climax, the resolution.
window.__cryptPeaks = PEAKS
if (window.__cryptShow) {
  window.__cryptShow.prepareFrame = prepareVideosForCapture
  window.__cryptShow.preload = preload
}

// Headless capture waits on this before its first frame: the resting capture (and with ?capture, ?autoplay or
// ?at every show asset), plus Inter Variable at the weights the canvas draws with.
const fontLoads = document.fonts
  ? ['400 16px "Inter Variable"', '600 64px "Inter Variable"'].map((f) => document.fonts.load(f).catch(() => null))
  : []
window.__cryptReady = Promise.all([firstReady, ...(eager ? [preload()] : []), ...fontLoads])
  .then(() => (document.fonts ? document.fonts.ready : null))
  .then(() => {
    resize()
    repaint()
    return true
  })
