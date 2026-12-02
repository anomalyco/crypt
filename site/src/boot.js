// The homepage's only script at load: the install command's Copy button, and the character who plays the hidden
// film. The film (show/main.js) and all of its media load only when he is pressed, or at once with ?capture,
// ?autoplay or ?at for headless capture.
const egg = document.getElementById("egg-trigger")
const copy = document.querySelector("button[data-copy]")

if (copy && navigator.clipboard) {
  let timer = 0
  copy.dataset.ready = ""
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(copy.dataset.copy)
      copy.textContent = "Copied"
    } catch {
      copy.textContent = "Copy failed"
    }
    clearTimeout(timer)
    timer = setTimeout(() => (copy.textContent = "Copy"), 1600)
  })
}

let media = null
let film = null

function play(pressed) {
  // Sound is unlocked inside the press itself: once the module has loaded, Safari no longer counts it as one.
  if (pressed && !media) {
    const audio = new Audio(import.meta.env.BASE_URL + "show/voice.mp3")
    audio.muted = true
    const unlock = audio.play()
    if (unlock) unlock.catch(() => {})
    const AC = window.AudioContext || window.webkitAudioContext
    let audioContext = null
    try {
      audioContext = AC ? new AC({ latencyHint: "interactive" }) : null
    } catch {}
    media = { audio, unlock, audioContext }
  }
  if (egg) egg.setAttribute("aria-busy", "true")
  film ||= import("./show/main.js")
  film
    .then(({ launchShow }) => launchShow(media || {}))
    .catch(() => {
      film = null
      if (media) media.audio.pause()
    })
    .finally(() => egg && egg.removeAttribute("aria-busy"))
}

if (egg) egg.addEventListener("click", () => play(true))

const q = new URLSearchParams(location.search)
if (q.has("capture") || q.has("autoplay") || q.has("at")) play(false)
