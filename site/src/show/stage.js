// Shared playback, real ElevenLabs MP3 SFX scheduler, procedural Web Audio SFX,
// and deterministic capture controller for Crypt concepts.

// audioContext: one made inside the user's press (boot.js), so Safari lets it run; otherwise one is made on first use.
export function createSfx(audioContext = null) {
  let ctx = audioContext
  let muted = false
  let droneNodes = null

  function ensure() {
    if (muted) return null
    if (!ctx) {
      const AC = window.AudioContext || window.webkitAudioContext
      if (!AC) return null
      ctx = new AC({ latencyHint: "interactive" })
    }
    if (ctx.state === "suspended") ctx.resume().catch(() => {})
    return ctx
  }

  function click(pitch = 620, vol = 0.14) {
    const c = ensure()
    if (!c) return
    const t = c.currentTime
    const o = c.createOscillator()
    const g = c.createGain()
    o.type = "triangle"
    o.frequency.setValueAtTime(pitch, t)
    o.frequency.exponentialRampToValueAtTime(110, t + 0.032)
    g.gain.setValueAtTime(vol, t)
    g.gain.exponentialRampToValueAtTime(0.001, t + 0.035)
    o.connect(g).connect(c.destination)
    o.start(t)
    o.stop(t + 0.04)
  }

  function slam(freq = 92, vol = 0.28, dur = 0.26) {
    const c = ensure()
    if (!c) return
    const t = c.currentTime
    const o = c.createOscillator()
    const g = c.createGain()
    o.type = "sine"
    o.frequency.setValueAtTime(freq, t)
    o.frequency.exponentialRampToValueAtTime(28, t + dur)
    g.gain.setValueAtTime(vol, t)
    g.gain.exponentialRampToValueAtTime(0.001, t + dur)
    o.connect(g).connect(c.destination)
    o.start(t)
    o.stop(t + dur + 0.02)
  }

  function metalLock(vol = 0.16) {
    const c = ensure()
    if (!c) return
    const t = c.currentTime
    ;[340, 512, 880].forEach((f, i) => {
      const o = c.createOscillator()
      const g = c.createGain()
      o.type = "square"
      o.frequency.setValueAtTime(f, t + i * 0.018)
      o.frequency.exponentialRampToValueAtTime(f * 0.45, t + i * 0.018 + 0.06)
      g.gain.setValueAtTime(vol * 0.45, t + i * 0.018)
      g.gain.exponentialRampToValueAtTime(0.001, t + i * 0.018 + 0.07)
      o.connect(g).connect(c.destination)
      o.start(t + i * 0.018)
      o.stop(t + i * 0.018 + 0.08)
    })
    slam(76, vol * 1.1, 0.2)
  }

  function ping(freq = 980, vol = 0.09, dur = 0.16) {
    const c = ensure()
    if (!c) return
    const t = c.currentTime
    const o = c.createOscillator()
    const g = c.createGain()
    o.type = "sine"
    o.frequency.setValueAtTime(freq, t)
    g.gain.setValueAtTime(vol, t)
    g.gain.exponentialRampToValueAtTime(0.0008, t + dur)
    o.connect(g).connect(c.destination)
    o.start(t)
    o.stop(t + dur + 0.02)
  }

  function rewind(vol = 0.15) {
    const c = ensure()
    if (!c) return
    const t = c.currentTime
    const o = c.createOscillator()
    const g = c.createGain()
    o.type = "sawtooth"
    o.frequency.setValueAtTime(140, t)
    o.frequency.exponentialRampToValueAtTime(1180, t + 0.28)
    const f = c.createBiquadFilter()
    f.type = "lowpass"
    f.frequency.setValueAtTime(900, t)
    g.gain.setValueAtTime(vol, t)
    g.gain.exponentialRampToValueAtTime(0.001, t + 0.3)
    o.connect(f).connect(g).connect(c.destination)
    o.start(t)
    o.stop(t + 0.32)
  }

  function setDrone(level = 0, freq = 46) {
    if (muted || level <= 0.005) {
      if (droneNodes && ctx) {
        droneNodes.gain.gain.setTargetAtTime(0.0001, ctx.currentTime, 0.12)
      }
      return
    }
    const c = ensure()
    if (!c) return
    if (!droneNodes) {
      const o1 = c.createOscillator()
      const o2 = c.createOscillator()
      const f = c.createBiquadFilter()
      const g = c.createGain()
      o1.type = "sawtooth"
      o2.type = "sine"
      o1.frequency.value = freq
      o2.frequency.value = freq * 1.503
      f.type = "lowpass"
      f.frequency.value = 140
      g.gain.value = 0.0001
      o1.connect(f)
      o2.connect(f)
      f.connect(g).connect(c.destination)
      o1.start()
      o2.start()
      droneNodes = { o1, o2, filter: f, gain: g }
    }
    droneNodes.o1.frequency.setTargetAtTime(freq, c.currentTime, 0.18)
    droneNodes.o2.frequency.setTargetAtTime(freq * 1.503, c.currentTime, 0.18)
    droneNodes.filter.frequency.setTargetAtTime(110 + level * 220, c.currentTime, 0.18)
    droneNodes.gain.gain.setTargetAtTime(Math.min(0.14, level * 0.12), c.currentTime, 0.15)
  }

  function setMuted(m) {
    muted = !!m
    if (muted && droneNodes && ctx) {
      droneNodes.gain.gain.setTargetAtTime(0.0001, ctx.currentTime, 0.05)
    }
  }

  return { click, slam, metalLock, ping, rewind, setDrone, setMuted }
}

/**
 * Coordinates live playback (ElevenLabs MP3 voice + timed real ElevenLabs SFX MP3 cues + 60fps RAF)
 * AND deterministic headless capture (?capture=1 -> window.__cryptShow.seek(t), ?at=<sec>, ?autoplay=1).
 *
 * sfxCues: Array<{ t: number, file: string, vol?: number, dur?: number, startOffset?: number, fadeIn?: number, fadeOut?: number }>
 * where file is a filename inside public/show/sfx/ (e.g. "vault-slam.mp3").
 *
 * audio, unlock, audioContext: the voice element and Web Audio context boot.js made inside the user's press, and
 * the promise of the silent play() that unlocked the voice. Without them the controller makes its own.
 */
export function createShowController({
  voiceUrl,
  audio: givenAudio = null,
  unlock = null,
  audioContext = null,
  duration,
  tailSeconds = 1.6,
  sfxCues = [],
  onRender,
  onPhaseChange,
}) {
  const params = new URLSearchParams(location.search)
  const captureMode = params.has("capture")
  const atParam = params.get("at")
  const autoplay = params.has("autoplay")
  const totalDuration = duration + tailSeconds

  const sfx = createSfx(audioContext)
  let audio = captureMode ? null : givenAudio
  let muted = false
  let phase = "idle" // "idle" | "playing" | "ended"
  let showTime = -1
  let idleTime = 0
  let wallStart = 0
  let lastWall = performance.now()
  let raf = 0
  let stopped = false
  const firedCues = new Set()
  const activeSfx = new Map() // idx -> { el, cue }
  const sfxBase = import.meta.env.BASE_URL + "show/sfx/"
  let primed = false
  // The silent play() boot.js started in the press: once it settles, park the voice at 0 unless the show runs.
  if (audio && unlock && unlock.then) {
    primed = true
    const settle = () => {
      if (phase !== "playing") {
        audio.pause()
        audio.currentTime = 0
      }
      audio.muted = muted
    }
    unlock.then(settle, settle)
  }

  function setPhase(next) {
    if (phase === next) return
    phase = next
    document.documentElement.dataset.phase = next
    onPhaseChange?.(next)
  }

  function fireCueOnce(id, fn) {
    if (captureMode) return
    if (firedCues.has(id)) return
    firedCues.add(id)
    fn()
  }

  function stopAllSfx() {
    for (const { el } of activeSfx.values()) {
      try { el.pause(); el.currentTime = 0 } catch {}
    }
    activeSfx.clear()
  }

  function syncSfxCues(t) {
    if (captureMode || !sfxCues.length) return
    for (let i = 0; i < sfxCues.length; i++) {
      const cue = sfxCues[i]
      const elapsed = t - cue.t
      const dur = cue.dur ?? 8
      if (elapsed >= 0 && elapsed < dur) {
        let entry = activeSfx.get(i)
        if (!entry) {
          const el = new Audio(sfxBase + cue.file)
          el.preload = "auto"
          el.muted = muted
          el.currentTime = (cue.startOffset ?? 0) + elapsed
          el.volume = 0
          el.play().catch(() => {})
          entry = { el, cue }
          activeSfx.set(i, entry)
        }
        const baseVol = Math.max(0, Math.min(1, cue.vol ?? 0.5))
        let gain = baseVol
        if (cue.fadeIn && elapsed < cue.fadeIn) gain *= elapsed / cue.fadeIn
        if (cue.fadeOut && elapsed > dur - cue.fadeOut) gain *= Math.max(0, (dur - elapsed) / cue.fadeOut)
        entry.el.muted = muted
        entry.el.volume = Math.max(0, Math.min(1, gain))
      } else if (activeSfx.has(i)) {
        const { el } = activeSfx.get(i)
        try { el.pause() } catch {}
        activeSfx.delete(i)
      }
    }
  }

  function ensureAudio() {
    if (audio || !voiceUrl || captureMode) return audio
    audio = new Audio(voiceUrl)
    audio.preload = "auto"
    audio.muted = muted
    return audio
  }

  // Starts fetching the voice ahead of start(); resolves once it can play through (or fails).
  function preloadVoice() {
    const a = ensureAudio()
    if (!a || a.readyState >= 4) return Promise.resolve()
    return new Promise((resolve) => {
      const done = () => {
        a.removeEventListener("canplaythrough", done)
        a.removeEventListener("error", done)
        resolve()
      }
      a.addEventListener("canplaythrough", done)
      a.addEventListener("error", done)
    })
  }

  // Called inside the click or key press when start() has to wait for media: a silent play()
  // unlocks the voice element so the later start() may play it outside the gesture (Safari).
  function prime() {
    const a = ensureAudio()
    if (!a || primed) return
    primed = true
    a.muted = true
    const p = a.play()
    const settle = () => {
      if (phase !== "playing") {
        a.pause()
        a.currentTime = 0
      }
      a.muted = muted
    }
    if (p && p.then) p.then(settle, settle)
    else settle()
  }

  function renderAt(t, idleT) {
    if (phase === "playing" && t >= 0) syncSfxCues(t)
    onRender({
      t,
      idleTime: idleT,
      phase,
      duration,
      totalDuration,
      captureMode,
      fireCue: fireCueOnce,
      sfx,
    })
  }

  function start() {
    stopped = false
    firedCues.clear()
    stopAllSfx()
    setPhase("playing")
    showTime = 0
    wallStart = performance.now()
    if (!captureMode) {
      const a = ensureAudio()
      if (a) {
        a.currentTime = 0
        a.muted = muted
        a.play().catch(() => {})
      }
    }
    renderAt(0, idleTime)
    ensureLoop()
  }

  function reset() {
    stopped = false
    firedCues.clear()
    stopAllSfx()
    if (audio) {
      audio.pause()
      audio.currentTime = 0
    }
    sfx.setDrone(0)
    showTime = -1
    setPhase("idle")
    renderAt(-1, idleTime)
    ensureLoop()
  }

  function seek(t) {
    if (t < 0) {
      showTime = -1
      setPhase("idle")
      renderAt(-1, Math.abs(t))
    } else {
      showTime = Math.min(totalDuration, t)
      setPhase(showTime >= totalDuration ? "ended" : "playing")
      renderAt(showTime, idleTime)
    }
  }

  // Silences everything and ends the frame loop: nothing runs until start() or reset().
  function stop() {
    stopped = true
    if (raf) cancelAnimationFrame(raf)
    raf = 0
    firedCues.clear()
    stopAllSfx()
    if (audio) {
      audio.pause()
      audio.currentTime = 0
    }
    sfx.setDrone(0)
    showTime = -1
    setPhase("idle")
  }

  function setMuted(m) {
    muted = !!m
    sfx.setMuted(muted)
    if (audio) audio.muted = muted
    for (const { el } of activeSfx.values()) el.muted = muted
  }

  function tick(now) {
    raf = 0
    if (stopped) return
    const dt = Math.min(0.05, (now - lastWall) / 1000)
    lastWall = now

    if (phase === "idle") {
      idleTime += dt
      renderAt(-1, idleTime)
    } else if (phase === "playing") {
      if (audio && !audio.paused && !audio.ended && Number.isFinite(audio.currentTime) && audio.currentTime > 0) {
        showTime = audio.currentTime
      } else {
        showTime = (now - wallStart) / 1000
      }
      if (showTime >= totalDuration) {
        showTime = totalDuration
        stopAllSfx()
        sfx.setDrone(0)
        setPhase("ended")
        renderAt(showTime, idleTime)
      } else {
        renderAt(showTime, idleTime)
      }
    } else if (phase === "ended") {
      idleTime += dt
      renderAt(totalDuration, idleTime)
    }

    if (!captureMode && !stopped && !raf) {
      raf = requestAnimationFrame(tick)
    }
  }

  function ensureLoop() {
    if (captureMode || stopped || raf) return
    lastWall = performance.now()
    raf = requestAnimationFrame(tick)
  }

  const api = {
    start,
    reset,
    stop,
    seek,
    setMuted,
    preloadVoice,
    prime,
    get muted() { return muted },
    get phase() { return phase },
    get time() { return showTime },
    get duration() { return duration },
    get totalDuration() { return totalDuration },
    get sfxCues() { return sfxCues },
    sfx,
  }

  window.__cryptShow = api
  document.documentElement.dataset.phase = phase

  if (atParam !== null) {
    const t = Number(atParam)
    if (Number.isFinite(t)) {
      seek(t)
      if (!captureMode) return api
    }
  } else if (captureMode) {
    seek(-0.5)
  } else if (autoplay) {
    start()
  } else {
    renderAt(-1, 0)
    ensureLoop()
  }

  return api
}
