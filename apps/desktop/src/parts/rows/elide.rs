//! Single-pass text pre-elision and remount memoization for wide list rows.
//!
//! Rune's `El::truncate()` binary-searches overflowing strings by re-shaping ~7–8 candidate
//! prefixes through Parley on each cache miss. During fast wheel scrolling over thousands of
//! unique rows, nearly every snippet overflows and misses the elision cache on first mount.
//!
//! For plain one-line list rows whose exact content width is known from `theme::frame`, this
//! module:
//! Memoizes the final truncated result per `(style, width, scale, font_epoch, text)` so remounted
//! virtual rows reuse it with zero shaping, and uses a lazily populated advance + pair-kerning
//! table only for strictly context-free LTR characters (printable ASCII, precomposed Latin-1
//! letters, CJK Unified Ideographs, and standalone single-codepoint emoji without
//! ZWJ/VS/modifiers/flags) with exact Parley verification on borderline widths. Any string with
//! complex scripts (Arabic, Hebrew, Indic, Thai, Khmer, Kana, combining marks, variation
//! selectors, ZWJ emoji sequences, regional-indicator flags) returns `None` and runs Rune's own
//! Parley truncation unchanged. Rows still keep `.truncate()` as a safety net.

use rune::TextStyle;

/// Matches `rune::runtime::commit::text_layout::text_width`: rounds device px up to 1/64 px.
#[cfg(not(target_arch = "wasm32"))]
#[inline]
fn text_width(px: f32) -> f32 {
    ((px - 1e-3) * 64.0).ceil().max(0.0) / 64.0
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use rune::TextStyle;
    use rune::text::{TextSystem, font_epoch};

    use super::text_width;

    const ELLIPSIS: &str = "…";
    /// Printable ASCII range `0x20..=0x7E` (95 characters).
    const FIRST: u8 = 0x20;
    const COUNT: usize = 95;
    /// Margin (device px) inside which a context-free advance+kern estimate is verified via
    /// Parley so boundary rows match Rune's `truncated()` pixel-for-pixel.
    const MARGIN_PX: f32 = 0.25;
    /// Slightly wider verification margin when a string contains a Latin f-ligature
    /// (`ff`, `fi`, `fl`, `ffi`, `ffl`).
    const LIG_MARGIN_PX: f32 = 0.6;
    /// Max memoized `(style, width_q, text) -> Option<String>` results across remounts.
    const ELIDE_MEMO_CAP: usize = 4096;

    type StyleKey = (u32, u32, u32, u32, u8, &'static str);

    #[inline]
    fn style_key(s: TextStyle) -> StyleKey {
        (s.size.to_bits(), s.weight.to_bits(), s.line_height.to_bits(), s.tracking.to_bits(), u8::from(s.italic), s.features)
    }

    /// Strictly context-free LTR characters with no bidi reordering, contextual joining,
    /// combining marks, variation selectors, ZWJ sequences, skin-tone modifiers, or flags.
    /// Any string containing a character outside this set takes Parley's full shaping path.
    #[inline]
    fn is_context_free_char(c: char) -> bool {
        let u = c as u32;
        matches!(
            u,
            0x0020..=0x007E       // Printable ASCII
            | 0x00C0..=0x00FF     // Precomposed Latin-1 letters (é, ï, ñ, ü, ß, …)
            | 0x4E00..=0x9FFF     // CJK Unified Ideographs (monospaced, non-kerning)
            | 0x1F300..=0x1F3FA   // Standalone emoji (excluding skin-tone modifiers 1F3FB..=1F3FF)
            | 0x1F400..=0x1F9FF   // Standalone emoji (excluding 1F1E6..=1F1FF flags, ZWJ, VS)
        )
    }

    /// CJK Ideographs and standalone emoji never pair-kern with neighbors.
    #[inline]
    fn is_non_kerning(c: char) -> bool {
        (c as u32) >= 0x4E00
    }

    /// Returns `(context_free, has_f_ligature)`. Rejects the whole string if any character
    /// requires complex shaping (Arabic, Hebrew, Indic, Thai, Khmer, combining marks, VS, ZWJ,
    /// flags, skin tones, Kana, etc.).
    #[inline]
    fn classify_simple(s: &str) -> (bool, bool) {
        let mut prev = '\0';
        let mut has_lig = false;
        for c in s.chars() {
            if !is_context_free_char(c) {
                return (false, false);
            }
            if prev == 'f' && matches!(c, 'f' | 'i' | 'l') {
                has_lig = true;
            }
            prev = c;
        }
        (true, has_lig)
    }

    const LIG_FF: usize = 0;
    const LIG_FI: usize = 1;
    const LIG_FL: usize = 2;
    const LIG_FFI: usize = 3;
    const LIG_FFL: usize = 4;
    const LIG_STRS: [&str; 5] = ["ff", "fi", "fl", "ffi", "ffl"];

    struct CharMetrics {
        style: TextStyle,
        scale: f32,
        adv: [f32; COUNT],
        ellipsis: f32,
        /// ASCII pair kerning delta `width([a, b]) - adv[a] - adv[b]`, lazily populated.
        kern: Vec<f32>,
        /// Kerning delta before an ellipsis `width([a, '…']) - adv[a] - ellipsis`, lazily populated.
        kern_ell: [f32; COUNT],
        /// Non-ASCII context-free character advances, lazily populated (bounded).
        extra_adv: HashMap<char, f32>,
        /// Non-ASCII Latin-1 kerning pairs, lazily populated (bounded).
        extra_kern: HashMap<(char, char), f32>,
        /// Exact shaped device-px widths for `ff`, `fi`, `fl`, `ffi`, `ffl`, lazily populated.
        lig_adv: [f32; 5],
    }

    impl CharMetrics {
        fn new(ts: &mut TextSystem, style: TextStyle, scale: f32) -> Self {
            let mut adv = [0.0f32; COUNT];
            let mut buf = [0u8; 1];
            for (i, slot) in adv.iter_mut().enumerate() {
                buf[0] = FIRST + i as u8;
                if let Ok(s) = std::str::from_utf8(&buf) {
                    *slot = ts.layout_rich(s, &[], style, scale, None).full_width();
                }
            }
            let ellipsis = ts.layout_rich(ELLIPSIS, &[], style, scale, None).full_width();
            Self {
                style,
                scale,
                adv,
                ellipsis,
                kern: vec![f32::NAN; COUNT * COUNT],
                kern_ell: [f32::NAN; COUNT],
                extra_adv: HashMap::new(),
                extra_kern: HashMap::new(),
                lig_adv: [f32::NAN; 5],
            }
        }

        #[inline]
        fn char_adv(&mut self, ts: &mut TextSystem, c: char, calls: &mut u32) -> f32 {
            let u = c as u32;
            if (FIRST as u32..0x7f).contains(&u) {
                return self.adv[(u - FIRST as u32) as usize];
            }
            if let Some(&w) = self.extra_adv.get(&c) {
                return w;
            }
            let mut buf = [0u8; 4];
            let s = c.encode_utf8(&mut buf);
            *calls += 1;
            let w = ts.layout_rich(s, &[], self.style, self.scale, None).full_width();
            if self.extra_adv.len() >= 2048 {
                self.extra_adv.clear();
            }
            self.extra_adv.insert(c, w);
            w
        }

        #[inline]
        fn pair_kern(&mut self, ts: &mut TextSystem, a: char, b: char, calls: &mut u32) -> f32 {
            if is_non_kerning(a) || is_non_kerning(b) {
                return 0.0;
            }
            let (ua, ub) = (a as u32, b as u32);
            if (FIRST as u32..0x7f).contains(&ua) && (FIRST as u32..0x7f).contains(&ub) {
                let ia = (ua - FIRST as u32) as usize;
                let ib = (ub - FIRST as u32) as usize;
                let idx = ia * COUNT + ib;
                let v = self.kern[idx];
                if !v.is_nan() {
                    return v;
                }
                let buf = [ua as u8, ub as u8];
                let delta = match std::str::from_utf8(&buf) {
                    Ok(s) => {
                        *calls += 1;
                        ts.layout_rich(s, &[], self.style, self.scale, None).full_width() - self.adv[ia] - self.adv[ib]
                    }
                    Err(_) => 0.0,
                };
                self.kern[idx] = delta;
                return delta;
            }
            if let Some(&v) = self.extra_kern.get(&(a, b)) {
                return v;
            }
            let aa = self.char_adv(ts, a, calls);
            let ab = self.char_adv(ts, b, calls);
            let mut buf = String::with_capacity(8);
            buf.push(a);
            buf.push(b);
            *calls += 1;
            let delta = ts.layout_rich(&buf, &[], self.style, self.scale, None).full_width() - aa - ab;
            if self.extra_kern.len() >= 4096 {
                self.extra_kern.clear();
            }
            self.extra_kern.insert((a, b), delta);
            delta
        }

        #[inline]
        fn ell_kern(&mut self, ts: &mut TextSystem, a: char, calls: &mut u32) -> f32 {
            if is_non_kerning(a) {
                return 0.0;
            }
            let ua = a as u32;
            if (FIRST as u32..0x7f).contains(&ua) {
                let ia = (ua - FIRST as u32) as usize;
                let v = self.kern_ell[ia];
                if !v.is_nan() {
                    return v;
                }
                let mut s = String::with_capacity(4);
                s.push(a);
                s.push_str(ELLIPSIS);
                *calls += 1;
                let delta = ts.layout_rich(&s, &[], self.style, self.scale, None).full_width() - self.adv[ia] - self.ellipsis;
                self.kern_ell[ia] = delta;
                return delta;
            }
            self.pair_kern(ts, a, '…', calls)
        }

        #[inline]
        fn lig_width(&mut self, ts: &mut TextSystem, kind: usize, calls: &mut u32) -> f32 {
            let v = self.lig_adv[kind];
            if !v.is_nan() {
                return v;
            }
            *calls += 1;
            let w = ts.layout_rich(LIG_STRS[kind], &[], self.style, self.scale, None).full_width();
            self.lig_adv[kind] = w;
            w
        }

        /// Device-px width estimate for a context-free LTR string, or `None` for complex scripts.
        fn simple_width_px(&mut self, ts: &mut TextSystem, s: &str, calls: &mut u32) -> Option<f32> {
            let (simple, has_lig) = classify_simple(s);
            if !simple {
                return None;
            }
            let bytes = s.as_bytes();
            let mut w = 0.0f32;
            let mut prev: Option<char> = None;
            let mut i = 0usize;
            while i < bytes.len() {
                if has_lig
                    && bytes[i] == b'f'
                    && let Some((kind, len, last_c)) = match_lig(bytes, i)
                {
                    if let Some(p) = prev {
                        w += self.pair_kern(ts, p, 'f', calls);
                    }
                    w += self.lig_width(ts, kind, calls);
                    prev = Some(last_c);
                    i += len;
                    continue;
                }
                let c = s[i..].chars().next()?;
                if let Some(p) = prev {
                    w += self.pair_kern(ts, p, c, calls);
                }
                w += self.char_adv(ts, c, calls);
                prev = Some(c);
                i += c.len_utf8();
            }
            Some(w)
        }

        fn measure_exact_px(&self, ts: &mut TextSystem, s: &str, calls: &mut u32) -> f32 {
            *calls += 1;
            ts.layout_rich(s, &[], self.style, self.scale, None).full_width()
        }

        fn measure_cut_px(&self, ts: &mut TextSystem, s: &str, head: usize, buf: &mut String, calls: &mut u32) -> f32 {
            buf.clear();
            buf.push_str(&s[..head]);
            buf.push_str(ELLIPSIS);
            self.measure_exact_px(ts, buf, calls)
        }

        /// Exact pre-elision matching Rune's `text_layout::truncated` (End elision) for strictly
        /// context-free LTR strings: returns `Some(cut + "…")` when `s` overflows
        /// `max_w_pt * scale + 0.5`, or `None` when `s` fits or requires complex Parley shaping
        /// (Arabic, Hebrew, Indic, Thai, Khmer, Kana, combining marks, VS, ZWJ, flags).
        fn elide(&mut self, ts: &mut TextSystem, s: &str, max_w_pt: f32, calls: &mut u32) -> Option<String> {
            if s.is_empty() {
                return None;
            }
            let (simple, has_lig) = classify_simple(s);
            if !simple {
                return None;
            }
            let limit = max_w_pt.max(0.0) * self.scale + 0.5;
            self.elide_simple(ts, s, limit, has_lig, calls)
        }

        fn elide_simple(&mut self, ts: &mut TextSystem, s: &str, limit: f32, has_lig: bool, calls: &mut u32) -> Option<String> {
            let margin = if has_lig { LIG_MARGIN_PX } else { MARGIN_PX };
            let bytes = s.as_bytes();
            let mut w = 0.0f32;
            let mut prev: Option<char> = None;
            let mut best_head = 0usize;
            let mut best_w = self.ellipsis;
            let mut next_head: Option<usize> = None;
            let mut next_w = 0.0f32;
            let mut cut_inside_lig = false;
            let mut i = 0usize;
            while i < bytes.len() {
                if has_lig
                    && bytes[i] == b'f'
                    && let Some((kind, len, last_c)) = match_lig(bytes, i)
                {
                    let w_before = w;
                    if let Some(p) = prev {
                        w += self.pair_kern(ts, p, 'f', calls);
                    }
                    w += self.lig_width(ts, kind, calls);
                    if next_head.is_none() {
                        let cut_w = w + self.ell_kern(ts, last_c, calls) + self.ellipsis;
                        if cut_w <= limit {
                            best_head = i + len;
                            best_w = cut_w;
                        } else {
                            let w_f = w_before
                                + prev.map_or(0.0, |p| self.pair_kern(ts, p, 'f', calls))
                                + self.char_adv(ts, 'f', calls);
                            let cut_f = w_f + self.ell_kern(ts, 'f', calls) + self.ellipsis;
                            if cut_f <= limit {
                                best_head = i + 1;
                                best_w = cut_f;
                            }
                            next_head = Some(i + len);
                            next_w = cut_w;
                            cut_inside_lig = true;
                        }
                    }
                    prev = Some(last_c);
                    i += len;
                    continue;
                }
                let Some(c) = s[i..].chars().next() else { break };
                let end = i + c.len_utf8();
                if let Some(p) = prev {
                    w += self.pair_kern(ts, p, c, calls);
                }
                w += self.char_adv(ts, c, calls);
                prev = Some(c);
                i = end;
                if c.is_whitespace() {
                    continue;
                }
                if next_head.is_none() {
                    let cut_w = w + self.ell_kern(ts, c, calls) + self.ellipsis;
                    if cut_w <= limit {
                        best_head = end;
                        best_w = cut_w;
                    } else {
                        next_head = Some(end);
                        next_w = cut_w;
                    }
                }
            }
            if w <= limit - margin {
                return None;
            }
            if w <= limit + margin && self.measure_exact_px(ts, s, calls) <= limit {
                return None;
            }
            if !cut_inside_lig && best_w <= limit - margin && next_head.is_none_or(|_| next_w > limit + margin) {
                let mut out = String::with_capacity(best_head + ELLIPSIS.len());
                out.push_str(&s[..best_head]);
                out.push_str(ELLIPSIS);
                return Some(out);
            }
            let mut buf = String::with_capacity(s.len() + ELLIPSIS.len());
            let mut head = best_head;
            let nonblank_prev = |cur: usize| -> usize {
                let mut h = cur;
                if let Some((b, _)) = s[..h].char_indices().next_back() {
                    h = b;
                }
                while let Some((b, c)) = s[..h].char_indices().next_back() {
                    if c.is_whitespace() {
                        h = b;
                    } else {
                        break;
                    }
                }
                h
            };
            let nonblank_next = |cur: usize| -> Option<usize> {
                for (off, c) in s[cur..].char_indices() {
                    if !c.is_whitespace() {
                        return Some(cur + off + c.len_utf8());
                    }
                }
                None
            };
            if self.measure_cut_px(ts, s, head, &mut buf, calls) <= limit {
                while let Some(cand) = nonblank_next(head) {
                    if self.measure_cut_px(ts, s, cand, &mut buf, calls) <= limit {
                        head = cand;
                    } else {
                        break;
                    }
                }
            } else {
                while head > 0 {
                    head = nonblank_prev(head);
                    if self.measure_cut_px(ts, s, head, &mut buf, calls) <= limit {
                        break;
                    }
                }
            }
            buf.clear();
            buf.push_str(&s[..head]);
            buf.push_str(ELLIPSIS);
            Some(buf)
        }

    }

    #[inline]
    fn match_lig(bytes: &[u8], i: usize) -> Option<(usize, usize, char)> {
        let rest = bytes.get(i + 1..)?;
        match rest {
            [b'f', b'i', ..] => Some((LIG_FFI, 3, 'i')),
            [b'f', b'l', ..] => Some((LIG_FFL, 3, 'l')),
            [b'f', ..] => Some((LIG_FF, 2, 'f')),
            [b'i', ..] => Some((LIG_FI, 2, 'i')),
            [b'l', ..] => Some((LIG_FL, 2, 'l')),
            _ => None,
        }
    }

    struct RowElider {
        scale: f32,
        epoch: u64,
        ts: TextSystem,
        metrics: HashMap<StyleKey, CharMetrics>,
        meta_widths: HashMap<(StyleKey, String), f32>,
        /// Memoized final elided strings keyed by `(style, width_1_64_px, text)` so remounted
        /// virtual rows never reshape across any script.
        elide_memo: HashMap<(StyleKey, u32, String), Option<String>>,
        calls: u32,
    }

    impl RowElider {
        fn new(scale: f32, epoch: u64) -> Self {
            Self {
                scale,
                epoch,
                ts: TextSystem::new(&[], ("System Font, Inter", "ui-monospace, Inter")),
                metrics: HashMap::new(),
                meta_widths: HashMap::new(),
                elide_memo: HashMap::new(),
                calls: 0,
            }
        }

        fn maybe_evict(&mut self) {
            if self.calls >= 256 {
                self.ts.end_commit();
                self.calls = 0;
            }
        }
    }

    thread_local! {
        static ELIDER: RefCell<Option<RowElider>> = const { RefCell::new(None) };
    }

    fn with_elider<R>(scale: f32, f: impl FnOnce(&mut RowElider) -> R) -> R {
        let epoch = font_epoch();
        let scale = if scale > 0.0 && scale.is_finite() { scale } else { 1.0 };
        ELIDER.with_borrow_mut(|slot| {
            let valid = slot.as_ref().is_some_and(|e| e.scale.to_bits() == scale.to_bits() && e.epoch == epoch);
            if !valid {
                *slot = Some(RowElider::new(scale, epoch));
            }
            let e = slot.get_or_insert_with(|| RowElider::new(scale, epoch));
            let res = f(e);
            e.maybe_evict();
            res
        })
    }

    /// Exact laid-out width in points of single-line text `s` at `(style, scale)`, matching
    /// Rune's `text_width(layout.full_width()) / scale`.
    pub(super) fn line_width(s: &str, style: TextStyle, scale: f32) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        with_elider(scale, |e| {
            let key = style_key(style);
            let scale = e.scale;
            let RowElider { ts, metrics, calls, .. } = e;
            let m = metrics.entry(key).or_insert_with(|| CharMetrics::new(ts, style, scale));
            let px = match m.simple_width_px(ts, s, calls) {
                Some(w) => w,
                None => m.measure_exact_px(ts, s, calls),
            };
            text_width(px) / scale
        })
    }

    /// Cached exact width in points for short repeated strings (row dates/times).
    pub(super) fn meta_width(s: &str, style: TextStyle, scale: f32) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        with_elider(scale, |e| {
            let key = (style_key(style), s.to_owned());
            if let Some(&w) = e.meta_widths.get(&key) {
                return w;
            }
            e.calls += 1;
            let px = e.ts.layout_rich(s, &[], style, e.scale, None).full_width();
            let w = text_width(px) / e.scale;
            if e.meta_widths.len() >= 256 {
                e.meta_widths.clear();
            }
            e.meta_widths.insert(key, w);
            w
        })
    }

    /// Pre-elides `s` to fit `max_w_pt` points at `(style, scale)` with a trailing "…",
    /// memoized across remounts; returns `None` when `s` already fits.
    pub(super) fn pre_elide(s: &str, style: TextStyle, scale: f32, max_w_pt: f32) -> Option<String> {
        if s.is_empty() || max_w_pt <= 0.0 {
            return None;
        }
        with_elider(scale, |e| {
            let sk = style_key(style);
            let scale = e.scale;
            let width_q = (max_w_pt.max(0.0) * scale * 64.0).round() as u32;
            let memo_key = (sk, width_q, s.to_owned());
            if let Some(hit) = e.elide_memo.get(&memo_key) {
                return hit.clone();
            }
            let RowElider { ts, metrics, elide_memo, calls, .. } = e;
            let m = metrics.entry(sk).or_insert_with(|| CharMetrics::new(ts, style, scale));
            let res = m.elide(ts, s, max_w_pt, calls);
            if elide_memo.len() >= ELIDE_MEMO_CAP {
                elide_memo.clear();
            }
            elide_memo.insert(memo_key, res.clone());
            res
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn line_width(s: &str, style: TextStyle, scale: f32) -> f32 {
    native::line_width(s, style, scale)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn meta_width(s: &str, style: TextStyle, scale: f32) -> f32 {
    native::meta_width(s, style, scale)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn pre_elide(s: &str, style: TextStyle, scale: f32, max_w_pt: f32) -> Option<String> {
    native::pre_elide(s, style, scale, max_w_pt)
}

#[cfg(target_arch = "wasm32")]
pub(super) fn line_width(_s: &str, _style: TextStyle, _scale: f32) -> f32 {
    0.0
}

#[cfg(target_arch = "wasm32")]
pub(super) fn meta_width(_s: &str, _style: TextStyle, _scale: f32) -> f32 {
    0.0
}

#[cfg(target_arch = "wasm32")]
pub(super) fn pre_elide(_s: &str, _style: TextStyle, _scale: f32, _max_w_pt: f32) -> Option<String> {
    None
}
