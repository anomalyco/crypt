//! Active customizable keyboard shortcuts for the desktop and web app, loaded from
//! `<profile>/keys.json` on native platforms and updated live from Settings › Keyboard or MCP.

use std::sync::RwLock;

use inbox_core::keybindings::{self, KeybindingsConfig, KeymapPreset};
use inbox_core::Hotkey;

#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

#[derive(Default)]
struct State {
    config: KeybindingsConfig,
    #[cfg(not(target_arch = "wasm32"))]
    profile: Option<PathBuf>,
}

static STATE: RwLock<State> = RwLock::new(State {
    config: KeybindingsConfig {
        preset: KeymapPreset::Crypt,
        overrides: std::collections::BTreeMap::new(),
    },
    #[cfg(not(target_arch = "wasm32"))]
    profile: None,
});

/// Load `<profile>/keys.json` at app startup.
#[cfg(not(target_arch = "wasm32"))]
pub fn start(profile: &Path) {
    let loaded = inbox_server::agents::read_keybindings(profile).unwrap_or_default();
    if let Ok(mut guard) = STATE.write() {
        guard.profile = Some(profile.to_path_buf());
        guard.config = loaded;
    }
}

/// Reload `<profile>/keys.json` after a remote/MCP preference change.
#[cfg(not(target_arch = "wasm32"))]
pub fn reload() -> bool {
    let Ok(mut guard) = STATE.write() else { return false };
    let Some(dir) = &guard.profile else { return false };
    let Ok(loaded) = inbox_server::agents::read_keybindings(dir) else { return false };
    if loaded == guard.config {
        return false;
    }
    guard.config = loaded;
    true
}

pub fn current() -> KeybindingsConfig {
    STATE
        .read()
        .map(|g| g.config.clone())
        .unwrap_or_default()
}

pub fn preset() -> KeymapPreset {
    STATE
        .read()
        .map(|g| g.config.preset)
        .unwrap_or_default()
}

pub fn keys_for(id: &str) -> Vec<Hotkey> {
    STATE
        .read()
        .map(|g| g.config.keys_for(id))
        .unwrap_or_else(|_| KeybindingsConfig::default().keys_for(id))
}

pub fn primary(id: &str) -> Option<Hotkey> {
    keys_for(id).into_iter().next()
}

/// Gmail assigns distinct keys to the two directions. An explicit override
/// replaces that pair with the person's ordinary toggle shortcut(s).
pub fn gmail_read_keys() -> Option<[Hotkey; 2]> {
    let state = STATE.read().ok()?;
    let cfg = &state.config;
    if cfg.preset != KeymapPreset::Gmail || cfg.overrides.contains_key("read") {
        return None;
    }
    cfg.keys_for("read").try_into().ok()
}

pub fn read_key(read: bool) -> Option<Hotkey> {
    gmail_read_keys().map(|pair| pair[usize::from(read)]).or_else(|| primary("read"))
}

pub fn hint(id: &str) -> String {
    primary(id).as_ref().map(crate::keys::label).unwrap_or_default()
}

pub fn matches(id: &str, key: Hotkey) -> bool {
    STATE.read().is_ok_and(|g| g.config.matches(id, key))
}

/// A custom app chord must not act on the row behind a text field. Settings
/// remains reachable there, just as it is with its standard shortcut.
pub fn custom_mail_key(key: Hotkey) -> bool {
    STATE.read().is_ok_and(|s| s.config.overrides.keys().any(|id| id != "settings" && s.config.matches(id, key)))
}

pub fn is_letter_command(key: Hotkey) -> bool {
    STATE.read().is_ok_and(|g| g.config.is_letter_command(key))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    Actions,
    Reader,
    Mailbox,
}

impl Group {
    pub fn includes(self, category: &str) -> bool {
        self == match category {
            "Actions" => Self::Actions,
            "Reader" | "Conversation" => Self::Reader,
            _ => Self::Mailbox,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Actions => "Actions",
            Self::Reader => "Reader",
            Self::Mailbox => "Mailbox",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Group(Group),
    Record(&'static str),
    Cancel,
    Bind(Option<Hotkey>),
    Disable,
    Restore,
    Preset(KeymapPreset),
    Reset,
}

#[derive(Default)]
pub struct Editor {
    pub group: Group,
    pub recording: Option<&'static str>,
    pub issue: Option<String>,
}

impl Editor {
    pub fn apply(&mut self, edit: Edit) {
        self.issue = None;
        match edit {
            Edit::Record(id) => self.recording = Some(id),
            Edit::Cancel => self.recording = None,
            Edit::Group(group) => {
                self.recording = None;
                self.group = group;
            }
            _ => match change(self.recording, edit) {
                Ok(()) => self.recording = None,
                Err(why) => self.issue = Some(why),
            },
        }
    }
}

/// Commit to the profile before publishing. A failed change must leave both the
/// shortcuts and the displayed preset as they were.
fn change(recording: Option<&str>, edit: Edit) -> Result<(), String> {
    let failure = "Couldn’t save shortcuts.";
    let mut state = STATE.write().map_err(|_| failure)?;
    let mut next = state.config.clone();
    match edit {
        Edit::Preset(p) => next.preset = p,
        Edit::Reset => next.overrides.clear(),
        _ => {
            let Some(id) = recording else { return Ok(()) };
            let value = match edit {
                Edit::Restore => None,
                Edit::Disable => Some(Vec::new()),
                Edit::Bind(Some(key)) => {
                    if next.matches(id, key) {
                        return Ok(());
                    }
                    if crate::contributed::is_key(key) {
                        return Err(format!("{} is reserved.", crate::keys::label(&key)));
                    }
                    Some(vec![keybindings::format_hotkey(key)])
                }
                _ => return Err("Try a letter, number or symbol.".into()),
            };
            if !next.set_override(id, value) {
                return Err("Try a letter, number or symbol.".into());
            }
        }
    }
    if let Some(problem) = next.conflict(&state.config) {
        return Err(problem.describe(|key| crate::keys::label(&key)));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = &state.profile {
        inbox_server::agents::replace_keybindings(dir, &state.config, &next).map_err(|_| failure)?;
    }
    state.config = next;
    Ok(())
}
