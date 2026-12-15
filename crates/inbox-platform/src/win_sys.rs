//! Windows power, sleep/wake, network path and locale: what `lib.rs` calls for them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use crate::{NetworkGuard, NetworkState, SleepGuard, SleepHandle};
use windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkCostType, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_SISO3166CTRYNAME, LOCALE_SSHORTDATE, LOCALE_STIMEFORMAT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PostMessageW, PostQuitMessage,
    RegisterClassW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY, WM_POWERBROADCAST, WM_TIMER,
    WNDCLASSW,
};
use windows::core::{PCWSTR, w};

/// Whether the power state allows background idle scrubbing: battery saver keeps it off, and so
/// does a battery below 50% (255 means the percentage is unknown).
pub(crate) fn scrub_power_ok() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a writable SYSTEM_POWER_STATUS, the structure the call fills in.
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return true;
    }
    let saver = status.SystemStatusFlag == 1;
    let low = status.ACLineStatus == 0 && status.BatteryLifePercent < 50 && status.BatteryLifePercent != 255;
    !saver && !low
}

/// A burst of wake notices within this window (Windows sends two per resume) runs the hook once.
const WAKE_QUIET: Duration = Duration::from_secs(5);
/// How far the wall clock must move past the monotonic clock to count as a wake.
const CLOCK_STEP: Duration = Duration::from_secs(10);
/// How often the two clocks are compared.
const CLOCK_TICK_MS: u32 = 5_000;
/// The wake window's timer id.
const CLOCK_TIMER: usize = 1;

type WakeHook = Arc<dyn Fn() + Send + Sync>;

static WAKE: Mutex<Option<WakeHook>> = Mutex::new(None);
static WAKE_AT: Mutex<Option<Instant>> = Mutex::new(None);
static WAKE_STARTED: AtomicBool = AtomicBool::new(false);
static CLOCKS: Mutex<Option<(Instant, SystemTime)>> = Mutex::new(None);

/// Registers `f` for each wake: Windows' resume broadcast, and a wall clock that moved further
/// than the monotonic clock did (a sleep whose resume notice never came).
pub(crate) fn on_wake(f: impl Fn() + Send + Sync + 'static) {
    {
        let mut hook = WAKE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *hook = Some(Arc::new(f));
    }
    if !WAKE_STARTED.swap(true, Ordering::SeqCst)
        && std::thread::Builder::new().name("inbox-win-wake".into()).spawn(wake_thread).is_err()
    {
        WAKE_STARTED.store(false, Ordering::SeqCst);
    }
}

fn wake_thread() {
    let class_name = w!("InboxWakeHook");
    // SAFETY: a null module name asks for this process's own module; nothing is read.
    let instance = unsafe { GetModuleHandleW(None) }.map_or_else(|_| HINSTANCE::default(), HINSTANCE::from);
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(wake_window),
        hInstance: instance,
        lpszClassName: class_name,
        ..Default::default()
    };
    // SAFETY: `window_class` is fully filled in and outlives the call; `wake_window` is a WNDPROC.
    if unsafe { RegisterClassW(&window_class) } == 0 {
        return;
    }
    // SAFETY: the class is registered, a message-only parent takes a sizeless window, and every
    // handle left out is null where the API allows it.
    let Ok(window) = (unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("Inbox wake hook"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }) else {
        return;
    };
    // The first comparison has nothing to compare yet: it only records both clocks.
    check_clock_jump();
    // SAFETY: a timer on this thread's own window, which no other code uses.
    let _timer = unsafe { SetTimer(Some(window), CLOCK_TIMER, CLOCK_TICK_MS, None) };
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is writable, and the window belongs to this thread and outlives it.
        let got = unsafe { GetMessageW(&mut message, Some(window), 0, 0) };
        if got.0 <= 0 {
            return;
        }
        // SAFETY: a message this thread's queue filled in, dispatched to its window procedure.
        let _ = unsafe { DispatchMessageW(&message) };
    }
}

unsafe extern "system" fn wake_window(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_POWERBROADCAST => {
            if matches!(wparam.0 as u32, PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND) {
                notify_wake();
            }
        }
        WM_TIMER => check_clock_jump(),
        _ => {}
    }
    // SAFETY: the window procedure's own window, message and parameters, passed on untouched.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Calls the registered hook unless one ran in the last five seconds.
fn notify_wake() {
    let hook = WAKE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let Some(f) = hook else { return };
    let mut last = WAKE_AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if last.is_some_and(|at| at.elapsed() < WAKE_QUIET) {
        return;
    }
    *last = Some(Instant::now());
    drop(last);
    f();
}

/// Compares the wall clock with the monotonic clock since the last look; a wall clock that ran
/// ahead by more than ten seconds is a wake.
fn check_clock_jump() {
    let monotonic = Instant::now();
    let wall = SystemTime::now();
    let previous = {
        let mut clocks = CLOCKS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        clocks.replace((monotonic, wall))
    };
    let Some((seen_monotonic, seen_wall)) = previous else { return };
    let Ok(wall_step) = wall.duration_since(seen_wall) else { return };
    if wall_step > monotonic.duration_since(seen_monotonic) + CLOCK_STEP {
        notify_wake();
    }
}

/// How long a new monitor's window may take to appear before the monitor is given up on.
const SLEEP_READY: Duration = Duration::from_millis(500);

type SleepHook = Arc<dyn Fn(bool) + Send + Sync>;

/// The callback the newest monitor window reports sleep and resume to.
static SLEEP: Mutex<Option<SleepHook>> = Mutex::new(None);

/// Reports sleep (`true`) and resume (`false`) from a hidden top-level window on a thread of its
/// own, since Windows broadcasts power events only to top-level windows. Each call replaces the
/// callback the previous monitor's window reported to; dropping the guard closes that window.
pub(crate) fn start_sleep_monitor(
    tx: impl Fn(bool) + Send + Sync + 'static,
) -> Option<(SleepGuard, SleepHandle)> {
    {
        let mut hook = SLEEP.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *hook = Some(Arc::new(tx));
    }
    let (ready, created) = std::sync::mpsc::sync_channel(1);
    if std::thread::Builder::new()
        .name("inbox-win-sleep".into())
        .spawn(move || sleep_thread(ready))
        .is_err()
    {
        return None;
    }
    let window = created.recv_timeout(SLEEP_READY).ok()?;
    Some((
        SleepGuard {
            _stop: Some(Box::new(move || {
                // SAFETY: `window` is the handle the monitor thread created and nothing has closed
                // yet; the post only queues the close for that window's own message loop.
                let _ = unsafe {
                    PostMessageW(Some(HWND(window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0))
                };
            })),
        },
        // Vista and later already holds a sleep for about two seconds: no acknowledgement call.
        SleepHandle { allow: Some(Box::new(|| {})) },
    ))
}

fn sleep_thread(ready: std::sync::mpsc::SyncSender<isize>) {
    let class_name = w!("InboxSleepHook");
    // SAFETY: a null module name asks for this process's own module; nothing is read.
    let instance = unsafe { GetModuleHandleW(None) }.map_or_else(|_| HINSTANCE::default(), HINSTANCE::from);
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(sleep_window),
        hInstance: instance,
        lpszClassName: class_name,
        ..Default::default()
    };
    // SAFETY: `window_class` is fully filled in and outlives the call; `sleep_window` is a WNDPROC.
    let class = unsafe { RegisterClassW(&window_class) };
    // A class a stopped monitor left registered is the one this window wants.
    // SAFETY: reads this thread's last error, which the call above set.
    if class == 0 && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS {
        return;
    }
    // SAFETY: the class is registered, a null parent makes it a top-level window (the kind that
    // receives power broadcasts), and every handle left out is null where the API allows it.
    let Ok(window) = (unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("Inbox sleep hook"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }) else {
        return;
    };
    // The caller waits for this handle as proof the window exists; nobody reading it means the
    // monitor was given up on, so the window does not outlive it.
    if ready.send(window.0 as isize).is_err() {
        // SAFETY: the window was just created on this thread and no message loop has seen it yet.
        let _ = unsafe { DestroyWindow(window) };
        return;
    }
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is writable, and the unfiltered queue is what carries this window's
        // messages along with the WM_QUIT its own destruction posts.
        let got = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if got.0 <= 0 {
            return;
        }
        // SAFETY: a message this thread's queue filled in, dispatched to its window procedure.
        let _ = unsafe { DispatchMessageW(&message) };
    }
}

unsafe extern "system" fn sleep_window(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_POWERBROADCAST => match wparam.0 as u32 {
            PBT_APMSUSPEND => notify_sleep(true),
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => notify_sleep(false),
            _ => {}
        },
        WM_CLOSE => {
            // SAFETY: the procedure's own window, destroyed from the thread that created it.
            let _ = unsafe { DestroyWindow(window) };
            return LRESULT(0);
        }
        WM_DESTROY => {
            // SAFETY: ends the message loop running on this window's own thread.
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: the window procedure's own window, message and parameters, passed on untouched.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Calls the registered sleep callback with `asleep`; it runs on the monitor thread.
fn notify_sleep(asleep: bool) {
    let hook = SLEEP.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let Some(f) = hook else { return };
    f(asleep);
}

/// Reports the network path to `tx` at once and then on each change; the guard keeps the WinRT
/// handler registered.
pub(crate) fn start_network_monitor(tx: impl Fn(NetworkState) + Send + Sync + 'static) -> Option<NetworkGuard> {
    let tx: Arc<dyn Fn(NetworkState) + Send + Sync> = Arc::new(tx);
    let last: Arc<Mutex<Option<NetworkState>>> = Arc::new(Mutex::new(None));
    let report = {
        let (last, tx) = (Arc::clone(&last), Arc::clone(&tx));
        move |state| {
            let mut seen = last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if *seen == Some(state) {
                return;
            }
            *seen = Some(state);
            drop(seen);
            tx(state);
        }
    };
    report(current_network_state());
    let handler = NetworkStatusChangedEventHandler::new(move |_sender| {
        report(current_network_state());
        Ok(())
    });
    let token = NetworkInformation::NetworkStatusChanged(&handler).ok()?;
    Some(NetworkGuard {
        _stop: Some(Box::new(move || {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
        })),
    })
}

/// The path `NetworkInformation` reports: offline without a profile, then its connectivity level
/// and cost.
fn current_network_state() -> NetworkState {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        return NetworkState::Offline;
    };
    let Ok(level) = profile.GetNetworkConnectivityLevel() else {
        return NetworkState::Unknown;
    };
    if level != NetworkConnectivityLevel::InternetAccess {
        return match level {
            NetworkConnectivityLevel::None
            | NetworkConnectivityLevel::LocalAccess
            | NetworkConnectivityLevel::ConstrainedInternetAccess => NetworkState::Offline,
            _ => NetworkState::Unknown,
        };
    }
    let Ok(cost) = profile.GetConnectionCost() else {
        return NetworkState::Unknown;
    };
    if cost.ApproachingDataLimit() == Ok(true)
        || cost.OverDataLimit() == Ok(true)
        || cost.Roaming() == Ok(true)
    {
        return NetworkState::Constrained;
    }
    match cost.NetworkCostType() {
        Ok(NetworkCostType::Unrestricted) => NetworkState::Unmetered,
        Ok(NetworkCostType::Fixed | NetworkCostType::Variable) => NetworkState::Metered,
        _ => NetworkState::Unknown,
    }
}

/// A value of the user's locale as text: `GetLocaleInfoEx` with a null locale name, which is the
/// user's default.
fn locale_info(kind: u32) -> Option<String> {
    let mut text = [0u16; 128];
    // SAFETY: a null locale name is the user's default, and `text` is a writable buffer of the
    // length passed to the call, which writes a null-terminated string into it or nothing at all.
    let got = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(text.as_mut_slice())) };
    if got <= 0 {
        return None;
    }
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

/// Whether the user's time format shows a 12-hour clock: its "h" rather than "H", outside quoted
/// literals.
pub(crate) fn hour12() -> Option<bool> {
    let format = locale_info(LOCALE_STIMEFORMAT)?;
    let mut quoted = false;
    for c in format.chars() {
        match c {
            '\'' => quoted = !quoted,
            'h' if !quoted => return Some(true),
            'H' if !quoted => return Some(false),
            _ => {}
        }
    }
    None
}

/// The user's two-letter country code, uppercase.
pub(crate) fn region() -> Option<String> {
    let code = locale_info(LOCALE_SISO3166CTRYNAME)?;
    (code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic())).then(|| code.to_ascii_uppercase())
}

/// The week's first day, 1 for Sunday to 7 for Saturday: the Windows setting, or the region's
/// CLDR first day for a named `region`.
pub(crate) fn first_weekday(region: Option<&str>) -> Option<u32> {
    if let Some(region) = region {
        return crate::region(Some(region)).map(|code| cldr_first_weekday(&code));
    }
    // Windows counts 0 for Monday to 6 for Sunday.
    let day: u32 = locale_info(LOCALE_IFIRSTDAYOFWEEK)?.parse().ok()?;
    Some(if day == 6 { 1 } else { day + 2 })
}

/// A country's CLDR first day of the week, 1 for Sunday to 7 for Saturday.
fn cldr_first_weekday(region: &str) -> u32 {
    match region {
        // Sunday first (CLDR / macOS).
        "AG" | "BR" | "BS" | "BZ" | "CA" | "CN" | "CO" | "DM" | "DO" | "GT" | "HN" | "IL" | "IN" | "JM" | "JP"
        | "KE" | "KR" | "MX" | "MZ" | "NI" | "PA" | "PE" | "PH" | "PY" | "SA" | "SV" | "TH" | "TT" | "TW" | "US"
        | "VE" | "WS" | "YE" | "ZA" => 1,
        // Saturday first (CLDR).
        "BH" | "EG" | "IQ" | "JO" | "KW" | "OM" | "QA" => 7,
        _ => 2,
    }
}

/// How a region writes the day, month and year of a date.
#[derive(Clone, Copy)]
enum DateOrder {
    /// Month, day, year (the United States, Canada, the Philippines).
    Mdy,
    /// Day, month, year (most of Europe and the Commonwealth).
    Dmy,
    /// Year, month, day (East Asia and a few others).
    Ymd,
}

/// The region's date order: the system's short date for the user's own region (a person who set
/// `yyyy-MM-dd` gets it), else the region's own.
fn date_order(region: &str) -> DateOrder {
    let Some(code) = crate::region(Some(region)) else { return DateOrder::Dmy };
    if crate::region(None).as_deref() == Some(code.as_str())
        && let Some(order) = short_date_order()
    {
        return order;
    }
    match code.as_str() {
        "US" | "CA" | "PH" => DateOrder::Mdy,
        "JP" | "CN" | "KR" | "TW" | "HU" | "LT" => DateOrder::Ymd,
        _ => DateOrder::Dmy,
    }
}

/// The order of the system's short date pattern (`LOCALE_SSHORTDATE`), by its first field.
fn short_date_order() -> Option<DateOrder> {
    let format = locale_info(LOCALE_SSHORTDATE)?;
    let mut quoted = false;
    for c in format.chars() {
        match c {
            '\'' => quoted = !quoted,
            'y' | 'Y' if !quoted => return Some(DateOrder::Ymd),
            'M' | 'L' if !quoted => return Some(DateOrder::Mdy),
            'd' if !quoted => return Some(DateOrder::Dmy),
            _ => {}
        }
    }
    None
}

/// Regions whose CLDR `j` skeleton asks for a 12-hour clock.
fn hour12_region(region: &str) -> bool {
    matches!(
        crate::region(Some(region)).as_deref(),
        Some(
            "US" | "CA" | "AU" | "NZ" | "IN" | "PH" | "MY" | "EG" | "SA" | "KR" | "TW" | "MX" | "SG" | "PK" | "BD"
                | "AE" | "JO" | "KW" | "QA" | "BH" | "OM" | "IQ" | "CO" | "VE" | "GR"
        )
    )
}

/// The region's pattern for a skeleton the app's clock asks for ("j", "Hmm", "hmma", "dMMM",
/// "yMMMd", "EEEdMMMHmm", "EEEdMMMhmma", "yEEEdMMMHmm", "yEEEdMMMhmma", "yMMMMd", "EEEEdMMMM",
/// "yEEEEdMMMM", "yMMMM"), in the letters `inbox_core::time::Formats` draws: English names,
/// Gregorian, Latin digits, the weekday first as the app's own forms have it.
pub(crate) fn date_pattern(skeleton: &str, region: &str) -> Option<String> {
    if skeleton == "j" {
        return Some(if hour12_region(region) { "h a" } else { "H" }.to_owned());
    }
    let order = date_order(region);
    let pattern = match skeleton {
        "Hmm" => "HH:mm",
        "hmma" => "h:mm a",
        "dMMM" => match order {
            DateOrder::Dmy => "d MMM",
            DateOrder::Mdy | DateOrder::Ymd => "MMM d",
        },
        "yMMMd" => match order {
            DateOrder::Mdy => "MMM d, y",
            DateOrder::Dmy => "d MMM y",
            DateOrder::Ymd => "y MMM d",
        },
        "EEEdMMMHmm" => match order {
            DateOrder::Dmy => "EEE d MMM 'at' HH:mm",
            DateOrder::Mdy | DateOrder::Ymd => "EEE, MMM d 'at' HH:mm",
        },
        "EEEdMMMhmma" => match order {
            DateOrder::Dmy => "EEE d MMM 'at' h:mm a",
            DateOrder::Mdy | DateOrder::Ymd => "EEE, MMM d 'at' h:mm a",
        },
        "yEEEdMMMHmm" => match order {
            DateOrder::Mdy => "EEE, MMM d, y 'at' HH:mm",
            DateOrder::Dmy => "EEE d MMM y 'at' HH:mm",
            DateOrder::Ymd => "EEE, y MMM d 'at' HH:mm",
        },
        "yEEEdMMMhmma" => match order {
            DateOrder::Mdy => "EEE, MMM d, y 'at' h:mm a",
            DateOrder::Dmy => "EEE d MMM y 'at' h:mm a",
            DateOrder::Ymd => "EEE, y MMM d 'at' h:mm a",
        },
        "yMMMMd" => match order {
            DateOrder::Mdy => "MMMM d, y",
            DateOrder::Dmy => "d MMMM y",
            DateOrder::Ymd => "y MMMM d",
        },
        "EEEEdMMMM" => match order {
            DateOrder::Dmy => "EEEE d MMMM",
            DateOrder::Mdy | DateOrder::Ymd => "EEEE, MMMM d",
        },
        "yEEEEdMMMM" => match order {
            DateOrder::Mdy => "EEEE, MMMM d, y",
            DateOrder::Dmy => "EEEE d MMMM y",
            DateOrder::Ymd => "EEEE, y MMMM d",
        },
        "yMMMM" => match order {
            DateOrder::Ymd => "y MMMM",
            DateOrder::Mdy | DateOrder::Dmy => "MMMM y",
        },
        _ => return None,
    };
    Some(pattern.to_owned())
}
