//! Settings › Snippets' changes (parts/snippets.rs): the list is the settings', kept with them.

use inbox_core::Snippet;

use super::{Effects, Mail};

impl Mail {
    /// The snippets as they are now, kept as every setting is.
    pub fn set_snippets(&mut self, snippets: Vec<Snippet>) -> Effects {
        let mut fx = Effects::new();
        if self.settings.snippets != snippets {
            self.settings.snippets = snippets;
            self.look_changed(&mut fx);
        }
        fx
    }
}
