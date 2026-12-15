//! Windows process lifecycle: whether the background service is alive and which program it is,
//! ending it, starting it detached with no console window, reopening it once the GUI has gone, the
//! OS version string for crash reports, this process's own memory use, and the machine's id, name
//! and battery state.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, STILL_ACTIVE};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, GetCurrentProcess, GetExitCodeProcess, OpenProcess,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess,
};
use windows::core::{HRESULT, PWSTR};

/// Whether the process with `pid` is running.
pub(crate) fn process_alive(pid: u32) -> bool {
    // SAFETY: a query-only handle to `pid`; no pointer is passed, and the handle is closed below.
    let opened = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
    let Ok(process) = opened else {
        return false;
    };
    let mut code = 0u32;
    // SAFETY: `process` is a live handle from OpenProcess, and `code` is a valid u32 for it to fill.
    let exited = unsafe { GetExitCodeProcess(process, &mut code) };
    // SAFETY: `process` came from OpenProcess and is closed exactly once here.
    let _ = unsafe { CloseHandle(process) };
    exited.is_ok() && code == STILL_ACTIVE.0 as u32
}

/// The program the process with `pid` runs, as Windows reports it.
pub(crate) fn process_exe(pid: u32) -> Option<PathBuf> {
    // SAFETY: a query-only handle to `pid`; no pointer is passed, and the handle is closed below.
    let opened = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
    let Ok(process) = opened else {
        return None;
    };
    let insufficient_buffer = HRESULT::from_win32(ERROR_INSUFFICIENT_BUFFER.0);
    let mut buf = vec![0u16; 1024];
    loop {
        let mut len = buf.len() as u32;
        // SAFETY: `buf` holds `len` u16s and outlives the call, which writes at most that many into
        // it, and `process` is a live handle to query.
        let res = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut len) };
        match res {
            Ok(()) => {
                // SAFETY: `process` came from OpenProcess and is closed exactly once here.
                let _ = unsafe { CloseHandle(process) };
                return Some(PathBuf::from(OsString::from_wide(&buf[..len as usize])));
            }
            // A Windows path is at most 32,767 units, so beyond 32K there is nothing left to grow.
            Err(err) if err.code() == insufficient_buffer && buf.len() < 32 * 1024 => buf.resize(buf.len() * 2, 0),
            Err(_) => {
                // SAFETY: `process` came from OpenProcess and is closed exactly once here.
                let _ = unsafe { CloseHandle(process) };
                return None;
            }
        }
    }
}

/// Ends the process with `pid`. True once it is gone, including when it had already exited.
pub(crate) fn terminate_process(pid: u32) -> bool {
    // SAFETY: a terminate-only handle to `pid`; no pointer is passed, and the handle is closed below.
    let opened = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) };
    let Ok(process) = opened else {
        return !process_alive(pid);
    };
    // SAFETY: `process` is a live handle opened with PROCESS_TERMINATE.
    let res = unsafe { TerminateProcess(process, 1) };
    // SAFETY: `process` came from OpenProcess and is closed exactly once here.
    let _ = unsafe { CloseHandle(process) };
    res.is_ok() || !process_alive(pid)
}

/// This process's resident set size, as Windows reports its working set, in KiB.
pub(crate) fn process_rss_kib() -> Option<u64> {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: `counters` is a writable PROCESS_MEMORY_COUNTERS whose `cb` states its own size, and
    // the handle GetCurrentProcess returns is a constant that is never closed.
    let cb = counters.cb;
    if !unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, cb) }.as_bool() {
        return None;
    }
    Some(counters.WorkingSetSize as u64 / 1024)
}

/// Configures a command to start detached from the GUI: no console window, its own process group,
/// and a working directory that holds no lock on the profile or the install folder.
pub(crate) fn configure_detached(cmd: &mut Command) {
    // No console window ever flashes, and a Ctrl+C aimed at the GUI's console does not reach it.
    cmd.creation_flags(CREATE_NO_WINDOW.0 | CREATE_NEW_PROCESS_GROUP.0);
    // A directory every user has, which is no one's profile or install folder.
    cmd.current_dir(std::env::temp_dir());
}

/// Attaches to the console of the process that started this one when standard output goes nowhere
/// (a GUI program started from a terminal); output already sent to a pipe or a file is left alone.
pub(crate) fn attach_parent_console() {
    // SAFETY: GetStdHandle only reads this process's standard output handle; no pointer is passed.
    // (A null or invalid handle is an error.)
    if unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.is_ok() {
        return;
    }
    // SAFETY: AttachConsole takes a process id by value; when it fails (no parent console, or one
    // already attached) the process is left as it was.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Starts a hidden helper that waits for `wait_pid` to exit (at most 30 s), then launches `exe`.
pub(crate) fn spawn_reopen(exe: &Path, wait_pid: u32) {
    // The exe goes in the script inside single quotes, where a quote in its path is doubled.
    let exe = exe.to_string_lossy().replace('\'', "''");
    let script = format!("Wait-Process -Id {wait_pid} -Timeout 30 -ErrorAction SilentlyContinue; Start-Process -FilePath '{exe}'");
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command"]).arg(script);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    configure_detached(&mut cmd);
    #[cfg(debug_assertions)]
    for v in ["INBOX_TEST_UNREPAIRABLE", "INBOX_TEST_CANNOT", "INBOX_TEST_ALERT_PNG", "INBOX_TEST_ALERT_ANSWERS"] {
        cmd.env_remove(v);
    }
    // The GUI is on its way out, so a helper that cannot start leaves the app closed and silent.
    let _ = cmd.spawn();
}

/// The Windows version for crash reports, e.g. `"Windows 10 Pro (build 19045.6456)"`.
pub(crate) fn os_version() -> String {
    let Ok(key) = windows_registry::LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else {
        return "Windows".to_owned();
    };
    let mut product = key.get_string("ProductName").unwrap_or_else(|_| "Windows".to_owned());
    let build = key.get_string("CurrentBuildNumber").or_else(|_| key.get_string("CurrentBuild")).unwrap_or_default();
    if build.parse::<u32>().is_ok_and(|n| n >= 22000) && product.starts_with("Windows 10") {
        product = product.replacen("Windows 10", "Windows 11", 1);
    }
    if build.is_empty() {
        return product;
    }
    match key.get_u32("UBR") {
        Ok(ubr) => format!("{product} (build {build}.{ubr})"),
        Err(_) => format!("{product} (build {build})"),
    }
}

/// The machine's hardware id (its `MachineGuid`), its computer name, and whether it runs on a
/// battery: `false` for a system that reports none (128) or an unknown flag (255).
pub(crate) fn machine_id_and_name() -> (Option<String>, String, bool) {
    let machine_id = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Cryptography")
        .ok()
        .and_then(|key| key.get_string("MachineGuid").ok())
        .map(|id| id.trim().to_owned())
        .filter(|id| id.len() >= 16);
    let name = std::env::var("COMPUTERNAME")
        .ok()
        .filter(|name| !name.trim().is_empty())
        .or_else(|| {
            let key = windows_registry::LOCAL_MACHINE
                .open(r"SYSTEM\CurrentControlSet\Control\ComputerName\ActiveComputerName")
                .ok()?;
            key.get_string("ComputerName").ok()
        })
        .unwrap_or_default();
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a writable SYSTEM_POWER_STATUS, the structure the call fills in.
    let portable = unsafe { GetSystemPowerStatus(&mut status) }
        .is_ok_and(|()| status.BatteryFlag != 128 && status.BatteryFlag != 255);
    (machine_id, name, portable)
}
