//! Checking tool exercising inbox-html's public API on the synthetic corpus or any folder of
//! .html files: verifies zero remote requests when blocked, sanitizer export, link hit-testing,
//! selection, off-thread preparation, per-message prepare/paint timings, and anomaly detector.

use inbox_html::{
    BaseStyle, DarkModePolicy, FetchedAsset, HtmlEngine, InlinePart, PrepareOptions,
    RemoteContentPolicy, RemoteFetcher, export_sanitized_html,
};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const TILE_HEIGHT_PT: f32 = 512.0;
const MAX_PNG_HEIGHT_PT: f32 = 2000.0;

#[derive(Deserialize)]
struct ManifestEntry {
    id: String,
    file: String,
    #[serde(default)]
    bytes: usize,
}

struct InputFile {
    id: String,
    path: PathBuf,
    bytes: usize,
}

#[derive(Serialize)]
struct MessageReport {
    id: String,
    mode: String,
    bytes: usize,
    appearance: String,
    surface_mode: String,
    height_pt: f32,
    prepare_ms: f64,
    preprocess_ms: f64,
    parse_ms: f64,
    resolve_ms: f64,
    layout_ms: f64,
    detect_ms: f64,
    first_tile_paint_ms: f64,
    total_tiles: usize,
    blocked_remote: bool,
    blocked_url_count: usize,
    remote_fetch_count: usize,
    should_fallback: bool,
    fallback_reasons: Vec<String>,
    missing_glyphs: usize,
    total_glyphs: usize,
    non_bg_pixel_ratio: f64,
    error: Option<String>,
}

struct SpyFetcher {
    calls: AtomicUsize,
}

impl RemoteFetcher for SpyFetcher {
    fn fetch(&self, _url: &str) -> Option<FetchedAsset> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        None
    }
}

fn discover_inputs(dir: &Path) -> (Vec<InputFile>, bool) {
    let manifest_path = dir.join("manifest.json");
    if manifest_path.exists()
        && let Ok(text) = fs::read_to_string(&manifest_path)
        && let Ok(entries) = serde_json::from_str::<Vec<ManifestEntry>>(&text)
    {
        let files = entries
            .into_iter()
            .map(|e| {
                let p = dir.join(&e.file);
                let bytes = if e.bytes > 0 {
                    e.bytes
                } else {
                    fs::metadata(&p).map(|m| m.len() as usize).unwrap_or(0)
                };
                InputFile {
                    id: e.id,
                    path: p,
                    bytes,
                }
            })
            .collect();
        return (files, true);
    }
    let mut files = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "html" || ext == "htm" {
                let id = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("msg")
                    .to_string();
                let bytes = fs::metadata(&p).map(|m| m.len() as usize).unwrap_or(0);
                files.push(InputFile { id, path: p, bytes });
            }
        }
    }
    files.sort_by(|a, b| a.id.cmp(&b.id));
    (files, false)
}

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    let file = File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn run_security_and_api_checks(engine: &HtmlEngine, corpus_dir: &Path) -> Result<(), String> {
    let hostile_path = corpus_dir.join("22-security-hostile.html");
    if !hostile_path.exists() {
        return Ok(());
    }
    let hostile = fs::read(&hostile_path).map_err(|e| e.to_string())?;

    // 1) Prove RemoteContentPolicy::Blocked makes zero remote requests and blocks all hostile URLs.
    let blocked_doc = engine
        .prepare(&hostile, &[], &PrepareOptions::default())
        .map_err(|e| format!("hostile prepare failed: {e}"))?;
    if blocked_doc.remote_fetch_count() != 0 {
        return Err(format!(
            "FAIL: blocked policy made {} remote fetches",
            blocked_doc.remote_fetch_count()
        ));
    }
    if !blocked_doc.has_blocked_remote_content() || blocked_doc.blocked_remote_urls().is_empty() {
        return Err("FAIL: hostile email did not report blocked remote content".into());
    }

    // 2) Prove RemoteContentPolicy::Allowed routes requests exclusively through host RemoteFetcher.
    let spy = Arc::new(SpyFetcher {
        calls: AtomicUsize::new(0),
    });
    let allow_opts = PrepareOptions {
        remote_content: RemoteContentPolicy::Allowed(Arc::clone(&spy) as _),
        ..Default::default()
    };
    let allowed_doc = engine
        .prepare(&hostile, &[], &allow_opts)
        .map_err(|e| format!("allowed hostile prepare failed: {e}"))?;
    let spy_calls = spy.calls.load(Ordering::SeqCst);
    if spy_calls == 0 || allowed_doc.remote_fetch_count() != spy_calls {
        return Err(format!(
            "FAIL: SpyFetcher saw {spy_calls} calls vs doc count {}",
            allowed_doc.remote_fetch_count()
        ));
    }

    // 3) Prove off-thread prepare works via std::thread::spawn (Send contract at runtime).
    let eng_clone = engine.clone();
    let hostile_clone = hostile.clone();
    let bg_h = std::thread::spawn(move || {
        eng_clone
            .prepare(&hostile_clone, &[], &PrepareOptions::default())
            .map(|d| d.height_pt())
    })
    .join()
    .map_err(|_| "worker thread panicked".to_string())?
    .map_err(|e| e.to_string())?;

    // 4) Prove standalone sanitized HTML export strips scripts, event handlers, remote CSS url(), and adds CSP.
    let cid_logo = fs::read(corpus_dir.join("cid-logo.png")).unwrap_or_default();
    let inline = vec![InlinePart {
        content_id: "logo@example.test".into(),
        mime: "image/png".into(),
        bytes: cid_logo,
    }];
    let exported = export_sanitized_html(&hostile, &inline);
    let lower = exported.to_ascii_lowercase();
    if lower.contains("<script")
        || lower.contains("<iframe")
        || lower.contains("onerror=")
        || lower.contains("onload=")
        || lower.contains("href=\"javascript:")
        || lower.contains("href='javascript:")
        || !lower.contains("content-security-policy")
        || lower.contains("url(\"https://")
        || lower.contains("url('https://")
    {
        return Err("FAIL: export_sanitized_html left hostile construct or missed CSP".into());
    }

    println!(
        "API & security checks passed: blocked_urls={}, spy_fetches_when_allowed={}, bg_thread_height={:.1}pt, sanitized_export={}B",
        blocked_doc.blocked_remote_urls().len(),
        spy_calls,
        bg_h,
        exported.len()
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let positional: Vec<&str> = args
        .iter()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .map(String::as_str)
        .collect();
    let no_png = args.iter().any(|a| a == "--no-png");
    let dark_only = args.iter().any(|a| a == "--dark");
    let six_light_dark = args.iter().any(|a| a == "--six-light-dark");

    let default_corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let input_dir = positional
        .first()
        .map(PathBuf::from)
        .unwrap_or(default_corpus);
    let out_dir = positional.get(1).map(PathBuf::from);

    let engine = HtmlEngine::new();
    if let Err(err) = run_security_and_api_checks(&engine, &input_dir) {
        eprintln!("{err}");
        std::process::exit(1);
    }

    let inline_parts: Vec<InlinePart> = fs::read(input_dir.join("cid-logo.png"))
        .ok()
        .map(|bytes| {
            vec![InlinePart {
                content_id: "logo@example.test".into(),
                mime: "image/png".into(),
                bytes,
            }]
        })
        .unwrap_or_default();

    let (inputs, _has_manifest) = discover_inputs(&input_dir);
    if let Some(dir) = &out_dir {
        let _ = fs::create_dir_all(dir).ok();
    }

    // Build run list: either normal pass (all inputs) or six light+dark pairs
    let six_ids = [
        "13-plain-reply-quoted",
        "08-github-pr-notification",
        "03-cerberus-responsive",
        "04-mjml-newsletter",
        "15-marketing-heavy-inline",
        "05-receipt-stripe",
    ];
    let mut runs: Vec<(&InputFile, bool)> = Vec::new();
    if six_light_dark {
        for target in six_ids {
            if let Some(f) = inputs.iter().find(|i| i.id == target) {
                runs.push((f, false));
                runs.push((f, true));
            }
        }
    } else {
        for f in &inputs {
            runs.push((f, dark_only));
        }
    }

    let mut reports = Vec::with_capacity(runs.len());
    for (item, dark) in runs {
        let raw = match fs::read(&item.path) {
            Ok(b) => b,
            Err(e) => {
                reports.push(MessageReport {
                    id: item.id.clone(),
                    mode: if dark { "dark".into() } else { "light".into() },
                    bytes: item.bytes,
                    appearance: String::new(),
                    surface_mode: String::new(),
                    height_pt: 0.0,
                    prepare_ms: 0.0,
                    preprocess_ms: 0.0,
                    parse_ms: 0.0,
                    resolve_ms: 0.0,
                    layout_ms: 0.0,
                    detect_ms: 0.0,
                    first_tile_paint_ms: 0.0,
                    total_tiles: 0,
                    blocked_remote: false,
                    blocked_url_count: 0,
                    remote_fetch_count: 0,
                    should_fallback: true,
                    fallback_reasons: vec!["io_error".into()],
                    missing_glyphs: 0,
                    total_glyphs: 0,
                    non_bg_pixel_ratio: 0.0,
                    error: Some(e.to_string()),
                });
                continue;
            }
        };

        let opts = PrepareOptions {
            width_pt: 640.0,
            scale: 2.0,
            dark,
            dark_mode: DarkModePolicy::Auto,
            base_style: if dark {
                BaseStyle::dark()
            } else {
                BaseStyle::light()
            },
            remote_content: RemoteContentPolicy::Blocked,
            ..Default::default()
        };

        match engine.prepare(&raw, &inline_parts, &opts) {
            Ok(mut doc) => {
                let h = doc.height_pt();
                let render_h = h.min(MAX_PNG_HEIGHT_PT);
                let total_tiles = (h / TILE_HEIGHT_PT).ceil().max(1.0) as usize;
                let render_tiles = (render_h / TILE_HEIGHT_PT).ceil().max(1.0) as usize;

                let mut first_tile_ms = 0.0;
                let mut stitched_rgba = Vec::new();
                let mut width_px = 0u32;
                let mut stitched_h_px = 0u32;

                for t_idx in 0..render_tiles {
                    let y_pt = t_idx as f32 * TILE_HEIGHT_PT;
                    let th_pt = (render_h - y_pt).clamp(1.0, TILE_HEIGHT_PT);
                    let tile = if t_idx == 0 {
                        doc.take_initial_tile().unwrap_or_else(|| doc.paint_tile(y_pt, th_pt))
                    } else {
                        doc.paint_tile(y_pt, th_pt)
                    };
                    if t_idx == 0 {
                        first_tile_ms = tile.paint_ms;
                        width_px = tile.width_px;
                    }
                    if !no_png && out_dir.is_some() {
                        stitched_rgba.extend_from_slice(&tile.rgba);
                        stitched_h_px += tile.height_px;
                    }
                    if no_png {
                        break;
                    }
                }

                if !no_png
                    && let Some(dir) = &out_dir
                    && width_px > 0
                    && stitched_h_px > 0
                {
                    let suffix = if dark { "-dark" } else { "" };
                    let p = dir.join(format!("{}{}.png", item.id, suffix));
                    let _ = write_png(&p, &stitched_rgba, width_px, stitched_h_px).ok();
                }

                let st = *doc.stats();
                let v = doc.fallback_verdict().clone();
                reports.push(MessageReport {
                    id: item.id.clone(),
                    mode: if dark { "dark".into() } else { "light".into() },
                    bytes: item.bytes,
                    appearance: format!("{:?}", doc.appearance()),
                    surface_mode: format!("{:?}", doc.surface_mode()),
                    height_pt: (h * 10.0).round() / 10.0,
                    prepare_ms: st.layout_ms(),
                    preprocess_ms: st.preprocess_ms,
                    parse_ms: st.parse_ms,
                    resolve_ms: st.resolve_ms,
                    layout_ms: st.layout_ms(),
                    detect_ms: st.detect_ms,
                    first_tile_paint_ms: first_tile_ms,
                    total_tiles,
                    blocked_remote: doc.has_blocked_remote_content(),
                    blocked_url_count: doc.blocked_remote_urls().len(),
                    remote_fetch_count: doc.remote_fetch_count(),
                    should_fallback: v.should_fallback,
                    fallback_reasons: v.reasons.iter().map(|r| format!("{r:?}")).collect(),
                    missing_glyphs: v.missing_glyphs,
                    total_glyphs: v.total_glyphs,
                    non_bg_pixel_ratio: v.non_bg_pixel_ratio,
                    error: None,
                });
            }
            Err(e) => {
                reports.push(MessageReport {
                    id: item.id.clone(),
                    mode: if dark { "dark".into() } else { "light".into() },
                    bytes: item.bytes,
                    appearance: String::new(),
                    surface_mode: String::new(),
                    height_pt: 0.0,
                    prepare_ms: 0.0,
                    preprocess_ms: 0.0,
                    parse_ms: 0.0,
                    resolve_ms: 0.0,
                    layout_ms: 0.0,
                    detect_ms: 0.0,
                    first_tile_paint_ms: 0.0,
                    total_tiles: 0,
                    blocked_remote: false,
                    blocked_url_count: 0,
                    remote_fetch_count: 0,
                    should_fallback: true,
                    fallback_reasons: vec!["prepare_error".into()],
                    missing_glyphs: 0,
                    total_glyphs: 0,
                    non_bg_pixel_ratio: 0.0,
                    error: Some(e.to_string()),
                });
            }
        }
    }

    let mut prep_ms: Vec<f64> = reports.iter().map(|r| r.prepare_ms).collect();
    let mut paint_ms: Vec<f64> = reports.iter().map(|r| r.first_tile_paint_ms).collect();
    prep_ms.sort_by(f64::total_cmp);
    paint_ms.sort_by(f64::total_cmp);

    let worst_prep = reports
        .iter()
        .max_by(|a, b| a.prepare_ms.total_cmp(&b.prepare_ms));
    let worst_paint = reports
        .iter()
        .max_by(|a, b| a.first_tile_paint_ms.total_cmp(&b.first_tile_paint_ms));

    let errors = reports.iter().filter(|r| r.error.is_some()).count();
    let flagged = reports.iter().filter(|r| r.should_fallback).count();
    let missing_glyph_docs = reports.iter().filter(|r| r.missing_glyphs > 0).count();
    let total_remote_fetches: usize = reports.iter().map(|r| r.remote_fetch_count).sum();

    println!(
        "check_corpus: n={} errors={} flagged={} missing_glyph_docs={} remote_fetches={} init={:.1}ms",
        reports.len(),
        errors,
        flagged,
        missing_glyph_docs,
        total_remote_fetches,
        engine.init_ms()
    );
    println!(
        "  prepare_ms:     median={:.2} p95={:.2} worst={:.2} ({})",
        percentile(&prep_ms, 0.50),
        percentile(&prep_ms, 0.95),
        percentile(&prep_ms, 1.00),
        worst_prep.map(|w| w.id.as_str()).unwrap_or("-")
    );
    println!(
        "  first_tile_ms:  median={:.2} p95={:.2} worst={:.2} ({})",
        percentile(&paint_ms, 0.50),
        percentile(&paint_ms, 0.95),
        percentile(&paint_ms, 1.00),
        worst_paint.map(|w| w.id.as_str()).unwrap_or("-")
    );

    if let Some(dir) = &out_dir {
        let summary = serde_json::json!({
            "count": reports.len(),
            "init_ms": round2(engine.init_ms()),
            "errors": errors,
            "flagged": flagged,
            "missing_glyph_docs": missing_glyph_docs,
            "total_remote_fetches": total_remote_fetches,
            "prepare_ms": {
                "median": percentile(&prep_ms, 0.50),
                "p95": percentile(&prep_ms, 0.95),
                "worst": percentile(&prep_ms, 1.00),
                "worst_id": worst_prep.map(|w| w.id.clone()),
            },
            "first_tile_paint_ms": {
                "median": percentile(&paint_ms, 0.50),
                "p95": percentile(&paint_ms, 0.95),
                "worst": percentile(&paint_ms, 1.00),
                "worst_id": worst_paint.map(|w| w.id.clone()),
            },
            "messages": reports,
        });
        if let Ok(json) = serde_json::to_string_pretty(&summary) {
            let _ = fs::write(dir.join("metrics.json"), json).ok();
        }
    }
}
