//! The app's key equivalents, kept from the menu bar's own path. Rune runs a menu item's action
//! through a queue that drops it when the bar changed between the key press and its turn
//! (docs/rune-notes.md, "Menu actions dropped"): after a bulk change, a sync page landing or the
//! selection moving, ⌘W, ⌘P or ⌘Q could do nothing. A local key-down monitor sees each ⌘ or ⌃
//! chord before AppKit gives it to a window or the menu bar; the app says which it owns, and
//! those it keeps go to the app's own queue instead, so the menu bar never also gets them.
//! Main thread only.

/// A ⌘ or ⌃ chord as the keyboard gave it: the modifiers, and the key as typed without them
/// (Shift kept: ⇧⌘= is "+"), lowercased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub key: ChordKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordKey {
    Char(char),
    Enter,
}

/// Asks `take` about each ⌘ or ⌃ chord while one of the app's own windows has the keys (not a
/// panel, an alert, a sheet or Quick Look) and no modal window is up. When `take` returns true
/// the key is kept: it reaches neither the window nor the menu bar, and `seq` (counting from 1)
/// names it for [`repost_key`]. Install once.
pub fn on_key_equivalent(take: impl Fn(Chord, u64) -> bool + 'static) {
    #[cfg(target_os = "macos")]
    mac::install(take);
    #[cfg(not(target_os = "macos"))]
    let _ = take;
}

/// Gives a kept key back to AppKit, first in its queue, to go on as it would have without
/// [`on_key_equivalent`] (a text field's ⌘Z). False when it's no longer held.
pub fn repost_key(seq: u64) -> bool {
    #[cfg(target_os = "macos")]
    return mac::repost(seq);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = seq;
        false
    }
}

/// The system's beep: what a Mac does for a menu command's key that can't act now.
pub fn beep() {
    #[cfg(target_os = "macos")]
    mac::beep();
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac {
    use std::collections::VecDeque;
    use std::ffi::{CStr, c_char};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    use super::{Chord, ChordKey};

    type Id = *mut AnyObject;

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        fn NSBeep();
    }

    static SEQ: AtomicU64 = AtomicU64::new(0);
    /// Kept keys (seq, a retained NSEvent), the last few, for repost.
    static KEPT: Mutex<VecDeque<(u64, usize)>> = Mutex::new(VecDeque::new());
    /// Events given back, to let through when they come round again.
    static PASS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    fn app() -> Id {
        // SAFETY: NSApplication's shared instance.
        unsafe { msg_send![class!(NSApplication), sharedApplication] }
    }

    fn release(o: usize) {
        // SAFETY: an NSEvent this module retained once.
        unsafe {
            let _: () = msg_send![o as Id, release];
        }
    }

    pub(super) fn beep() {
        // SAFETY: AppKit's NSBeep takes nothing.
        unsafe { NSBeep() }
    }

    /// The chord in a key-down event, or None for one without ⌘ or ⌃, or a key with no text.
    fn chord(event: Id) -> Option<Chord> {
        // NSEventModifierFlag: Shift 1<<17, Control 1<<18, Option 1<<19, Command 1<<20.
        // SAFETY: a key-down NSEvent AppKit handed the monitor, read on the main thread.
        unsafe {
            let flags: usize = msg_send![event, modifierFlags];
            let (shift, ctrl, alt, cmd) = (flags & (1 << 17) != 0, flags & (1 << 18) != 0, flags & (1 << 19) != 0, flags & (1 << 20) != 0);
            if !cmd && !ctrl {
                return None;
            }
            let code: u16 = msg_send![event, keyCode];
            let key = if code == 36 || code == 76 {
                ChordKey::Enter
            } else {
                let chars: Id = msg_send![event, charactersIgnoringModifiers];
                if chars.is_null() {
                    return None;
                }
                let utf8: *const c_char = msg_send![chars, UTF8String];
                if utf8.is_null() {
                    return None;
                }
                let c = CStr::from_ptr(utf8).to_string_lossy().chars().next()?;
                ChordKey::Char(c.to_lowercase().next().unwrap_or(c))
            };
            Some(Chord { cmd, shift, alt, ctrl, key })
        }
    }

    /// One of the app's own windows has the keys, with nothing modal over it; or why not.
    fn ours_has_keys() -> Result<(), String> {
        // SAFETY: NSApplication's modal and key windows, read on the main thread.
        unsafe {
            let app = app();
            let modal: Id = msg_send![app, modalWindow];
            if !modal.is_null() {
                return Err(format!("a modal window ({})", class_name(modal)));
            }
            let key: Id = msg_send![app, keyWindow];
            // No key window (the window closed, or a Mac that isn't active): the menu bar's keys
            // are still the app's.
            if key.is_null() {
                return Ok(());
            }
            let panel: bool = msg_send![key, isKindOfClass: class!(NSPanel)];
            let sheet: bool = msg_send![key, isSheet];
            let attached: Id = msg_send![key, attachedSheet];
            if panel || sheet || !attached.is_null() {
                return Err(format!("the key window is {}{}", class_name(key), if attached.is_null() { "" } else { " with a sheet" }));
            }
            Ok(())
        }
    }

    fn class_name(o: Id) -> String {
        // SAFETY: a live object's class name, copied.
        unsafe {
            let name: Id = msg_send![o, className];
            if name.is_null() {
                return String::new();
            }
            let utf8: *const c_char = msg_send![name, UTF8String];
            if utf8.is_null() { String::new() } else { CStr::from_ptr(utf8).to_string_lossy().into_owned() }
        }
    }

    pub(super) fn install(take: impl Fn(Chord, u64) -> bool + 'static) {
        let block = block2::RcBlock::new(move |event: Id| -> Id {
            if event.is_null() {
                return event;
            }
            if let Ok(mut pass) = PASS.lock()
                && let Some(i) = pass.iter().position(|p| *p == event as usize)
            {
                pass.remove(i);
                return event;
            }
            let Some(c) = chord(event) else { return event };
            // A debug build's trace of every ⌘/⌃ key-down the monitor sees (round 13: were the two
            // unseen keys behind a full-screen toggle lost before the app?).
            if cfg!(debug_assertions) && std::env::var_os("INBOX_KEYS_TRACE").is_some() {
                // SAFETY: the event AppKit handed the monitor; its timestamp and repeat flag.
                let (at, repeat): (f64, bool) = unsafe { (msg_send![event, timestamp], msg_send![event, isARepeat]) };
                eprintln!("inbox: key-down seen {c:?} at {at:.3}{}", if repeat { " (repeat)" } else { "" });
            }
            if let Err(why) = ours_has_keys() {
                if cfg!(debug_assertions) && std::env::var_os("INBOX_METRICS").is_some() {
                    eprintln!("inbox: key equivalent {c:?} left to AppKit: {why}");
                }
                return event;
            }
            let seq = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
            if !take(c, seq) {
                return event;
            }
            // SAFETY: the event AppKit handed us; retained while it may be given back.
            unsafe {
                let _: Id = msg_send![event, retain];
            }
            if let Ok(mut kept) = KEPT.lock() {
                kept.push_back((seq, event as usize));
                while kept.len() > 16 {
                    if let Some((_, old)) = kept.pop_front() {
                        release(old);
                    }
                }
            }
            std::ptr::null_mut()
        });
        // SAFETY: main thread; NSEvent copies the block (NSEventMaskKeyDown is 1 << 10) and keeps
        // the monitor for the process's life.
        unsafe {
            let monitor: Id = msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: 1u64 << 10, handler: &*block];
            if !monitor.is_null() {
                std::mem::forget(objc2::rc::Retained::retain(monitor));
            }
        }
    }

    pub(super) fn repost(seq: u64) -> bool {
        let Some(event) = KEPT.lock().ok().and_then(|mut kept| kept.iter().position(|(s, _)| *s == seq).and_then(|i| kept.remove(i))).map(|(_, e)| e) else { return false };
        if let Ok(mut pass) = PASS.lock() {
            pass.push(event);
        }
        // SAFETY: main thread; the retained event goes first in the app's queue (AppKit retains
        // it there), then this module's retain is released.
        unsafe {
            let _: () = msg_send![app(), postEvent: event as Id, atStart: true];
        }
        release(event);
        true
    }
}
