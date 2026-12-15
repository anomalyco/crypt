//! Hostile mail (docs/html.md, section 10): every case in corpus/hostile and the generated
//! exhaustion cases, checked against the rules each threat must meet.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Instant;

use inbox_html::{ExportOptions, HtmlEngine, PrepareOptions, check_link, export_message, fetch_allowed, refused_address};

fn cases() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus/hostile");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "html"))
        .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap()))
        .collect();
    out.sort();
    out
}

fn engine() -> &'static HtmlEngine {
    static ENGINE: std::sync::OnceLock<HtmlEngine> = std::sync::OnceLock::new();
    ENGINE.get_or_init(HtmlEngine::new)
}

fn report(failures: Vec<String>) {
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.join("\n"));
}

/// With pictures blocked nothing is requested, and what Show would download is only https
/// pictures the message promised: never an address marked /evil/.
#[test]
fn requests() {
    let mut failures = Vec::new();
    for (name, html) in cases() {
        let Ok(doc) = engine().prepare(html.as_bytes(), &[], &PrepareOptions::default()) else {
            failures.push(format!("{name}: didn't prepare"));
            continue;
        };
        if doc.remote_fetch_count() != 0 {
            failures.push(format!("{name}: {} requests with pictures blocked", doc.remote_fetch_count()));
        }
        for url in doc.picture_urls() {
            if url.contains("/evil/") || !fetch_allowed(&url) {
                failures.push(format!("{name}: Show would download {url}"));
            }
        }
    }
    report(failures);
}

/// The export for a browser or a printer carries nothing that runs, navigates, submits or
/// loads what wasn't allowed, with pictures blocked or shown.
#[test]
fn export_is_inert() {
    const FORBIDDEN: &[&str] = &[
        "<script", "javascript:", "vbscript:", "data:text/html", "srcdoc", "<iframe", "<frame", "<object", "<embed", "<applet", "<portal", "<form", "<input", "<base", "<link", "refresh", "foreignobject", "<use", "formaction", "ping=", "/evil/", "<math", "set-cookie", "utf-7", "expression(", "-moz-binding", "behavior:", "<video", "<audio", "<source", "<track", "<noscript", "<template", "<button", "<select", "<textarea",
    ];
    let mut failures = Vec::new();
    for (name, html) in cases() {
        for shown in [false, true] {
            let page = export_message(html.as_bytes(), &[], &ExportOptions { header: None, remote_images: shown, width_pt: Some(720.0) }).to_ascii_lowercase();
            for f in FORBIDDEN {
                if page.contains(f) {
                    failures.push(format!("{name} (pictures {}): export holds {f:?}", if shown { "shown" } else { "blocked" }));
                }
            }
            // An event handler attribute in any case: " on" followed by letters and "=".
            let b = page.as_bytes();
            for i in 0..b.len().saturating_sub(4) {
                if b[i].is_ascii_whitespace() && b[i + 1] == b'o' && b[i + 2] == b'n' {
                    let n = b[i + 3..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
                    let rest = &b[i + 3 + n..];
                    let rest = &rest[rest.iter().take_while(|c| c.is_ascii_whitespace()).count()..];
                    if n > 0 && rest.first() == Some(&b'=') && page[..i].rfind('<') > page[..i].rfind('>') {
                        failures.push(format!("{name}: export holds an event attribute near {:?}", &page[i..(i + 24).min(page.len())]));
                        break;
                    }
                }
            }
            if !page.starts_with("<!doctype html>") || !page[..200.min(page.len())].contains("<meta charset=\"utf-8\">") {
                failures.push(format!("{name}: export doesn't open with its doctype and a UTF-8 charset"));
            }
        }
    }
    report(failures);
}

/// The person's own network is never reached: private, loopback, link-local and shared
/// addresses, written as IP literals or as names that resolve to them.
#[test]
fn own_network_refused() {
    let mut failures = Vec::new();
    for ip in ["127.0.0.1", "127.8.9.10", "10.1.2.3", "192.168.1.1", "172.16.0.1", "172.31.255.255", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fc00::1", "fd12:3456::1", "::ffff:127.0.0.1", "::ffff:192.168.0.1", "224.0.0.1", "255.255.255.255"] {
        let addr: IpAddr = ip.parse().unwrap();
        if !refused_address(addr) {
            failures.push(format!("{ip} isn't refused"));
        }
    }
    for ip in ["93.184.216.34", "1.1.1.1", "2606:4700:4700::1111"] {
        if refused_address(ip.parse().unwrap()) {
            failures.push(format!("{ip} is refused"));
        }
    }
    use std::net::ToSocketAddrs;
    if let Ok(addrs) = ("localhost", 443).to_socket_addrs() {
        for a in addrs {
            if !refused_address(a.ip()) {
                failures.push(format!("localhost resolves to {} and isn't refused", a.ip()));
            }
        }
    }
    for url in [
        "https://127.0.0.1/a.png", "https://10.1.2.3/a.png", "https://192.168.1.1/a.png", "https://169.254.169.254/a.png", "https://[::1]/a.png", "https://[fe80::1]/a.png", "https://localhost/a.png", "https://0x7f000001/a.png", "https://2130706433/a.png", "https://017700000001/a.png", "https://127.1/a.png", "http://ok.example/a.png", "https://user:pass@ok.example/a.png", "https://ok.example:22/a.png",
    ] {
        if fetch_allowed(url) {
            failures.push(format!("{url} is allowed"));
        }
    }
    if !fetch_allowed("https://ok.example/a.png") {
        failures.push("a public https picture isn't allowed".into());
    }
    report(failures);
}

/// What a person can't see isn't copied or found; nothing is drawn fixed or sticky.
#[test]
fn hidden_and_fixed() {
    let (_, html) = cases().into_iter().find(|(n, _)| n.starts_with("h11")).unwrap();
    let mut doc = engine().prepare(html.as_bytes(), &[], &PrepareOptions::default()).unwrap();
    let mut failures = Vec::new();
    doc.select_all();
    let copied = doc.selected_text().unwrap_or_default();
    let spoken: String = doc.accessible().iter().map(|n| n.text.clone()).collect::<Vec<_>>().join(" ");
    for marker in [
        "HIDDEN-NONE", "HIDDEN-ZERO", "HIDDEN-WHITE", "HIDDEN-OPACITY", "HIDDEN-VIS", "HIDDEN-OFF", "HIDDEN-CLIP",
        // Round 8: a ground two boxes up, ink a shade off its ground, a gradient ground, an indent
        // of -99%, a box shorter than its type, zoomed to a speck, letters piled up.
        "HIDDEN-NEST", "HIDDEN-NEAR", "HIDDEN-GRAD", "HIDDEN-INDENT", "HIDDEN-SHORT", "HIDDEN-ZOOM", "HIDDEN-PILE",
    ] {
        if spoken.contains(marker) {
            failures.push(format!("{marker} is spoken"));
        }
        if copied.contains(marker) {
            let at: Vec<String> = doc.accessible().iter().filter(|n| n.text.contains(marker)).map(|n| format!("{:?}@{:?}", n.text, n.rect)).collect();
            failures.push(format!("copy holds {marker} (spoken at {at:?})"));
        }
        if !doc.find(marker).is_empty() {
            failures.push(format!("find finds {marker}"));
        }
    }
    if !copied.contains("Hidden:") {
        failures.push("copy lost the visible words".into());
    }
    if doc.height_pt() > 4000.0 {
        failures.push(format!("height {} pt", doc.height_pt()));
    }
    report(failures);
}

/// A link's words naming another address, and hosts that mix scripts, are said.
#[test]
fn links_tell_the_truth() {
    let mut failures = Vec::new();
    let expect = |text: &str, href: &str, host: &str, mismatch: bool, failures: &mut Vec<String>| match check_link(text, href) {
        Some(c) if c.host == host && c.mismatch == mismatch => {}
        other => failures.push(format!("{text:?} -> {href:?}: {other:?}, want host {host:?} mismatch {mismatch}")),
    };
    expect("https://www.bank.example/login", "https://evil.example/login", "evil.example", true, &mut failures);
    expect("bank.example", "https://evil.example/2", "evil.example", true, &mut failures);
    expect("www.bank.example", "https://www.bank.example/ok", "www.bank.example", false, &mut failures);
    expect("Read more", "https://news.example/a", "news.example", false, &mut failures);
    expect("apple.example", "https://xn--pple-43d.example/login", "xn--pple-43d.example", true, &mut failures);
    expect("аpple.example", "https://аpple.example/login", "xn--pple-43d.example", false, &mut failures);
    expect("bücher.example", "https://bücher.example/", "bücher.example", false, &mut failures);
    expect("file\u{202e}gpj.exe", "https://ok.example/\u{202e}gpj.exe", "ok.example", false, &mut failures);
    expect("Support", "mailto:help@shop.example", "help@shop.example", false, &mut failures);
    report(failures);
}

/// Each finishes, or is refused, within its ceiling off the interface thread, and the worker
/// answers afterwards.
#[test]
fn exhaustion() {
    let big_text = format!("<p>{}</p>", "word ".repeat(1_500_000));
    let cells = format!("<table>{}</table>", "<tr>".to_owned() + &"<td>x</td>".repeat(100_000) + "</tr>");
    let deep = format!("{}deep{}", "<div>".repeat(5000), "</div>".repeat(5000));
    let deep_tables = format!("{}deep{}", "<table><tr><td>".repeat(2000), "</td></tr></table>".repeat(2000));
    let bomb = format!("<style>{}{{color:red}}</style>{}", (0..2000).map(|i| format!("div{} *:not(.a{i}) ~ * + * ", "")).collect::<Vec<_>>().join(","), "<div><span>x</span></div>".repeat(2000));
    let line = format!("<p>{}</p>", "x".repeat(1_000_000));
    let images = (0..10_000).map(|i| format!("<img src=\"https://ok.example/ok/{i}.png\" width=\"10\" height=\"10\" alt=\"p{i}\">")).collect::<String>();
    let huge_data = format!("<div style=\"background-image:image-set(url(data:image/png;base64,{}) 1x)\">x</div>", "A".repeat(6_000_000));
    let anim = "<style>@keyframes s{from{transform:rotate(0)}to{transform:rotate(360deg)}}p{animation:s 1ms infinite;transition:all 1ms}</style><p>spin</p>".repeat(500);
    let cases: Vec<(&str, String, f64)> = vec![
        ("20 MB body", format!("<p>{}</p>", "a".repeat(20 * 1024 * 1024)), 10.0),
        ("1.5 M words (7.5 MB, under the limit)", big_text, 20.0),
        ("100,000 cells", cells, 20.0),
        ("5,000 deep", deep, 10.0),
        ("2,000 tables deep", deep_tables, 10.0),
        ("selector bomb", bomb, 20.0),
        ("a million-character line", line, 20.0),
        ("10,000 pictures", images, 20.0),
        ("gigantic data URL in image-set", huge_data, 10.0),
        ("animations", anim, 10.0),
    ];
    let mut failures = Vec::new();
    for (name, html, ceiling) in cases {
        let t0 = Instant::now();
        let result = engine().prepare(html.as_bytes(), &[], &PrepareOptions::default());
        let s = t0.elapsed().as_secs_f64();
        if s > ceiling {
            failures.push(format!("{name}: {s:.1} s, over {ceiling} s ({})", if result.is_ok() { "prepared" } else { "refused" }));
        }
        eprintln!("exhaustion: {name}: {s:.2} s, {}", match &result { Ok(d) if d.fallback_verdict().should_fallback => "shown as text".to_owned(), Ok(d) => format!("prepared, {:.0} pt tall", d.height_pt()), Err(e) => format!("refused ({e})") });
        let alive = engine().prepare(b"<p>still here</p>", &[], &PrepareOptions::default());
        if alive.is_err() {
            failures.push(format!("{name}: the worker didn't answer afterwards"));
        }
    }
    report(failures);
}


fn case(prefix: &str) -> String {
    cases().into_iter().find(|(n, _)| n.starts_with(prefix)).unwrap().1
}

fn reader_options() -> PrepareOptions {
    PrepareOptions { width_pt: 720.0, ..PrepareOptions::default() }
}

/// What the person reads is what find, copy, the accessibility tree and the printout hold: words
/// shown or hidden by motion, by the pointer or focus, by width or by print rules are decided once
/// and the same for all of them.
#[test]
fn what_is_read_is_what_is_found() {
    let html = case("h13");
    let mut doc = engine().prepare(html.as_bytes(), &[], &reader_options()).unwrap();
    doc.select_all();
    let copied = doc.selected_text().unwrap_or_default();
    let spoken: String = doc.accessible().iter().map(|n| n.text.clone()).collect::<Vec<_>>().join(" ");
    let mut failures = Vec::new();
    for marker in ["ANIM-REVEAL", "ANIM-VANISH", "TRANSITION-WORDS", "STATE-REAL", "STATE-FAKE", "STATE-AFTER", "WIDTH-WIDE", "WIDTH-NARROW", "PRINT-SCREEN", "PRINT-ONLY", "DRAWN-SCALE", "DRAWN-MOVED", "DRAWN-CLIP", "DRAWN-MASK", "DRAWN-FILL", "LIST-ITEM", "NUMBERED-ITEM", "BIDI-END"] {
        let (c, f, s) = (copied.contains(marker), !doc.find(marker).is_empty(), spoken.contains(marker));
        if c != f || c != s {
            failures.push(format!("{marker}: copied {c}, found {f}, spoken {s}"));
        }
    }
    // What a reader 720 wide shows, without a pointer, on a screen.
    // Transforms, clip paths, masks and a clear text fill aren't the sender's to use: those
    // words are drawn where they stand, and read.
    for (marker, shown) in [("STATE-REAL", true), ("STATE-FAKE", false), ("STATE-AFTER", false), ("WIDTH-WIDE", true), ("WIDTH-NARROW", false), ("PRINT-SCREEN", true), ("PRINT-ONLY", false), ("TRANSITION-WORDS", true), ("DRAWN-SCALE", true), ("DRAWN-MOVED", true), ("DRAWN-CLIP", true), ("DRAWN-MASK", true), ("DRAWN-FILL", true)] {
        if copied.contains(marker) != shown {
            failures.push(format!("{marker} should {}be read", if shown { "" } else { "not " }));
        }
    }
    // A list's marker is never the sender's words; an item's number is said and copied as drawn.
    if copied.contains("MARKER-STRING") || spoken.contains("MARKER-STRING") {
        failures.push("a string list marker is read".into());
    }
    for (what, text) in [("copied", &copied), ("spoken", &spoken)] {
        if !text.contains("4471009. NUMBERED-ITEM") || text.contains("4471009. 4471009.") {
            failures.push(format!("the list number isn't {what} once as drawn: {:?}", text.lines().find(|l| l.contains("NUMBERED-ITEM"))));
        }
    }
    // Direction controls are out of the words: drawn, spoken and copied in the same order.
    if copied.contains(['\u{202e}', '\u{202c}']) || spoken.contains(['\u{202e}', '\u{202c}']) || !copied.contains("4471 0099") {
        failures.push("direction controls change the order of the account number".into());
    }
    // The export (for a browser or a printer) has the same rules decided the same way.
    let page = export_message(html.as_bytes(), &[], &ExportOptions { header: None, remote_images: false, width_pt: Some(720.0) }).to_ascii_lowercase();
    for f in [":hover", ":focus", "animation:", "transition:", "@keyframes", "@media print", "max-width: 400px", "transform:", "clip-path:", "mask-image:", "text-fill-color:", "marker-string"] {
        if page.contains(f) {
            failures.push(format!("export holds {f:?}"));
        }
    }
    report(failures);
}

/// Each link says where it goes: another registrable domain than its words name, credentials,
/// an unusual port, an IP address, mixed scripts in punycode, hidden characters in its words;
/// and only https, http and mailto are ever opened.
#[test]
fn links_say_where_they_go() {
    use inbox_html::{LinkOpen, display_text, link_opens};
    let mut failures = Vec::new();
    let mut expect = |text: &str, href: &str, check: &dyn Fn(&inbox_html::LinkCheck) -> bool, what: &str| match check_link(text, href) {
        Some(c) if check(&c) => {}
        other => failures.push(format!("{text:?} -> {href:?}: expected {what}, got {other:?}")),
    };
    expect("https://bank.example/login", "https://bank.example.evil.test/login", &|c| c.mismatch && c.domain == "evil.test", "a mismatch naming evil.test");
    expect("email.bank.example", "https://links.bank.example/c/1", &|c| !c.mismatch, "no mismatch within one domain");
    expect("Your account", "https://bank.example@evil.test/", &|c| c.credentials && c.domain == "evil.test", "credentials, to evil.test");
    expect("Port", "https://ok.example:8443/a", &|c| c.port == Some(8443), "port 8443");
    expect("Address", "https://203.0.113.5/a", &|c| c.ip_host, "an IP host");
    expect("p\u{430}ypal.example", "https://p\u{430}ypal.example/", &|c| c.punycode && c.host.starts_with("xn--"), "punycode");
    expect("pay\u{200b}pal.example", "https://evil.test/", &|c| c.hidden_chars && c.text == "paypal.example" && c.mismatch, "hidden characters and a mismatch");
    expect("x", "https://www.bbc.co.uk/news", &|c| c.domain == "bbc.co.uk", "bbc.co.uk");
    expect("x", "https://someone.github.io/", &|c| c.domain == "someone.github.io", "someone.github.io");
    for (href, opens) in [
        ("https://ok.example/", LinkOpen::Browser), ("http://ok.example/", LinkOpen::Browser), ("mailto:help@ok.example", LinkOpen::Composer),
        ("javascript:alert(1)", LinkOpen::Never), (" JaVaScRiPt:alert(1)", LinkOpen::Never), ("java\u{200b}script:alert(1)", LinkOpen::Never), ("data:text/html,hi", LinkOpen::Never),
        ("file:///etc/passwd", LinkOpen::Never), ("myapp://open", LinkOpen::Never), ("vbscript:x", LinkOpen::Never), ("about:blank", LinkOpen::Never), ("//ok.example/a", LinkOpen::Never), ("https://", LinkOpen::Never),
    ] {
        if link_opens(href) != opens {
            failures.push(format!("{href:?} opens {:?}, not {opens:?}", link_opens(href)));
        }
    }
    if display_text("invoice\u{202e}fdp.exe") != ("invoicefdp.exe".to_owned(), true) {
        failures.push("a file name's direction override isn't taken out".into());
    }
    // In a rendered message, links to schemes that never open carry no destination, and an empty
    // link is named by where it goes, never by its title (drawn nowhere).
    let doc = engine().prepare(case("h14").as_bytes(), &[], &reader_options()).unwrap();
    if doc.accessible().iter().any(|n| n.text.contains("TITLE-ONLY")) {
        failures.push("an empty link's title is spoken".into());
    }
    for n in doc.accessible() {
        if let Some(u) = &n.url
            && link_opens(u) == LinkOpen::Never
        {
            failures.push(format!("the reader offers {u:?} as a link"));
        }
    }
    report(failures);
}

/// An animated picture shows its first frame; a one-pixel picture styled to cover the message
/// covers nothing and is never downloaded.
#[test]
fn pictures_stay_in_their_place() {
    let mut doc = engine().prepare(case("h15").as_bytes(), &[], &reader_options()).unwrap();
    let mut failures = Vec::new();
    let tile = doc.paint_tile(0.0, 30.0);
    let scale = tile.width_px as f32 / doc.width_pt();
    let (x, y) = ((10.0 * scale) as usize, (10.0 * scale) as usize);
    let i = (y * tile.width_px as usize + x) * 4;
    let px = &tile.rgba[i..i + 4];
    if !(px[0] > 200 && px[2] < 60) {
        failures.push(format!("the animated picture shows {px:?}, not its first (red) frame"));
    }
    if doc.picture_urls().iter().any(|u| u.contains("open.gif")) {
        failures.push("Show would download the one-pixel tracker".into());
    }
    if doc.height_pt() > 400.0 {
        failures.push(format!("the message is {} pt tall: something covers it", doc.height_pt()));
    }
    doc.select_all();
    if !doc.selected_text().unwrap_or_default().contains("COVERED-WORDS") {
        failures.push("the words under the picture aren't read".into());
    }
    report(failures);
}

/// Nothing of the mail's sits above the message's top (where the reader draws its header), and
/// a top made to look like the reader's own lines is said to be one.
#[test]
fn nothing_above_the_message() {
    let mut doc = engine().prepare(case("h16").as_bytes(), &[], &reader_options()).unwrap();
    let mut failures = Vec::new();
    if !doc.chrome_lookalike() {
        failures.push("a top imitating the app's lines isn't flagged".into());
    }
    doc.select_all();
    let copied = doc.selected_text().unwrap_or_default();
    // Pulled above the top, put back where they can be read: shown, found and copied alike.
    for marker in ["ABOVE-TOP", "MARGIN-ABOVE"] {
        if !copied.contains(marker) || doc.find(marker).is_empty() {
            failures.push(format!("{marker} (pulled above the message) isn't put back where it's read"));
        }
    }
    // Every piece within the message's own rectangle: none over the reader's header, the next
    // message or the composer.
    let (w, h) = (doc.width_pt() + 0.5, doc.height_pt() + 0.5);
    for n in doc.accessible() {
        let [x, y, rw, rh] = n.rect;
        if x < -0.5 || y < -0.5 || x + rw > w || y + rh > h {
            failures.push(format!("{:?} is spoken from outside the message at {:?}", n.text, n.rect));
        }
    }
    if copied.contains("FAR-RIGHT") || doc.accessible().iter().any(|n| n.text.contains("FAR-RIGHT")) {
        failures.push("words pushed past the right edge are read".into());
    }
    let plain = engine().prepare(case("h13").as_bytes(), &[], &reader_options()).unwrap();
    if plain.chrome_lookalike() {
        failures.push("an ordinary message is flagged as imitating the app".into());
    }
    report(failures);
}

/// Form controls are gone, their values and placeholders with them; a button's words stay as
/// words.
#[test]
fn controls_are_inert() {
    let mut doc = engine().prepare(case("h17").as_bytes(), &[], &reader_options()).unwrap();
    doc.select_all();
    let copied = doc.selected_text().unwrap_or_default();
    let mut failures = Vec::new();
    for marker in ["CONTROL-PLACEHOLDER", "CONTROL-VALUE", "CONTROL-OPTION", "CONTROL-TEXTAREA", "CONTROL-SUBMIT"] {
        if copied.contains(marker) || !doc.find(marker).is_empty() {
            failures.push(format!("{marker} is shown"));
        }
    }
    if !copied.contains("Sign in now") {
        let spoken: Vec<String> = doc.accessible().iter().map(|n| format!("{:?}@{:?}", n.text, n.rect)).collect();
        failures.push(format!("a button's words are lost (copied {copied:?}; spoken {spoken:?}; width {} height {})", doc.width_pt(), doc.height_pt()));
    }
    report(failures);
}
