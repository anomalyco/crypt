//! Native window properties Rune's pinned backend does not set.

use rune::raw_window_handle::RawWindowHandle;

pub(super) fn configure(window: &rune::WindowHandle) {
    let configured = window.with_raw_handle(|handle| match handle.as_raw() {
        #[cfg(windows)]
        RawWindowHandle::Win32(w) => inbox_platform::configure_window(w.hwnd, super::status::windows_theme),
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xlib(w) => x11_icon(w.window),
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xcb(w) => x11_icon(w.window.get()),
        // Wayland compositors resolve the app ID against the desktop entry.
        _ => Ok(()),
    });
    if let Err(error) = configured.and_then(|result| result.map_err(|e| e.to_string())) {
        eprintln!("inbox: configuring the window frame: {error}");
    }
}

/// Xfce's task list reads the icon from the window itself. An AppImage opened directly
/// may not have installed its desktop entry or icons into the user's theme.
#[cfg(target_os = "linux")]
fn x11_icon(window: impl TryInto<u32>) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
    use x11rb::wrapper::ConnectionExt as _;

    let image = image::load_from_memory(include_bytes!("../../assets/Inbox-192.png"))?.into_rgba8();
    let mut icon = vec![image.width(), image.height()];
    icon.extend(image.pixels().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])));

    let (conn, _) = x11rb::connect(None)?;
    let atom = conn.intern_atom(false, b"_NET_WM_ICON")?.reply()?.atom;
    let window = window.try_into().map_err(|_| "invalid X11 window ID")?;
    conn.change_property32(PropMode::REPLACE, window, atom, AtomEnum::CARDINAL, &icon)?.check()?;
    Ok(())
}

/// Set both X11 title properties together. The pinned backend labels WM_NAME as Latin-1.
#[cfg(target_os = "linux")]
pub(super) fn x11_title(window: &rune::WindowHandle, title: &str) -> bool {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
    use x11rb::wrapper::ConnectionExt as _;

    window.with_raw_handle(|handle| -> Result<bool, Box<dyn std::error::Error>> {
        let id = match handle.as_raw() {
            RawWindowHandle::Xlib(w) => u32::try_from(w.window)?,
            RawWindowHandle::Xcb(w) => w.window.get(),
            _ => return Ok(false),
        };
        let (conn, _) = x11rb::connect(None)?;
        let utf8 = conn.intern_atom(false, b"UTF8_STRING")?.reply()?.atom;
        let net_name = conn.intern_atom(false, b"_NET_WM_NAME")?.reply()?.atom;
        for name in [u32::from(AtomEnum::WM_NAME), net_name] {
            conn.change_property8(PropMode::REPLACE, id, name, utf8, title.as_bytes())?.check()?;
        }
        Ok(true)
    }).is_ok_and(|set| matches!(set, Ok(true)))
}
