// The homepage's only module at load: the install command's Copy button, the lightbox for the 0.2.0 film, and the
// character who plays the hidden film. Neither film loads with the page. The tour (v2/tour.mp4) and its poster are
// fetched only when the lightbox opens; the hidden film (show/main.js) and all of its media load only when he is
// pressed, or at once with ?capture, ?autoplay or ?at for headless capture.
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

// The 0.2.0 film. Its <video> sits in a <template>, which fetches nothing. Opening the lightbox puts a copy on the
// page and plays it; closing stops the download, takes the video off the page and leaves the lightbox as it began.
const lightbox = document.getElementById("film")
const frame = document.getElementById("film-frame")
const template = document.getElementById("film-template")
const opener = document.getElementById("film-open")

if (lightbox && frame && template && opener && lightbox.showModal) {
  let video = null

  const clear = () => {
    if (!video) return
    video.pause()
    video.removeAttribute("src")
    video.load()
    video.remove()
    video = null
  }

  opener.addEventListener("click", () => {
    if (lightbox.open) return
    clear()
    video = template.content.firstElementChild.cloneNode(true)
    frame.append(video)
    lightbox.showModal()
    // The press that opened it lets the film start with its sound on; if that is refused, the controls are there.
    const started = video.play()
    if (started) started.catch(() => {})
  })

  lightbox.addEventListener("close", clear)
  // A press on the backdrop lands on the dialog itself; anything inside it is a child.
  lightbox.addEventListener("click", (e) => {
    if (e.target === lightbox) lightbox.close()
  })
  document.getElementById("film-close")?.addEventListener("click", () => lightbox.close())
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