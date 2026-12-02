//! Native placement and chrome for Crypt's main HWND. Work with the outer
//! rectangle in physical pixels on the DPI-aware window thread, after winit's
//! initial placement but before its first frame is shown.
use std::{cell::Cell, num::NonZeroIsize};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;
use windows_registry::CURRENT_USER;

const FRAMES: &str = r"Software\ly.anoma.inbox\Window";
type ThemeChanged = fn(bool, bool);

struct Hook {
    theme_changed: ThemeChanged,
    dragging: Cell<bool>,
}

fn monitor_info(monitor: HMONITOR) -> Option<(String, MONITORINFO)> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: EXW begins with MONITORINFO; cbSize tells Windows to fill the device name too.
    unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }
        .as_bool()
        .then(|| {
            let end = info
                .szDevice
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(info.szDevice.len());
            (
                String::from_utf16_lossy(&info.szDevice[..end]),
                info.monitorInfo,
            )
        })
}

fn saved_frame() -> Option<(RECT, bool)> {
    let key = CURRENT_USER.open(FRAMES).ok()?;
    let last = key.get_string("LastDisplay").ok()?;
    saved_on(&key, &last)
}

fn saved_on(key: &windows_registry::Key, device: &str) -> Option<(RECT, bool)> {
    let value = key.get_string(device).ok()?;
    let mut fields = value.split_whitespace();
    let mut number = || fields.next()?.parse::<i32>().ok();
    let rect = RECT {
        left: number()?,
        top: number()?,
        right: number()?,
        bottom: number()?,
    };
    let maximized = number()? == 1;
    // SAFETY: MonitorFromRect reads the initialized RECT only during this call.
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    let (name, info) = monitor_info(monitor)?;
    let work = info.rcWork;
    (name == device
        && rect.left >= work.left
        && rect.top >= work.top
        && rect.right <= work.right
        && rect.bottom <= work.bottom
        && rect.right > rect.left
        && rect.bottom > rect.top)
        .then_some((rect, maximized))
}

fn remember(hwnd: HWND) {
    let mut place = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: hwnd is the current subclass window, place has the requested size.
    let monitor = unsafe {
        if IsIconic(hwnd).as_bool() || GetWindowPlacement(hwnd, &mut place).is_err() {
            return;
        }
        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL)
    };
    let Some((device, info)) = monitor_info(monitor) else {
        return;
    };
    // WINDOWPLACEMENT is in workspace coordinates. SetWindowPos/MonitorFromRect
    // take screen coordinates. Without this conversion a left/top taskbar makes
    // the normal frame creep by its thickness on every launch.
    let dx = info.rcWork.left - info.rcMonitor.left;
    let dy = info.rcWork.top - info.rcMonitor.top;
    let r = place.rcNormalPosition;
    let mut normal = RECT {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
    };
    let maximized = u8::from(place.showCmd == SW_SHOWMAXIMIZED.0 as u32);
    if let Ok(key) = CURRENT_USER.create(FRAMES) {
        // Win+Shift+Arrow can move a maximized window to another monitor
        // without first creating a normal frame there.
        if maximized != 0 && unsafe { MonitorFromRect(&normal, MONITOR_DEFAULTTONULL) } != monitor {
            normal = saved_on(&key, &device)
                .map(|(rect, _)| rect)
                .unwrap_or_else(|| centered(info.rcWork, normal));
        }
        let value = format!(
            "{} {} {} {} {maximized}",
            normal.left, normal.top, normal.right, normal.bottom
        );
        let _ = key
            .set_string(&device, value)
            .and_then(|()| key.set_string("LastDisplay", &device));
    }
}

fn centered(work: RECT, initial: RECT) -> RECT {
    let room = (work.right - work.left, work.bottom - work.top);
    let width = (initial.right - initial.left).min(room.0 * 85 / 100);
    let height = (initial.bottom - initial.top).min(room.1 * 85 / 100);
    let left = work.left + (room.0 - width) / 2;
    let top = work.top + (room.1 - height) / 2;
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn place(hwnd: HWND) -> windows::core::Result<()> {
    // SAFETY: the HWND belongs to this thread and all RECTs are live for their native calls.
    unsafe {
        let (r, maximized) = match saved_frame() {
            Some(saved) => saved,
            None => {
                let monitor = MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY);
                let Some((_, info)) = monitor_info(monitor) else {
                    return Ok(());
                };
                let work = info.rcWork;
                let mut initial = RECT::default();
                GetWindowRect(hwnd, &mut initial)?;
                (centered(work, initial), false)
            }
        };
        SetWindowPos(
            hwnd,
            None,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
        )?;
        if maximized {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
        Ok(())
    }
}

fn theme(changed: ThemeChanged) {
    let Ok(key) =
        CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    else {
        return;
    };
    changed(
        key.get_u32("AppsUseLightTheme").unwrap_or(1) == 0,
        key.get_u32("SystemUsesLightTheme").unwrap_or(0) == 0,
    );
}

fn icons(hwnd: HWND) {
    // SAFETY: resource 1 belongs to this executable. LR_SHARED keeps the icons
    // alive for the window; they must not be destroyed by the caller.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let dpi = GetDpiForWindow(hwnd);
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let size = GetSystemMetricsForDpi(metric, dpi);
            if let Ok(icon) = LoadImageW(
                Some(module.into()),
                PCWSTR(std::ptr::without_provenance(1)),
                IMAGE_ICON,
                size,
                size,
                LR_SHARED,
            ) {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
            }
        }
    }
}

unsafe extern "system" fn frame(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: configure_window installed this Box on the HWND's owning thread.
    // No reference lives across a message that could reenter or destroy the HWND.
    unsafe {
        match msg {
            WM_NCCALCSIZE if w.0 != 0 && !IsZoomed(hwnd).as_bool() => {
                // The pinned Rune backend leaves one top pixel of non-client frame on
                // Windows 10, which draws a whole caption. Preserve its other borders.
                let params = l.0 as *mut NCCALCSIZE_PARAMS;
                let top = (*params).rgrc[0].top;
                let result = DefSubclassProc(hwnd, msg, w, l);
                if (*params).rgrc[0].top == top + 1 {
                    (*params).rgrc[0].top = top;
                }
                return result;
            }
            WM_ENTERSIZEMOVE => (*(data as *const Hook)).dragging.set(true),
            WM_EXITSIZEMOVE => {
                (*(data as *const Hook)).dragging.set(false);
                remember(hwnd);
            }
            WM_WINDOWPOSCHANGED if !(*(data as *const Hook)).dragging.get() => {
                let pos = &*(l.0 as *const WINDOWPOS);
                if !pos.flags.contains(SWP_NOMOVE | SWP_NOSIZE) {
                    remember(hwnd);
                }
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => theme((*(data as *const Hook)).theme_changed),
            WM_DPICHANGED => icons(hwnd),
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(frame), id);
                drop(Box::from_raw(data as *mut Hook));
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub fn configure_window(window: NonZeroIsize, theme_changed: ThemeChanged) -> Result<(), String> {
    let hwnd = HWND(window.get() as *mut _);
    // Restore before observing position changes: winit's default/cascade must never
    // overwrite a saved position. Install the caption hook before recalculating it.
    place(hwnd).map_err(|e| e.to_string())?;
    let hook = Box::into_raw(Box::new(Hook {
        theme_changed,
        dragging: Cell::new(false),
    }));
    // SAFETY: this is Rune's UI thread. NCDESTROY takes ownership only after installation succeeds.
    unsafe {
        if !SetWindowSubclass(hwnd, Some(frame), 1, hook as usize).as_bool() {
            drop(Box::from_raw(hook));
            return Err("could not configure Crypt's window".into());
        }
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        )
        .map_err(|e| e.to_string())?;
    }
    icons(hwnd);
    theme(theme_changed);
    Ok(())
}
