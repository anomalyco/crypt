//! Quick Look, a debug build's test run: INBOX_TEST_QUICKLOOK=a,b,c (local paths) shows the
//! system's panel over those files once the mail is ready, steps it with its own keys and logs
//! what AppKit has after each step (`inbox: quick look …`), so a Mac whose screen can't be
//! watched still shows the panel's item, frame, data source and that nothing is left behind.
//! The reader calls `inbox_mac::quick_look` itself; this file only tests it.

use std::time::Duration;

use rune::time::Instant;

use rune::Tx;

use crate::app::App;

/// The row the test zooms from: a file row in the reader (window points from the top left).
const FROM: [f32; 4] = [732.0, 416.0, 600.0, 45.0];

pub(super) fn test(s: &mut App, tx: &mut Tx) {
    if !cfg!(debug_assertions) || s.native.headless || !s.mail.ready() {
        return;
    }
    let Some(files) = inbox_api::lab_var!("INBOX_TEST_QUICKLOOK").ok().filter(|v| !v.is_empty()) else { return };
    let files: Vec<std::path::PathBuf> = files.split(',').map(std::path::PathBuf::from).collect();
    let (step, at) = *s.native.quick_look_test.get_or_insert((0, Instant::now() + Duration::from_secs(3)));
    if Instant::now() < at {
        tx.wake_after(at - Instant::now());
        return;
    }
    let said = |what: &str| eprintln!("inbox: quick look {what}: {}", inbox_mac::quick_look_report());
    match step {
        0 => {
            let shown = inbox_mac::quick_look(&files, 1, Some(FROM)) == inbox_mac::QuickLook::Shown;
            eprintln!("inbox: quick look asked for {} files at 2 (shown={shown})", files.len());
        }
        1 => said("after showing the second"),
        2 => {
            inbox_mac::quick_look_key_for_test("right");
            said("after Right");
        }
        3 => {
            inbox_mac::quick_look_key_for_test("left");
            inbox_mac::quick_look_key_for_test("left");
            said("after Left twice");
        }
        4 => {
            inbox_mac::quick_look_key_for_test("space");
            said("after Space");
        }
        5 => {
            let _shown = inbox_mac::quick_look(&files, 0, None);
            said("shown again at the first, no zoom");
        }
        6 => {
            let _shown = inbox_mac::quick_look(&files[..1], 0, Some(FROM));
            said("the list changed while up (one file)");
        }
        7 => {
            inbox_mac::quick_look_key_for_test("escape");
            said("after Escape");
        }
        8 => {
            let _first = inbox_mac::quick_look(&files, 2, Some(FROM));
            let _second = inbox_mac::quick_look(&files, 2, Some(FROM));
            said("the same file asked twice (Space on its row twice)");
        }
        9 => said("1.5 s later"),
        10 => {
            inbox_mac::quick_look_close();
            said("after quick_look_close");
        }
        11 => said("1.5 s later"),
        12 => said("3 s later"),
        _ => {
            if step == 13 {
                eprintln!("inbox: quick look done; shown={}", inbox_mac::quick_look_shown());
                s.native.quick_look_test = Some((14, Instant::now()));
            }
            return;
        }
    }
    s.native.quick_look_test = Some((step + 1, Instant::now() + Duration::from_millis(1500)));
    tx.wake_after(Duration::from_millis(1500));
}
