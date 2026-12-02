//! What a person chose: a preset plus their changes to it, and the appearance. Stored as that,
//! never as a resolved layout, so a preset that improves reaches everyone who didn't change it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::views::{Density, PresetChanges, PresetId, ReaderPosition, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follows the system's light or dark setting.
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }

    /// Whether to draw dark, given the system's setting.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }
}

/// What the Dock badge counts (Superhuman's choices: high priority unread, unread, off).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Badge {
    /// Important's unread conversations: the number its tab and the menu bar item show. The default.
    #[default]
    Important,
    /// Every inbox's unread conversations.
    #[serde(rename = "all_unread")]
    All,
    Off,
}

impl Badge {
    pub fn from_flags(enabled: bool, all: bool) -> Self {
        match (enabled, all) {
            (false, _) => Badge::Off,
            (true, true) => Badge::All,
            (true, false) => Badge::Important,
        }
    }

    pub const ALL: [Badge; 3] = [Badge::Important, Badge::All, Badge::Off];

    pub fn name(self) -> &'static str {
        match self {
            Badge::Important => "Important",
            Badge::All => "All unread",
            Badge::Off => "Off",
        }
    }
}

/// The colour that marks unread mail, keyboard focus and selected text. Each has its own tuning
/// for light and dark in the client; `Ink` is the neutral one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Indigo,
    Blue,
    Teal,
    Green,
    Amber,
    Vermilion,
    Rose,
    Violet,
    Ink,
}

impl Accent {
    pub const ALL: [Accent; 9] =
        [Accent::Indigo, Accent::Blue, Accent::Teal, Accent::Green, Accent::Amber, Accent::Vermilion, Accent::Rose, Accent::Violet, Accent::Ink];

    pub fn name(self) -> &'static str {
        match self {
            Accent::Indigo => "Indigo",
            Accent::Blue => "Blue",
            Accent::Teal => "Teal",
            Accent::Green => "Green",
            Accent::Amber => "Amber",
            Accent::Vermilion => "Vermilion",
            Accent::Rose => "Rose",
            Accent::Violet => "Violet",
            Accent::Ink => "Ink",
        }
    }
}

/// The built-in themes: surfaces, greys and an accent tuned together, each in light and dark (the
/// client has the numbers). A person's own theme files extend one of them (`crate::themes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Theme {
    /// Cool slate greys and a sky blue, the shape of Superhuman's classic themes: the default.
    #[default]
    #[serde(rename = "slate")]
    Slate,
    /// OpenCode's own neutral greys and blue.
    #[serde(rename = "opencode")]
    OpenCode,
}

impl Theme {
    pub const ALL: [Theme; 2] = [Theme::Slate, Theme::OpenCode];

    /// Its id in settings, files and controls.
    pub fn id(self) -> &'static str {
        match self {
            Theme::Slate => "slate",
            Theme::OpenCode => "opencode",
        }
    }

    pub fn from_id(id: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.id() == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Theme::Slate => "Slate",
            Theme::OpenCode => "OpenCode",
        }
    }

    /// The accent the theme comes with.
    pub fn accent(self) -> Accent {
        match self {
            Theme::Slate | Theme::OpenCode => Accent::Blue,
        }
    }
}

/// The theme chosen: a built-in's id, or a user theme's (its file's name without `.json`). One
/// that names a file no longer there reads as the default until it's back.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ThemeId(pub String);

impl Default for ThemeId {
    fn default() -> Self {
        ThemeId::of(Theme::default())
    }
}

impl ThemeId {
    pub fn of(t: Theme) -> ThemeId {
        ThemeId(t.id().to_owned())
    }
    /// The built-in it names, if it names one.
    pub fn built_in(&self) -> Option<Theme> {
        Theme::from_id(&self.0)
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How large everything is drawn: type, rows and controls together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Smaller,
    #[default]
    Default,
    Larger,
    Largest,
}

impl TextSize {
    pub const ALL: [TextSize; 4] = [TextSize::Smaller, TextSize::Default, TextSize::Larger, TextSize::Largest];

    /// The scale, 1 at the default size.
    pub fn scale(self) -> f32 {
        match self {
            TextSize::Smaller => 0.9,
            TextSize::Default => 1.0,
            TextSize::Larger => 1.1,
            TextSize::Largest => 1.25,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TextSize::Smaller => "90%",
            TextSize::Default => "100%",
            TextSize::Larger => "110%",
            TextSize::Largest => "125%",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "version")]
    pub version: u32,
    /// A layout no longer offered (Classic, List, Triage), saved by an earlier build, reads as
    /// Column: nobody lands in a layout they can't choose or leave.
    #[serde(default, deserialize_with = "offered_preset")]
    pub preset: PresetId,
    /// The person's changes, per preset; a preset they never changed has no entry.
    #[serde(default)]
    pub changes: BTreeMap<PresetId, PresetChanges>,
    #[serde(default)]
    pub appearance: Appearance,
    /// The colours; a profile from before themes has none stored, and reads as the default
    /// (`adopt_themes`).
    #[serde(default)]
    pub theme: ThemeId,
    #[serde(default = "theme_accent")]
    pub accent: Accent,
    #[serde(default)]
    pub text_size: TextSize,
    /// The composer marks misspelled words (the system's checker); on unless turned off.
    #[serde(default = "on")]
    pub spellcheck: bool,
    /// A signature per send-as address (lowercased), put under what's written.
    #[serde(default)]
    pub signatures: BTreeMap<String, Signature>,
    /// Load remote images in formatted mail automatically (trackers, Spam and suspicious mail
    /// stay blocked); on by default.
    #[serde(default = "on")]
    pub auto_images: bool,
    /// Senders (addresses, lowercased) whose pictures show without asking when `auto_images` is off.
    #[serde(default)]
    pub trusted_senders: std::collections::BTreeSet<String>,
    /// Saved replies, put in a message with ";" and their name, or from ⌘K (the app's snippets.rs).
    #[serde(default)]
    pub snippets: Vec<Snippet>,
    /// The morning brief's line over the inbox ("Since last night: …"); off unless turned on. A
    /// profile from before it was a choice has none stored, and reads as off.
    #[serde(default)]
    pub morning_brief: bool,
    /// How a conversation between people reads: as turns (each person's own words under their
    /// face and name) or as the classic stack of messages. Turns unless chosen otherwise.
    #[serde(default)]
    pub reader: ReaderStyle,
    /// What the side pane shows in the list view: what needs the person, their connections, the
    /// person a conversation is with, or nothing. Needs you unless chosen otherwise.
    #[serde(default)]
    pub side_pane: SidePane,
    /// People's pictures from the Mac's Contacts beside their names (macOS asks once, when it's
    /// turned on); off by default.
    #[serde(default)]
    pub contact_pictures: bool,
    /// People's pictures from Gravatar (it's told whose mail is read); off by default.
    #[serde(default)]
    pub gravatar: bool,
}

/// How a conversation between people reads (Settings › Inbox › Conversations).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReaderStyle {
    /// Each person's own words under their face and name, a run from one person as one turn.
    #[default]
    Turns,
    /// Every message with its header, earlier ones folded to a line.
    Classic,
}

/// What the side pane shows in the list view (Settings › Appearance › Side pane); the reader
/// always shows the person the conversation is with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidePane {
    /// What's waiting on the person: sign-ins, replies owed, reminders back today, sending.
    #[default]
    Needs,
    /// The accounts' sync state and the agents and clients connected.
    Connections,
    /// The person the cursor's conversation is with, their files and recent conversations.
    Person,
    /// No pane in the list view: the list takes the width.
    Off,
}

impl SidePane {
    pub const ALL: [SidePane; 4] = [SidePane::Needs, SidePane::Connections, SidePane::Person, SidePane::Off];

    /// Its name in Settings and the command menu.
    pub fn name(self) -> &'static str {
        match self {
            SidePane::Needs => "Needs you",
            SidePane::Connections => "Connections",
            SidePane::Person => "Person",
            SidePane::Off => "Off",
        }
    }
}

/// A saved reply: its name, as typed after ";", and what it says ({first name} and {name} are
/// the person written to).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Snippet {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub text: String,
}

/// A signature's text; the conventional "-- " line always goes above it. (A "dashes" field
/// in settings saved by round 5 is ignored.)
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Signature {
    #[serde(default)]
    pub text: String,
    /// Gmail's own signature for the address was offered as its starting text (once: an emptied
    /// signature stays empty).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gmail_offered: bool,
}

impl Signature {
    /// What goes under the person's words: a blank line, "-- ", the text. Empty with no text.
    pub fn block(&self) -> String {
        let t = self.text.trim_end();
        if t.trim().is_empty() { String::new() } else { format!("\n\n-- \n{t}") }
    }
}

fn on() -> bool {
    true
}

fn offered_preset<'de, D: serde::Deserializer<'de>>(d: D) -> Result<PresetId, D::Error> {
    Ok(match PresetId::deserialize(d)? {
        PresetId::Classic | PresetId::List | PresetId::Triage => PresetId::Column,
        p => p,
    })
}

fn version() -> u32 {
    1
}

/// The default theme's accent: the accent of a profile that never chose one.
fn theme_accent() -> Accent {
    Theme::default().accent()
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: version(),
            preset: PresetId::default(),
            changes: BTreeMap::new(),
            appearance: Appearance::default(),
            theme: ThemeId::default(),
            accent: theme_accent(),
            text_size: TextSize::default(),
            spellcheck: true,
            signatures: BTreeMap::new(),
            auto_images: true,
            trusted_senders: std::collections::BTreeSet::new(),
            snippets: Vec::new(),
            morning_brief: false,
            reader: ReaderStyle::Turns,
            side_pane: SidePane::Needs,
            contact_pictures: false,
            gravatar: false,
        }
    }
}

impl Settings {
    /// The signature for a send-as address, if it has one with text.
    pub fn signature(&self, address: &str) -> Option<&Signature> {
        self.signatures.get(&address.trim().to_lowercase()).filter(|s| !s.text.trim().is_empty())
    }

    /// Sets an address's signature; an empty one goes.
    pub fn set_signature(&mut self, address: &str, s: Signature) {
        let key = address.trim().to_lowercase();
        if s == Signature::default() {
            self.signatures.remove(&key);
        } else {
            self.signatures.insert(key, s);
        }
    }

    pub fn view(&self) -> View {
        View::resolve(self.preset, self.changes.get(&self.preset))
    }

    /// No changes to the current preset.
    pub fn is_preset_default(&self) -> bool {
        !self.changes.contains_key(&self.preset)
    }

    /// The appearance as it comes: following the system, in the default theme with its accent,
    /// the default text size and the layout's own density.
    pub fn is_appearance_default(&self) -> bool {
        self.appearance == Appearance::default()
            && self.theme == ThemeId::default()
            && self.accent == theme_accent()
            && self.text_size == TextSize::default()
            && self.changes.get(&self.preset).is_none_or(|c| c.density.is_none())
    }

    /// Picks a theme, and the accent it comes with (a built-in's own, or the one its file names).
    pub fn set_theme(&mut self, theme: ThemeId, accent: Accent) {
        self.theme = theme;
        self.accent = accent;
    }

    /// Settings saved before themes (no `theme` kept): they open in the default theme, and the old
    /// default accent (Indigo) moves to the theme's own. An accent the person chose stays.
    pub fn adopt_themes(&mut self) {
        self.theme = ThemeId::default();
        if self.accent == Accent::Indigo {
            self.accent = theme_accent();
        }
    }

    /// Puts the appearance back: mode, theme and its accent, text size, and the layout's density.
    pub fn reset_appearance(&mut self) {
        self.appearance = Appearance::default();
        self.theme = ThemeId::default();
        self.accent = theme_accent();
        self.text_size = TextSize::default();
        self.change(|c| c.density = None);
    }

    /// Changes the current preset, keeping only what differs from it so the diff stays minimal.
    fn change(&mut self, f: impl FnOnce(&mut PresetChanges)) {
        let spec = self.preset.spec();
        let mut c = self.changes.get(&self.preset).copied().unwrap_or_default();
        f(&mut c);
        if c.density == Some(spec.density) {
            c.density = None;
        }
        if c.reader == Some(spec.reader) || c.reader.is_some_and(|r| !spec.readers.contains(&r)) {
            c.reader = None;
        }
        if c.navigator == Some(spec.navigator) {
            c.navigator = None;
        }
        if c.is_empty() {
            self.changes.remove(&self.preset);
        } else {
            self.changes.insert(self.preset, c);
        }
    }

    pub fn set_density(&mut self, d: Density) {
        self.change(|c| c.density = Some(d));
    }

    pub fn set_reader(&mut self, r: ReaderPosition) {
        self.change(|c| c.reader = Some(r));
    }

    pub fn set_navigator(&mut self, on: bool) {
        self.change(|c| c.navigator = Some(on));
    }

    pub fn reset_preset(&mut self) {
        self.changes.remove(&self.preset);
    }
}
