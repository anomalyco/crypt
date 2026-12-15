//! One set of choices for native menus and for the in-window menu on Linux and the web.
//! A menu owns its callback, including the exact message or selection it was opened on.

use rune::{Cx, El, PopupAnchor, PopupItem, Tx};
use rune_kit::{Kit, MenuItem};

use crate::app::App;

#[derive(Default)]
pub struct Menu {
    entries: Vec<Entry>,
}

enum Entry {
    Choice(PopupItem, Option<String>),
    Separator,
}

type Pick = Box<dyn FnOnce(&mut App, Option<&str>, &mut Tx)>;

pub(crate) struct Open {
    menu: Menu,
    anchor: PopupAnchor,
    pick: Pick,
}

impl Menu {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn item(mut self, item: PopupItem) -> Self {
        self.entries.push(Entry::Choice(item, None));
        self
    }

    pub fn bound(mut self, mut item: PopupItem, key: Option<inbox_core::Hotkey>) -> Self {
        let Some(key) = key else { return self.item(item) };
        if let Some(sc) = crate::keys::shortcut_of(key).and_then(|name| name.parse::<rune::Shortcut>().ok()) {
            item = item.key_equivalent(sc);
        }
        self.entries.push(Entry::Choice(item, Some(crate::keys::label(&key))));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Separator);
        self
    }

    pub(crate) fn open(self, tx: &mut Tx, anchor: PopupAnchor, pick: impl FnOnce(&mut App, Option<&str>, &mut Tx) + 'static) -> Option<Open> {
        if rune::popup_menu_supported() {
            let mut menu = rune::PopupMenu::new();
            for row in self.entries {
                menu = match row {
                    Entry::Choice(item, _) => menu.item(item),
                    Entry::Separator => menu.separator(),
                };
            }
            tx.popup_menu(menu, anchor, pick);
            return None;
        }
        self.entries.iter().any(|e| matches!(e, Entry::Choice(..))).then(|| Open { menu: self, anchor, pick: Box::new(pick) })
    }
}

impl Open {
    pub fn mount(&self, cx: &Cx<App>, kit: &Kit, layer: &mut Vec<El>, width: f32, height: f32) {
        let (x, y) = match &self.anchor {
            PopupAnchor::Point(x, y) => (*x, *y),
            // A command can ask for confirmation without a visible trigger.
            PopupAnchor::Key(key) => cx.window_layout(key).map_or((width / 2.0, height / 2.0), |[x, y, _, h]| (x, y + h + 4.0)),
        };
        let checks = self.menu.entries.iter().any(|e| matches!(e, Entry::Choice(i, _) if i.is_checked()));
        // Kit's menu takes its minimum width even when every label would truncate.
        // Include the two insets, shortcut gap and the check column before fitting it.
        let measure = |s: &str, font| rune::text::measure(s, &[], font, None).0.ceil();
        let mut wide = 156.0_f32;
        for row in &self.menu.entries {
            if let Entry::Choice(item, shortcut) = row {
                let key = shortcut.as_deref().map_or(0.0, |s| measure(s, kit.ty.small_medium) + 8.0);
                wide = wide.max(measure(item.title(), kit.ty.text_small_medium) + 32.0 + key);
            }
        }
        let wide = (wide + if checks { 24.0 } else { 0.0 }).min((width - 16.0).max(0.0));
        let mut menu = rune_kit::Menu::new("choices").standard().min_width(wide).at(x, y).open(true)
            .on_close(|s: &mut App| s.popup = None);
        for row in &self.menu.entries {
            let Entry::Choice(item, shortcut) = row else {
                menu = menu.separator();
                continue;
            };
            let mut choice = MenuItem::new(item.title()).disabled(!item.is_enabled());
            if checks {
                choice = choice.checked(item.is_checked());
            }
            if let Some(key) = shortcut {
                choice = choice.shortcut(key);
            }
            let id = item.id().to_owned();
            menu = menu.item(choice.on_select_tx(move |s: &mut App, tx| {
                if let Some(open) = s.popup.take() {
                    (open.pick)(s, Some(&id), tx);
                }
            }));
        }
        menu.build(kit, layer);
    }
}
