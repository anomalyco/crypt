// Ryan Procedural v2 Talking Head — 100% deterministic AND silky smooth (Gaussian temporal filter).
// Eliminates word-boundary & mid-word viseme jitter while preserving exact seek(t) repeatability.

const clamp = (x, a, b) => Math.max(a, Math.min(b, x));
const lerp = (a, b, t) => a + (b - a) * t;
const smooth = (a, b, x) => {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};

const INK = "#f7f7f2";
const RIM_STEPS = [0.1, 0.09, 0.081, 0.073, 0.066, 0.06, 0.054, 0.049, 0.044, 0.039, 0.035, 0.031, 0.027, 0.023, 0.02, 0.017, 0.014, 0.011, 0.008, 0.005];
const BODY_RX = 0.8;

function eggPoint(theta, inset, jawY) {
  const y = Math.sin(theta);
  const x = (BODY_RX - inset) * (1 - 0.08 * y) * Math.cos(theta);
  return [x, y * (1 - inset) * (y > 0 ? jawY : 1)];
}
function eggPath(ctx, inset = 0, jawY = 1) {
  ctx.beginPath();
  for (let i = 0; i <= 72; i++) {
    const [x, y] = eggPoint((i / 72) * Math.PI * 2, inset, jawY);
    if (i) ctx.lineTo(x, y); else ctx.moveTo(x, y);
  }
  ctx.closePath();
}
function eggArc(ctx, inset, from, to) {
  ctx.beginPath();
  let first = true;
  for (let i = 0; i <= 240; i++) {
    const [x, y] = eggPoint(-Math.PI + (i / 240) * Math.PI * 2, inset, 1);
    const a = Math.atan2(y, x);
    if (a < from || a > to) continue;
    if (first) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    first = false;
  }
}

// Smooth whole-word primary viseme (no mid-word character-index snapping!)
function wordViseme(word, frac) {
  const w = String(word || "").toLowerCase().replace(/[^a-z']/g, "");
  if (!w) return { w: 0.96, round: 0, press: 0, open: 0.4 };

  // Smooth bilabial pinch only at very start/end of M/B/P words
  let press = 0;
  if (/^[mbp]/.test(w)) press = Math.max(press, (1 - smooth(0.0, 0.22, frac)) * 0.85);
  if (/[mbp]$/.test(w)) press = Math.max(press, smooth(0.78, 1.0, frac) * 0.80);

  // Dominant vowel shape for the word (smooth across the syllable, zero internal jumps)
  if (/oo|ou|ow|oh|wo|who|no|do|to|you|go|so|blow|know|close|porch|look|bot|room/.test(w)) {
    return { w: 0.62, round: 0.78, press, open: 0.68 };
  }
  if (/ee|ea|ie|me|be|he|we|clean|creepy|weird|read|easy|sick|shirt|wifi|ci/.test(w) || w === "e") {
    return { w: 1.18, round: 0.06, press, open: 0.56 };
  }
  if (/a|ah|ar|au|al|all|plan|grand|draft|scam|nah|ram|tab|back|gray|wait|that|what|mark|marcus/.test(w)) {
    return { w: 1.04, round: 0.16, press, open: 0.86 };
  }
  return { w: 0.96, round: 0.16, press, open: 0.60 };
}

function wordBeat(word) {
  const w = String(word || "").toLowerCase().replace(/[^a-z']/g, "");
  if (/^(no|never|nah|stop|don't|not)$/.test(w)) return "shake";
  if (/^(wait|what|why|whoa|really|huh|creepy|video|unplugged)$/.test(w)) return "surprise";
  if (/^(secret|waiting|promise|sorry|scam|wire|crypt|local|porch|gray|shirt|unknown)$/.test(w)) return "sneaky";
  if (/^(tear|throw|pit|burn|gone|killed|blow|house|behind)$/.test(w)) return "intense";
  return "neutral";
}

const MODES = {
  calm:     { smile: 0.45, browL: 0.30, browR: 0.30, angL: 0,     angR: 0,     sq: 0.14, fy: 0,     gy: 0.04,  anger: 0,    pupil: 1.0,  skew: 0.05 },
  warm:     { smile: 0.62, browL: 0.38, browR: 0.41, angL: -0.03, angR: 0.03,  sq: 0.20, fy: 0,     gy: 0.04,  anger: 0,    pupil: 1.0,  skew: 0.08 },
  curious:  { smile: 0.28, browL: 0.22, browR: 0.68, angL: 0.08,  angR: -0.08, sq: 0.12, fy: -0.02, gy: 0.0,   anger: 0,    pupil: 0.92, skew: 0.18 },
  whisper:  { smile: 0.50, browL: 0.08, browR: 0.48, angL: 0.18,  angR: -0.12, sq: 0.46, fy: 0.09,  gy: -0.42, anger: 0.14, pupil: 0.74, skew: 0.38 },
  sinister: { smile: 0.78, browL: -0.16,browR: 0.42, angL: 0.34,  angR: -0.22, sq: 0.56, fy: 0.12,  gy: -0.52, anger: 0.36, pupil: 0.58, skew: 0.48 },
  smug:     { smile: 0.70, browL: 0.14, browR: 0.60, angL: 0.15,  angR: -0.08, sq: 0.40, fy: 0.05,  gy: -0.22, anger: 0.10, pupil: 0.86, skew: 0.44 },
  manic:    { smile: 1.08, browL: 0.85, browR: 0.92, angL: -0.10, angR: 0.10,  sq: 0.14, fy: -0.03, gy: -0.14, anger: 0.62, pupil: 0.54, skew: 0.22 },
  angry:    { smile: -0.60,browL: -0.32,browR: -0.32,angL: 0.46,  angR: -0.46, sq: 0.60, fy: 0.09,  gy: -0.36, anger: 0.78, pupil: 0.64, skew: -0.18 },
};

// Raw unsmooth instantaneous target at a given sample time
function rawTargetAt(t, WORDS, envAt, base, exag) {
  const vol = clamp(envAt(t) * 1.12, 0, 1);

  let active = null;
  if (WORDS && WORDS.length) {
    for (let i = 0; i < WORDS.length; i++) {
      const [text, a, b] = WORDS[i];
      if (t >= a - 0.03 && t <= b + 0.04) {
        active = { text, start: a, end: b, idx: i };
        break;
      }
      if (a > t + 0.05) break;
    }
  }

  let mouth = 0;
  let mouthW = 0.96;
  let mouthRound = 0;
  let mouthPress = 0;
  let smile = base.smile;
  let mouthSkew = base.skew + Math.sin(t * 0.7) * 0.06;
  let browUpL = base.browL;
  let browUpR = base.browR;
  let browAngL = base.angL;
  let browAngR = base.angR;
  let squintL = base.sq;
  let squintR = base.sq;
  let faceX = Math.sin(t * 0.75) * 0.022;
  let faceY = base.fy;
  let tilt = Math.sin(t * 0.55) * 0.028;
  let gazeX = Math.sin(t * 0.45) * 0.10;
  let gazeY = base.gy;
  let anger = base.anger;
  let pupil = base.pupil;

  if (active) {
    const dur = Math.max(0.09, active.end - active.start);
    const frac = clamp((t - active.start) / dur, 0, 1);
    const syll = Math.sin(frac * Math.PI);
    const v = wordViseme(active.text, frac);

    mouthW = lerp(0.96, v.w, 0.35 + 0.65 * syll);
    mouthRound = v.round * (0.25 + 0.75 * syll);
    mouthPress = v.press;
    mouth = clamp((vol * 0.66 + v.open * syll * 0.36) * exag * (1 - mouthPress * 0.85), 0, 1.12);

    const beat = wordBeat(active.text);
    const envPulse = syll * clamp(vol * 1.15 + 0.2, 0, 1);
    if (beat === "shake") {
      faceX += Math.sin((t - active.start) * 16) * 0.065 * syll;
      tilt += Math.sin((t - active.start) * 12) * 0.075 * syll;
      browUpL -= 0.12 * syll;
      browUpR += 0.20 * syll;
      mouthSkew += 0.25 * syll;
    } else if (beat === "surprise") {
      browUpL += 0.38 * envPulse;
      browUpR += 0.44 * envPulse;
      tilt += Math.sin(active.idx * 1.7) * 0.08 * syll;
      faceY -= 0.04 * syll;
      squintL *= (1 - 0.55 * syll);
      squintR *= (1 - 0.55 * syll);
    } else if (beat === "sneaky") {
      faceY += 0.055 * syll;
      gazeY = lerp(gazeY, -0.48, syll * 0.65);
      browUpR += 0.22 * syll;
      mouthSkew += 0.26 * syll;
      squintL = clamp(squintL + 0.18 * syll, 0, 0.80);
      squintR = clamp(squintR + 0.18 * syll, 0, 0.80);
    } else if (beat === "intense") {
      anger = clamp(anger + 0.25 * syll, 0, 1);
      browAngL += 0.20 * syll;
      browAngR -= 0.20 * syll;
      faceY += 0.04 * syll;
    } else {
      browUpL += envPulse * 0.20;
      browUpR += envPulse * 0.26;
      faceY += envPulse * 0.022;
      tilt += Math.sin(active.idx * 1.3) * 0.042 * syll;
    }
  } else if (vol > 0.12) {
    // Smooth gentle chuckle/breath reactivity (no harsh snap!)
    const c = smooth(0.12, 0.42, vol);
    smile = lerp(smile, Math.max(smile, 0.92), c * 0.7);
    squintL = lerp(squintL, Math.max(squintL, 0.52), c * 0.7);
    squintR = lerp(squintR, Math.max(squintR, 0.52), c * 0.7);
    browUpL += 0.18 * c;
    browUpR += 0.18 * c;
    mouthW = lerp(mouthW, 1.14, c * 0.65);
    mouth = clamp(vol * 0.85 * exag * c, 0, 0.95);
  }

  return {
    mouth, mouthW, mouthRound, mouthPress, smile, mouthSkew,
    browUpL, browUpR, browAngL, browAngR,
    squintL, squintR, faceX, faceY, tilt, gazeX, gazeY, anger, pupil,
  };
}

// Precomputed normalized Gaussian tap offsets & weights
const MOUTH_OFFS = [-0.06, -0.04, -0.02, 0, 0.02, 0.04, 0.06];
const MOUTH_WTS  = [0.06,   0.13,  0.20, 0.22, 0.20, 0.13, 0.06];

const FACE_OFFS  = [-0.16, -0.11, -0.06, -0.02, 0.02, 0.06, 0.11, 0.16];
const FACE_WTS   = [0.04,   0.09,  0.16,  0.21, 0.21, 0.16, 0.09, 0.04];

/**
 * Pure deterministic, butter-smooth Ryan Procedural v2 pose at time t!
 * Uses two-band Gaussian temporal convolution (fast for mouth visemes, silky for brows/head/eyes)
 * so there are ZERO 1-frame pops or word-boundary glitches, and seek(t) is 100% repeatable.
 */
export function ryanPoseAt(t, WORDS, envAt, opts = {}) {
  const mode = opts.mode ?? "warm";
  const exag = opts.exag ?? 1.08;
  const base = MODES[mode] || MODES.calm;

  // Fast silky mouth kernel (±60ms)
  let mouth = 0, mouthW = 0, mouthRound = 0, mouthPress = 0;
  for (let i = 0; i < MOUTH_OFFS.length; i++) {
    const w = MOUTH_WTS[i];
    const p = rawTargetAt(t + MOUTH_OFFS[i], WORDS, envAt, base, exag);
    mouth += p.mouth * w;
    mouthW += p.mouthW * w;
    mouthRound += p.mouthRound * w;
    mouthPress += p.mouthPress * w;
  }

  // Silky head/brow/eye/expression kernel (±160ms)
  let smile = 0, mouthSkew = 0, browUpL = 0, browUpR = 0, browAngL = 0, browAngR = 0;
  let squintL = 0, squintR = 0, faceX = 0, faceY = 0, tilt = 0, gazeX = 0, gazeY = 0, anger = 0, pupil = 0;
  for (let i = 0; i < FACE_OFFS.length; i++) {
    const w = FACE_WTS[i];
    const p = rawTargetAt(t + FACE_OFFS[i], WORDS, envAt, base, exag);
    smile += p.smile * w;
    mouthSkew += p.mouthSkew * w;
    browUpL += p.browUpL * w;
    browUpR += p.browUpR * w;
    browAngL += p.browAngL * w;
    browAngR += p.browAngR * w;
    squintL += p.squintL * w;
    squintR += p.squintR * w;
    faceX += p.faceX * w;
    faceY += p.faceY * w;
    tilt += p.tilt * w;
    gazeX += p.gazeX * w;
    gazeY += p.gazeY * w;
    anger += p.anger * w;
    pupil += p.pupil * w;
  }

  // Smooth deterministic blink (never flickers!)
  let blink = 0;
  const cyc = ((t + 1.1) % 3.6 + 3.6) % 3.6;
  if (cyc < 0.14) blink = Math.sin((cyc / 0.14) * Math.PI);

  return {
    mouth, mouthW, mouthRound, mouthPress, smile, mouthSkew,
    browUpL, browUpR, browAngL, browAngR,
    squintL, squintR, blink,
    faceX, faceY, tilt, gazeX, gazeY, anger, pupil,
    mouthStyle: opts.mouthStyle ?? "sculpted",
  };
}

function buildSculptedMouthPath(ctx, mw, mh, smile, skew, round) {
  const sm = clamp(smile, -1, 1.2);
  const cornerBaseY = -sm * 0.042 * (1 - round * 0.85);
  const cLY = cornerBaseY + skew * 0.028 * (1 - round * 0.7);
  const cRY = cornerBaseY - skew * 0.028 * (1 - round * 0.7);
  const topDip = Math.max(0, sm) * 0.028 * (1 - round);
  const topLift = Math.max(0, -sm) * 0.042 * (1 - round);
  const topY = -mh * lerp(0.56, 0.92, round) + topDip - topLift;
  const botY = mh * lerp(0.95, 0.96, round) + Math.max(0, sm) * 0.015;
  const kTopX = mw * lerp(0.62, 0.56, round);
  const kBotX = mw * lerp(0.68, 0.56, round);
  const cornerRoundY = mh * lerp(0.24, 0.54, round);

  ctx.beginPath();
  ctx.moveTo(-mw, cLY);
  ctx.bezierCurveTo(-mw, cLY - cornerRoundY * (0.35 + 0.65 * round), -kTopX, topY, 0, topY);
  ctx.bezierCurveTo(kTopX, topY, mw, cRY - cornerRoundY * (0.35 + 0.65 * round), mw, cRY);
  ctx.bezierCurveTo(mw, cRY + cornerRoundY * (0.65 + 0.35 * round), kBotX, botY, 0, botY);
  ctx.bezierCurveTo(-kBotX, botY, -mw, cLY + cornerRoundY * (0.65 + 0.35 * round), -mw, cLY);
  ctx.closePath();
  return { topY, botY };
}

export function drawRyanHead(ctx, hd) {
  const R = hd.R;
  const anger = clamp(hd.anger ?? 0, 0, 1);
  const mouth = clamp(hd.mouth ?? 0, 0, 1.3);
  const smile = clamp(hd.smile ?? 0.35, -1.1, 1.4);
  const skew = clamp(hd.mouthSkew ?? 0, -1, 1);
  const round = clamp(hd.mouthRound ?? 0, 0, 1);
  const press = clamp(hd.mouthPress ?? 0, 0, 1);
  const fx = clamp(hd.faceX ?? 0, -0.26, 0.26);
  const fy = clamp(hd.faceY ?? 0, -0.22, 0.24);
  const roar = smooth(0.45, 0.95, Math.max(mouth, anger * 0.8));
  const jawY = 1 + 0.12 * mouth * (0.35 + 0.65 * roar);

  ctx.save();
  ctx.translate(hd.x, hd.y);
  ctx.rotate(hd.tilt ?? 0);
  ctx.scale((hd.sx ?? 1) * R, (hd.sy ?? 1) * R);
  ctx.lineJoin = "round";

  // Obsidian egg body
  const g = ctx.createLinearGradient(-0.62 + fx * 0.4, -0.92 + fy * 0.3, 0.5, 0.86);
  g.addColorStop(0, "#23242b");
  g.addColorStop(0.5, "#0e0e12");
  g.addColorStop(1, "#050507");
  eggPath(ctx, 0, jawY);
  ctx.fillStyle = g;
  ctx.fill();

  ctx.save();
  eggPath(ctx, 0, jawY);
  ctx.clip();

  if (anger > 0.08) {
    const y0 = -0.68 + (1 - anger) * 1.25;
    const hg = ctx.createLinearGradient(0, y0, 0, 0.98);
    hg.addColorStop(0, "rgba(180,24,14,0)");
    hg.addColorStop(0.55, `rgba(230,44,20,${(anger * 0.38).toFixed(3)})`);
    hg.addColorStop(1, `rgba(255,95,35,${(anger * 0.68).toFixed(3)})`);
    ctx.fillStyle = hg;
    ctx.fillRect(-1, y0, 2, 1.3 - y0);
  }

  if ((hd.underlit ?? 0) > 0.01) {
    const ul = clamp(hd.underlit, 0, 1);
    const [ur, ug, ub] = hd.rimTint ?? [225, 38, 34];
    const ugrad = ctx.createRadialGradient(0, 0.95, 0.05, 0, 0.72, 1.05);
    ugrad.addColorStop(0, `rgba(${ur},${ug},${ub},${(0.48 * ul).toFixed(3)})`);
    ugrad.addColorStop(0.55, `rgba(${ur},${ug},${ub},${(0.15 * ul).toFixed(3)})`);
    ugrad.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = ugrad;
    ctx.fillRect(-1, -1, 2, 2.3);
  }

  // Glossy specular window reflection
  ctx.save();
  ctx.translate(-0.33 - fx * 0.22, -0.66 - fy * 0.16);
  ctx.rotate(-0.52);
  ctx.scale(0.44, 0.15);
  const sh = ctx.createRadialGradient(0, 0, 0, 0, 0, 1);
  sh.addColorStop(0, "rgba(242,247,255,0.17)");
  sh.addColorStop(0.5, "rgba(242,247,255,0.07)");
  sh.addColorStop(1, "rgba(242,247,255,0)");
  ctx.fillStyle = sh;
  ctx.fillRect(-1, -1, 2, 2);
  ctx.restore();

  ctx.lineCap = "round";
  eggArc(ctx, 0.115, -2.08 - 0.25, -2.08 + 0.25);
  ctx.lineWidth = 0.056;
  ctx.strokeStyle = "rgba(242,247,255,0.74)";
  ctx.stroke();
  eggArc(ctx, 0.115, -2.4616 - 0.03, -2.4616 + 0.03);
  ctx.lineWidth = 0.048;
  ctx.strokeStyle = "rgba(242,247,255,0.46)";
  ctx.stroke();
  ctx.lineCap = "butt";

  let prev = 0;
  for (const h of RIM_STEPS) {
    const p = Math.exp(-(h * h) / (2 * 0.029 * 0.029));
    const k = p - prev;
    prev = p;
    const rs = ctx.createLinearGradient(0, -1, 0, 1.05);
    rs.addColorStop(0, "rgba(235,240,250," + (0.8 * k).toFixed(4) + ")");
    rs.addColorStop(1, "rgba(235,240,250," + (0.3 * k).toFixed(4) + ")");
    eggPath(ctx, 0.012, jawY);
    ctx.lineWidth = h * 2;
    ctx.strokeStyle = rs;
    ctx.stroke();
  }

  if (hd.rimTint && (hd.rimStrength ?? 0) > 0.01) {
    const [rr, rg, rb] = hd.rimTint;
    const rs2 = clamp(hd.rimStrength, 0, 1);
    const tr = ctx.createLinearGradient(0, -1, 0, 1.05);
    tr.addColorStop(0, `rgba(${rr},${rg},${rb},${(0.28 * rs2).toFixed(3)})`);
    tr.addColorStop(0.55, `rgba(${rr},${rg},${rb},${(0.65 * rs2).toFixed(3)})`);
    tr.addColorStop(1, `rgba(${rr},${rg},${rb},${(0.95 * rs2).toFixed(3)})`);
    eggPath(ctx, 0.014, jawY);
    ctx.lineWidth = 0.048;
    ctx.strokeStyle = tr;
    ctx.stroke();
  }

  if ((hd.cracks ?? 0) > 0.01) {
    const ck = clamp(hd.cracks, 0, 1);
    const [cr, cg, cb] = hd.rimTint ?? [255, 56, 38];
    const paths = [
      [[-0.55, -0.58], [-0.32, -0.34], [-0.42, -0.1], [-0.22, 0.14], [-0.34, 0.42]],
      [[0.52, -0.46], [0.34, -0.22], [0.46, 0.05], [0.24, 0.34], [0.36, 0.62]],
      [[-0.12, -0.88], [-0.04, -0.62], [0.08, -0.44], [0.02, -0.22]],
      [[-0.18, 0.74], [0.04, 0.56], [0.26, 0.72]]
    ];
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    for (const pts of paths) {
      ctx.beginPath();
      pts.forEach(([px, py], i) => (i ? ctx.lineTo(px, py) : ctx.moveTo(px, py)));
      ctx.lineWidth = 0.036 * ck;
      ctx.strokeStyle = `rgba(${cr},${cg},${cb},${(0.32 * ck).toFixed(3)})`;
      ctx.stroke();
      ctx.lineWidth = 0.012 * ck;
      ctx.strokeStyle = `rgba(255,235,215,${(0.84 * ck).toFixed(3)})`;
      ctx.stroke();
    }
  }
  ctx.restore();

  // Eyes & Brows
  const pupil = clamp(hd.pupil ?? 1, 0.35, 1.25);
  for (const s of [-1, 1]) {
    const left = s < 0;
    const blink = clamp(left ? (hd.blinkL ?? hd.blink ?? 0) : (hd.blinkR ?? hd.blink ?? 0), 0, 1);
    const open = clamp(1 - blink, 0.04, 1);
    const lid = clamp(left ? (hd.lidL ?? hd.lid ?? 0) : (hd.lidR ?? hd.lid ?? 0), 0, 1);
    const squint = clamp(left ? (hd.squintL ?? hd.squint ?? 0) : (hd.squintR ?? hd.squint ?? 0), 0, 1);
    const browUp = clamp(left ? (hd.browUpL ?? hd.browUp ?? 0.35) : (hd.browUpR ?? hd.browUp ?? 0.35), -0.7, 1.35);
    const browAngCustom = left ? hd.browAngL : hd.browAngR;
    const browAng = browAngCustom !== undefined ? browAngCustom : -s * (anger * 0.62 + squint * 0.16);

    const perspX = 1 - s * fx * 0.65;
    const ex = s * 0.27 * perspX + fx * 1.15;
    const ey = -0.115 + fy * 1.05;
    const rx = 0.148 * (1 - Math.max(0, s * fx) * 0.55);
    const eyeWide = 1 + 0.1 * clamp(browUp, 0, 1.2);
    const ry = 0.206 * eyeWide;

    const slope = Math.tan(clamp(browAng * 0.58, -0.56, 0.56));
    const top = (x) => -ry + (lid * 0.92 + (1 - open) * 1.68 + anger * 0.22) * ry + x * slope * 0.65;
    const cheekPush = clamp(squint * 0.78 + Math.max(0, smile) * 0.26, 0, 0.86);
    const bot = (x) => ry - (cheekPush + (1 - open) * 0.52) * ry - x * x * 1.15;

    const N = 28;
    const up = [], down = [];
    for (let i = 0; i <= N; i++) {
      const x = -rx + (2 * rx * i) / N;
      const e = ry * Math.sqrt(Math.max(0, 1 - (x * x) / (rx * rx)));
      const a = Math.max(-e, top(x));
      const b = Math.min(e, bot(x));
      if (b - a > 0.004) { up.push([x, a]); down.push([x, b]); }
    }
    if (up.length > 1) {
      ctx.save();
      ctx.translate(ex, ey);
      ctx.beginPath();
      up.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
      for (let i = down.length - 1; i >= 0; i--) ctx.lineTo(down[i][0], down[i][1]);
      ctx.closePath();
      ctx.fillStyle = INK;
      ctx.fill();
      ctx.clip();

      const sg = ctx.createRadialGradient(0, 0, rx * 0.5, 0, 0, ry * 1.05);
      sg.addColorStop(0, "rgba(0,0,0,0)");
      sg.addColorStop(1, "rgba(0,0,0,0.14)");
      ctx.fillStyle = sg;
      ctx.fillRect(-rx, -ry, rx * 2, ry * 2);

      if ((hd.eyeGlow ?? 0) > 0.01) {
        const eg = clamp(hd.eyeGlow, 0, 1);
        ctx.fillStyle = hd.eyeGlowColor ?? `rgba(255,46,38,${(0.36 * eg).toFixed(3)})`;
        ctx.fillRect(-rx, -ry, rx * 2, ry * 2);
      }

      const px = clamp(hd.gazeX ?? 0, -1, 1) * 0.068;
      const py = clamp(hd.gazeY ?? 0, -1, 1) * 0.078;
      const pr = 0.076 * pupil;
      ctx.beginPath();
      ctx.arc(px, py, pr, 0, Math.PI * 2);
      ctx.fillStyle = "#08080a";
      ctx.fill();
      ctx.fillStyle = "#fff";
      ctx.beginPath();
      ctx.arc(px - 0.022 * pupil, py - 0.025 * pupil, 0.019 * Math.max(0.7, pupil), 0, Math.PI * 2);
      ctx.fill();
      ctx.globalAlpha = 0.85;
      ctx.beginPath();
      ctx.arc(px + 0.02 * pupil, py + 0.022 * pupil, 0.009 * Math.max(0.7, pupil), 0, Math.PI * 2);
      ctx.fill();
      ctx.globalAlpha = 1;
      ctx.restore();
    }

    const by = -0.415 - browUp * 0.115 + anger * 0.05 + fy * 1.08;
    const bx = ex;
    const halfLen = 0.144 * (1 - Math.max(0, s * fx) * 0.4);
    const dx = Math.cos(browAng) * halfLen;
    const dy = Math.sin(browAng) * halfLen;
    const inner = [bx - s * dx, by - s * dy, 0.045];
    const outer = [bx + s * dx, by + s * dy, 0.026];
    const nx = -dy / halfLen;
    const ny = dx / halfLen;
    ctx.fillStyle = INK;
    ctx.beginPath();
    ctx.moveTo(inner[0] + nx * inner[2], inner[1] + ny * inner[2]);
    ctx.lineTo(outer[0] + nx * outer[2], outer[1] + ny * outer[2]);
    ctx.lineTo(outer[0] - nx * outer[2], outer[1] - ny * outer[2]);
    ctx.lineTo(inner[0] - nx * inner[2], inner[1] - ny * inner[2]);
    ctx.closePath();
    ctx.fill();
    for (const [x, y, r] of [inner, outer]) {
      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  // Sculpted Pixar/2D Mouth with smooth non-flickering open/closed blend
  const effMouth = mouth * (1 - press * 0.88);
  const openBlend = smooth(0.08, 0.19, effMouth);
  const baseWide = clamp(hd.mouthW ?? 1, 0.46, 1.32);
  const wOpen = lerp(baseWide, 0.50, round * 0.82);
  const mwClosed = (0.165 + Math.max(0, smile) * 0.052) * (1 - press * 0.10);
  const mwOpen = (0.155 + 0.140 * clamp(effMouth, 0, 1.1)) * wOpen;
  const mw = lerp(mwClosed, mwOpen, openBlend);
  const mh = (0.03 + 0.190 * clamp(effMouth, 0, 1.12)) * lerp(0.92, 1.22, round);
  const mx = fx * 0.96;
  const my = 0.305 + 0.072 * clamp(effMouth, 0, 1) + fy * 0.94;

  ctx.save();
  ctx.translate(mx, my);

  if (openBlend < 0.98) {
    ctx.save();
    ctx.globalAlpha = 1 - openBlend;
    const sm = clamp(smile, -1, 1.2);
    const cLY = -sm * 0.048 + skew * 0.030;
    const cRY = -sm * 0.048 - skew * 0.030;
    const midY = sm * 0.030 + press * 0.010;
    ctx.beginPath();
    ctx.moveTo(-mw, cLY);
    ctx.quadraticCurveTo(0, midY, mw, cRY);
    ctx.lineCap = "round";
    ctx.lineWidth = 0.030 + 0.010 * press;
    ctx.strokeStyle = "#f5f5f2";
    ctx.stroke();
    ctx.restore();
  }

  if (openBlend > 0.02) {
    ctx.save();
    ctx.globalAlpha = openBlend;
    const { topY, botY } = buildSculptedMouthPath(ctx, mw, mh, smile, skew, round);
    const cg = ctx.createLinearGradient(0, topY, 0, botY);
    cg.addColorStop(0, "#100608");
    cg.addColorStop(1, "#240a0f");
    ctx.fillStyle = cg;
    ctx.fill();

    ctx.save();
    ctx.clip();
    const tongueVis = smooth(0.32, 0.56, effMouth);
    if (tongueVis > 0.02) {
      ctx.globalAlpha = openBlend * tongueVis;
      const tH = Math.max(0.03, (botY - topY) * 0.40);
      const tg = ctx.createLinearGradient(0, botY - tH, 0, botY);
      tg.addColorStop(0, "#cc4c58");
      tg.addColorStop(1, "#7d1d27");
      ctx.fillStyle = tg;
      ctx.beginPath();
      ctx.ellipse(0, botY + tH * 0.18, mw * 0.68, tH, 0, 0, Math.PI * 2);
      ctx.fill();
    }
    const teethVis = smooth(0.14, 0.28, effMouth) * (1 - round * 0.82);
    if (teethVis > 0.02) {
      ctx.globalAlpha = openBlend * teethVis;
      const th = Math.min(0.068, (botY - topY) * (0.34 + Math.max(0, smile) * 0.08));
      ctx.fillStyle = "#f7f7f4";
      ctx.beginPath();
      ctx.roundRect(-mw * 0.92, topY - 0.03, mw * 1.84, th + 0.03, 0.025);
      ctx.fill();
    }
    ctx.restore();

    ctx.beginPath();
    ctx.moveTo(-mw * 0.62, botY - 0.008);
    ctx.quadraticCurveTo(0, botY + 0.024, mw * 0.62, botY - 0.008);
    ctx.lineCap = "round";
    ctx.lineWidth = 0.012;
    ctx.strokeStyle = "rgba(235, 240, 250, 0.22)";
    ctx.stroke();

    buildSculptedMouthPath(ctx, mw, mh, smile, skew, round);
    ctx.lineWidth = 0.011;
    ctx.strokeStyle = "rgba(245, 245, 242, 0.34)";
    ctx.stroke();
    ctx.restore();
  }

  ctx.restore();
  ctx.restore();
}
