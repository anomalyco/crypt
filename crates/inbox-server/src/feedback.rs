//! Feedback's facts only this computer can tell (`inbox_api::feedback` words the message):
//! the system and its version, the chip, and the app's own log: the end of the profile's
//! service.log (the service's output, the engine's notes among it), and the first line of each
//! recent crash report. The desktop's Help › Send Feedback… and Report an Issue on GitHub…, and
//! the agents' feedback_draft and issue_url, all gather the facts here, so they say the same.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use inbox_api::feedback::{self, Facts, Prefill};
use inbox_core::settings::Theme;

/// How much of the end of service.log is read.
const TAIL: u64 = 256 * 1024;
/// Crash reports this recent are read, the newest few.
const CRASH_AGE: Duration = Duration::from_secs(14 * 24 * 3600);
const CRASH_FILES: usize = 5;

/// What the message and the issue say, for this profile: the app's version as the service and
/// the app give it ("0.1.0 (1933) · 5973776"), the theme in words, each account's kind and sync
/// (`feedback::accounts`), and the crash reports' folder where the caller knows it.
pub fn facts(profile: &Path, version: String, theme: String, accounts: Vec<(String, String)>, crashes: Option<PathBuf>) -> Facts {
    let crashes = crashes.or_else(crash_folder);
    Facts { version, system: system(), chip: chip(), theme, accounts: Some(accounts), log: log_lines(profile, crashes.as_deref()) }
}

/// The feedback message for this profile (`facts`, worded by `feedback::prefill`).
pub fn prefill(profile: &Path, version: String, theme: String, accounts: Vec<(String, String)>, crashes: Option<PathBuf>) -> Prefill {
    feedback::prefill(&facts(profile, version, theme, accounts, crashes))
}

/// What a crash's issue can say as the app closes: the version, system and chip, and the crash
/// reports (the one just written among them); no profile, theme or accounts.
pub fn crash_facts(version: String, crashes: Option<&Path>) -> Facts {
    let log = crashes.map(crash_lines).unwrap_or_default();
    Facts { version, system: system(), chip: chip(), log, ..Facts::default() }
}

/// "Slate, dark" from a theme's id and the appearance chosen ("system", "light", "dark").
pub fn theme_words(id: &str, appearance: &str) -> String {
    let name = Theme::from_id(id).map_or("Own theme", Theme::name);
    let mode = match appearance {
        "light" => "light",
        "dark" => "dark",
        _ => "follows the system",
    };
    format!("{name}, {mode}")
}

/// "macOS 26.1", "Windows 11 Pro 10.0.26100", "Ubuntu 24.04": asked once a run (a process on a
/// Mac), so opening the message again waits for nothing.
pub fn system() -> String {
    static SYSTEM: OnceLock<String> = OnceLock::new();
    SYSTEM
        .get_or_init(|| {
            #[cfg(target_os = "macos")]
            {
                let v = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).filter(|v| !v.is_empty());
                v.map_or_else(|| "macOS".to_owned(), |v| format!("macOS {v}"))
            }
            #[cfg(not(target_os = "macos"))]
            {
                let v = inbox_platform::os_version();
                if !v.trim().is_empty() {
                    v
                } else if cfg!(target_os = "windows") {
                    "Windows".to_owned()
                } else {
                    "Linux".to_owned()
                }
            }
        })
        .clone()
}

/// The processor by its name where the system says it, and its architecture: "Apple M2 Max
/// (aarch64)".
pub fn chip() -> String {
    static CHIP: OnceLock<String> = OnceLock::new();
    CHIP.get_or_init(|| {
        let arch = std::env::consts::ARCH;
        #[cfg(target_os = "macos")]
        let name = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "machdep.cpu.brand_string"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
        #[cfg(target_os = "windows")]
        let name = std::env::var("PROCESSOR_IDENTIFIER").ok();
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let name = std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| t.lines().find(|l| l.starts_with("model name")).and_then(|l| l.split_once(':')).map(|(_, v)| v.trim().to_owned()));
        match name.filter(|n| !n.is_empty()) {
            Some(n) => format!("{n} ({arch})"),
            None => arch.to_owned(),
        }
    })
    .clone()
}

/// Where a Mac's crash reports are (the app's crash.rs writes them there); elsewhere the app
/// says (its folder comes from Rune).
pub fn crash_folder() -> Option<PathBuf> {
    if cfg!(target_os = "macos") { std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Logs/Inbox")) } else { None }
}

/// The log's lines as written, oldest first: the end of service.log, this process's engine notes
/// where they don't go there already (an engine in the app itself: test profiles, headless runs),
/// then one line for each failure in the recent crash reports. Nothing is redacted here
/// (`feedback::log_summary` does).
pub fn log_lines(profile: &Path, crashes: Option<&Path>) -> Vec<String> {
    let mut lines = tail(&profile.join("service.log"));
    if !inbox_engine::mirrored() {
        lines.extend(inbox_engine::recent_log().into_iter().map(|l| format!("inbox-engine: {}: {}", l.what, l.detail)));
    }
    if let Some(folder) = crashes {
        lines.extend(crash_lines(folder));
    }
    lines
}

/// The last `TAIL` bytes of a file as lines, a line cut by the start left out.
fn tail(path: &Path) -> Vec<String> {
    let Ok(mut file) = std::fs::File::open(path) else { return Vec::new() };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(TAIL);
    if file.seek(SeekFrom::Start(from)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.take(TAIL).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if from > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    lines
}

/// "crash report 2026-11-30 10:10: panicked on thread main at src/x.rs:12" for each failure in
/// the newest reports of the last two weeks, oldest first. The panic's own message is left out.
fn crash_lines(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let now = SystemTime::now();
    let mut reports: Vec<(SystemTime, PathBuf, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let modified = e.metadata().ok()?.modified().ok()?;
            (name.starts_with("inbox-") && name.ends_with(".log") && now.duration_since(modified).is_ok_and(|age| age <= CRASH_AGE)).then(|| (modified, e.path(), name))
        })
        .collect();
    reports.sort();
    let skip = reports.len().saturating_sub(CRASH_FILES);
    let mut out = Vec::new();
    for (_, path, name) in reports.into_iter().skip(skip) {
        // inbox-2026-11-30-101010-1234.log: its date and minute.
        let stamp = name.get(6..23).filter(|s| s.len() == 17).map(|s| format!("{} {}:{}", &s[..10], &s[11..13], &s[13..15])).unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for line in text.lines() {
            let Some(on) = line.find("on thread ") else { continue };
            let lead = if line.contains("caught") { "caught a panic" } else { "panicked" };
            let rest = &line[on..];
            // "on thread main at file.rs:12:" or "…:12, the app went on:" or "…:12: what".
            let place_end = rest.find(" at ").map_or(rest.len(), |at| {
                let place = &rest[at + 4..];
                let cut = place.find(", ").or_else(|| place.find(": ")).unwrap_or(place.len());
                at + 4 + place[..cut].trim_end_matches(':').len()
            });
            out.push(format!("crash report {stamp}: {lead} {}", &rest[..place_end]));
        }
    }
    out
}
