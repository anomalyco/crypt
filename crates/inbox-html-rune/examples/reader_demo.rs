//! Headless Rune reader demo showing inbox-html-rune inside a scrolling reader column with a
//! native header above, reply box below, and hovered-link status bar.
//!
//! Run headlessly with Rune's tooling flags (--snap, --scene, --theme, --script, --video, --trace).

use inbox_html::{
    BaseStyle, DarkModePolicy, HtmlEngine, InlinePart, PrepareOptions, RemoteContentPolicy,
};
use inbox_html_rune::{HtmlViewEvent, HtmlViewState, Paper, html_body_view};
use rune::{App, AppSpec, Color, Cx, El, ScrollSpec, TextStyle, col, el, row, text};
const READER_WIDTH: f32 = 640.0;

const CID_LOGO: &[u8] = include_bytes!("../../inbox-html/corpus/cid-logo.png");

fn srgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: rune::color::srgb_decode(r as f32 / 255.0),
        g: rune::color::srgb_decode(g as f32 / 255.0),
        b: rune::color::srgb_decode(b as f32 / 255.0),
        a: 1.0,
    }
}

fn srgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    srgb(r, g, b).alpha(a)
}

struct SceneInfo {
    html: &'static [u8],
    subject: &'static str,
    sender: &'static str,
    date: &'static str,
}

const SCENES_META: &[(&str, SceneInfo)] = &[
    (
        "plain-reply",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/13-plain-reply-quoted.html"),
            subject: "Re: Remote image defaults and per-sender allow",
            sender: "Dana Park <dana@example.test>",
            date: "Nov 25, 2026 · 4:18 PM",
        },
    ),
    (
        "unstyled-reply",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/30-repro-math-alnum-glyphs.html"),
            subject: "Re: [anomalyco/inbox] Review approved (#99)",
            sender: "reviewer-bot <bot@example.test>",
            date: "Nov 25, 2026 · 4:25 PM",
        },
    ),
    (
        "notification",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/08-github-pr-notification.html"),
            subject: "[anomalyco/inbox] Fix WAL reader paging (#418)",
            sender: "Morgan Chen <mchen@example.test>",
            date: "Nov 25, 2026 · 2:10 PM",
        },
    ),
    (
        "newsletter-dark",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/03-cerberus-responsive.html"),
            subject: "Cerberus Responsive Dispatch — Dark Mode Edition",
            sender: "Cerberus Editorial <news@example.test>",
            date: "Nov 25, 2026 · 9:00 AM",
        },
    ),
    (
        "newsletter-light",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/04-mjml-newsletter.html"),
            subject: "Meridian Weekly #142: Why Local-First Clients Win",
            sender: "Meridian Weekly <digest@example.test>",
            date: "Nov 25, 2026 · 8:30 AM",
        },
    ),
    (
        "dark-card",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/15-marketing-heavy-inline.html"),
            subject: "Annual Release 2026 — Ship Faster With Zero Cold Starts",
            sender: "CloudCraft <updates@example.test>",
            date: "Nov 25, 2026 · 7:45 AM",
        },
    ),
    (
        "receipt",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/05-receipt-stripe.html"),
            subject: "Your receipt from Northstar Cloud (#2841-9902)",
            sender: "Northstar Billing <billing@example.test>",
            date: "Nov 25, 2026 · 6:12 AM",
        },
    ),
    (
        "long-digest",
        SceneInfo {
            html: include_bytes!("../../inbox-html/corpus/20-long-digest.html"),
            subject: "Mega Weekly Engineering Digest #512 (42 Articles)",
            sender: "Systems Digest <digest@example.test>",
            date: "Nov 25, 2026 · 5:00 AM",
        },
    ),
];

struct DemoApp {
    engine: HtmlEngine,
    scene_id: &'static str,
    raw_html: Vec<u8>,
    inline_parts: Vec<InlinePart>,
    prepared_dark: Option<bool>,
    html_view: HtmlViewState,
    hovered_url: Option<String>,
    last_clicked_url: Option<String>,
}

fn cli_theme_and_scale() -> (bool, f32) {
    let args: Vec<String> = std::env::args().collect();
    let dark = args
        .windows(2)
        .find(|w| w[0] == "--theme")
        .is_some_and(|w| w[1] == "dark");
    let scale: f32 = args
        .windows(2)
        .find(|w| w[0] == "--scale")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(2.0);
    (dark, scale)
}

impl DemoApp {
    fn new(scene_id: &'static str) -> Self {
        let engine = HtmlEngine::new();
        let inline_parts = vec![InlinePart {
            content_id: "logo@example.test".into(),
            mime: "image/png".into(),
            bytes: CID_LOGO.to_vec(),
        }];
        let meta = SCENES_META
            .iter()
            .find(|(id, _)| *id == scene_id)
            .map(|(_, m)| m)
            .unwrap_or(&SCENES_META[0].1);
        let (dark, scale) = cli_theme_and_scale();
        let opts = PrepareOptions {
            width_pt: READER_WIDTH,
            scale,
            dark,
            dark_mode: DarkModePolicy::Auto,
            base_style: if dark { BaseStyle::dark() } else { BaseStyle::light() },
            remote_content: RemoteContentPolicy::Blocked,
            ..Default::default()
        };
        let doc = engine
            .prepare(meta.html, &inline_parts, &opts)
            .unwrap_or_else(|_| {
                engine
                    .prepare(b"<p>Empty</p>", &[], &PrepareOptions::default())
                    .unwrap_or_else(|e| panic!("fallback prepare failed: {e}"))
            });
        Self {
            engine,
            scene_id,
            raw_html: meta.html.to_vec(),
            inline_parts,
            prepared_dark: Some(dark),
            html_view: HtmlViewState::new(doc),
            hovered_url: None,
            last_clicked_url: None,
        }
    }

    fn meta(&self) -> &'static SceneInfo {
        SCENES_META
            .iter()
            .find(|(id, _)| *id == self.scene_id)
            .map(|(_, m)| m)
            .unwrap_or(&SCENES_META[0].1)
    }

    fn load_scene(&mut self, scene_id: &'static str) {
        self.scene_id = scene_id;
        self.raw_html = self.meta().html.to_vec();
        self.prepared_dark = None;
        self.hovered_url = None;
        self.last_clicked_url = None;
        let (dark, scale) = cli_theme_and_scale();
        self.ensure_prepared(dark, scale);
    }

    fn ensure_prepared(&mut self, dark: bool, scale: f32) {
        if self.prepared_dark == Some(dark) {
            return;
        }
        let opts = PrepareOptions {
            width_pt: READER_WIDTH,
            scale,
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
        if let Ok(doc) = self.engine.prepare(&self.raw_html, &self.inline_parts, &opts) {
            self.html_view.set_document(doc);
            self.prepared_dark = Some(dark);
        }
    }
}

fn view(s: &DemoApp, cx: &mut Cx<DemoApp>) -> El {
    let dark = cx.system_dark();
    let scale = cx.env().scale.max(1.0);
    let page_bg = if dark { srgb(0x17, 0x18, 0x1c) } else { srgb(0xfc, 0xfc, 0xfa) };
    let text_ink = if dark { srgb(0xed, 0xee, 0xf2) } else { srgb(0x19, 0x1b, 0x20) };
    let muted_ink = if dark { srgb(0x9a, 0xa0, 0xae) } else { srgb(0x64, 0x6b, 0x78) };
    let rule = if dark { srgba(0xff, 0xff, 0xff, 0.11) } else { srgba(0x00, 0x00, 0x00, 0.08) };
    let pill_bg = if dark { srgb(0x23, 0x26, 0x2f) } else { srgb(0xf1, 0xf3, 0xf7) };

    let meta = s.meta();
    let header = col()
        .key("header")
        .w(READER_WIDTH)
        .gap(6.0)
        .pb(16.0)
        .child(
            text(meta.subject)
                .font(TextStyle::new(22.0, 650.0).lh(29.0))
                .color(text_ink)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    text(meta.sender)
                        .font(TextStyle::new(13.5, 500.0).lh(19.0))
                        .color(muted_ink)
                        .grow(1.0),
                )
                .child(
                    text(meta.date)
                        .font(TextStyle::new(12.5, 400.0).lh(19.0))
                        .color(muted_ink),
                ),
        )
        .child(el().w_full().h(1.0).mt(8.0).fill(rule));

    let mut column = col()
        .key("reader-col")
        .w(READER_WIDTH + 24.0)
        .pt(24.0)
        .pb(64.0)
        .gap(16.0)
        .child(header);

    let hv = &s.html_view;
    if hv.has_blocked_remote_content() {
        let banner = row()
            .key("blocked-banner")
            .w(READER_WIDTH)
            .px(12.0)
            .py(8.0)
            .radius(8.0)
            .fill(pill_bg)
            .border(1.0, rule)
            .child(
                text(format!(
                    "Remote content blocked ({} items) — Load images",
                    hv.blocked_remote_url_count()
                ))
                .font(TextStyle::new(12.5, 500.0).lh(18.0))
                .color(muted_ink),
            );
        column = column.child(banner);
    }

    let body_el = html_body_view::<DemoApp>(
        "html-body",
        hv,
        scale,
        Some(Paper::card(dark)),
        std::rc::Rc::new(|app: &DemoApp| Some(&app.html_view)),
        std::rc::Rc::new(|app: &mut DemoApp| Some(&mut app.html_view)),
        |app, ev, _tx| match ev {
            HtmlViewEvent::HoverLink(url) => app.hovered_url = url,
            HtmlViewEvent::OpenLink(url) => app.last_clicked_url = Some(url),
            HtmlViewEvent::CopiedText(_) | HtmlViewEvent::Menu(_) => {}
        },
    );
    column = column.child(body_el);

    let reply_stub = row()
        .key("reply-box")
        .w(READER_WIDTH)
        .h(44.0)
        .px(14.0)
        .center_y()
        .radius(10.0)
        .border(1.0, rule)
        .child(
            text("Reply to sender...")
                .font(TextStyle::new(14.0, 400.0).lh(20.0))
                .color(muted_ink),
        );
    column = column.child(reply_stub);

    let scroll = col()
        .key("reader-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(column);

    let status_text = if let Some(url) = &s.hovered_url {
        format!("Link: {url}")
    } else if let Some(url) = &s.last_clicked_url {
        format!("Clicked: {url}")
    } else {
        format!(
            "Scene: {} · {:.0} pt · {}/{} tiles cached ({:.1} MiB) · {} paints",
            s.scene_id,
            s.html_view.height_pt(),
            s.html_view.cached_tile_count(),
            s.html_view.tile_count(),
            s.html_view.cached_tile_bytes() as f64 / 1_048_576.0,
            s.html_view.total_tile_paints()
        )
    };

    let status_bar = row()
        .key("status-bar")
        .w_full()
        .h(28.0)
        .px(16.0)
        .center_y()
        .fill(pill_bg)
        .border(1.0, rule)
        .child(
            text(status_text)
                .font(TextStyle::new(11.5, 500.0).lh(16.0))
                .color(if s.hovered_url.is_some() {
                    srgb(0x3b, 0x5b, 0xd9)
                } else {
                    muted_ink
                })
                .truncate(),
        );

    col()
        .key("root")
        .w_full()
        .h_full()
        .fill(page_bg)
        .child(scroll)
        .child(status_bar)
}

type SceneFn = fn(&mut DemoApp);
const SCENES: &[(&str, SceneFn)] = &[
    ("plain-reply", |s| s.load_scene("plain-reply")),
    ("unstyled-reply", |s| s.load_scene("unstyled-reply")),
    ("notification", |s| s.load_scene("notification")),
    ("newsletter-dark", |s| s.load_scene("newsletter-dark")),
    ("newsletter-light", |s| s.load_scene("newsletter-light")),
    ("dark-card", |s| s.load_scene("dark-card")),
    ("receipt", |s| s.load_scene("receipt")),
    ("long-digest", |s| s.load_scene("long-digest")),
];

fn main() {
    let scenes = SCENES;

    // Pre-detect --theme dark and --scale from argv so scene setup prepares at exact appearance/scale
    // before the very first headless --snap frame (poll runs after frame 0 in single-frame --snap).
    let args: Vec<String> = std::env::args().collect();
    let dark_arg = args
        .windows(2)
        .find(|w| w[0] == "--theme")
        .is_some_and(|w| w[1] == "dark");
    let scale_arg: f32 = args
        .windows(2)
        .find(|w| w[0] == "--scale")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(2.0);

    let spec = AppSpec {
        scenes,
        poll: Some(|s, _t, _tx| {
            let dark = std::env::args()
                .collect::<Vec<_>>()
                .windows(2)
                .find(|w| w[0] == "--theme")
                .is_some_and(|w| w[1] == "dark");
            let scale: f32 = std::env::args()
                .collect::<Vec<_>>()
                .windows(2)
                .find(|w| w[0] == "--scale")
                .and_then(|w| w[1].parse().ok())
                .unwrap_or(2.0);
            let before = s.prepared_dark;
            s.ensure_prepared(dark, scale);
            before != s.prepared_dark
        }),
        ..AppSpec::new(
            "Inbox HTML Demo",
            (760.0, 900.0),
            || {
                let mut app = DemoApp::new("newsletter-light");
                let args: Vec<String> = std::env::args().collect();
                let dark = args
                    .windows(2)
                    .find(|w| w[0] == "--theme")
                    .is_some_and(|w| w[1] == "dark");
                let scale: f32 = args
                    .windows(2)
                    .find(|w| w[0] == "--scale")
                    .and_then(|w| w[1].parse().ok())
                    .unwrap_or(2.0);
                if let Some(sc) = args.windows(2).find(|w| w[0] == "--scene").map(|w| w[1].as_str()) {
                    for &(name, _) in SCENES_META {
                        if name == sc {
                            app.load_scene(name);
                            break;
                        }
                    }
                }
                app.ensure_prepared(dark, scale);
                app
            },
            view,
        )
    };
    let _ = (dark_arg, scale_arg);
    App::new(spec).run();
}
