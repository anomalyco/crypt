//! Save a personal calendar snapshot of the displayed agenda. The menu and
//! file picker keep the rows they opened on, even if a refresh lands meanwhile.
use super::*;
use crate::mail::agenda::Export;
use inbox_api::AgendaItem;

impl App {
    pub(super) fn export_agenda(&mut self, how: Export, tx: &mut Tx) {
        let Some((items, at, first)) = self.mail.agenda_selection() else { return };
        let Some(item) = items.get(at) else { return };
        match how {
            Export::Choose if items.len() > 1 => {
                let menu = crate::popup::Menu::new()
                    .item(rune::PopupItem::new("item", "Save selected item as .ics…"))
                    .item(rune::PopupItem::new("shown", format!("Save {} items as .ics…", items.len())));
                let shown = items.to_vec();
                self.popup_menu(tx, menu, "agenda-export", move |s: &mut App, picked, tx| match picked {
                    Some("item") => s.calendar_file(std::slice::from_ref(&shown[at]), first, tx),
                    Some("shown") => s.calendar_file(&shown, first, tx),
                    _ => {}
                });
            }
            Export::Shown => self.calendar_file(&items.to_vec(), first, tx),
            Export::Item | Export::Choose => self.calendar_file(&[item.clone()], first, tx),
        }
    }

    fn calendar_file(&mut self, items: &[AgendaItem], first: i64, tx: &mut Tx) {
        let clock = self.mail.clock();
        let name = if let [item] = items {
            let title = if item.title.trim().is_empty() { "Event" } else { &item.title };
            crate::mail::files::safe_file_name(&format!("{title}.ics"))
        } else {
            let d = clock.civil(first);
            format!("Agenda {:04}-{:02}-{:02}.ics", d.year, d.month, d.day)
        };
        let Ok(text) = inbox_api::agenda_icalendar(items, clock.now_ms) else {
            self.calendar_result(false, tx.clock(), Some(tx));
            return;
        };
        #[cfg(target_arch = "wasm32")]
        if !crate::web::download_calendar(&text, &name) {
            self.calendar_result(false, tx.clock(), Some(tx));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let options = rune::FileDialogOptions {
                title: "Save Calendar File".to_owned(), directory: dirs_downloads(), file_name: Some(name), filters: Vec::new(),
            }.filter("Calendar", &["ics"]);
            tx.save_file(options, move |s: &mut App, result: rune::FileDialogResult, tx: &mut Tx| match result {
                Ok(Some(to)) => s.write_calendar(to, text, tx),
                Ok(None) => {}
                Err(_) => s.calendar_result(false, tx.clock(), Some(tx)),
            });
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write_calendar(&mut self, to: std::path::PathBuf, text: String, tx: &mut Tx) {
        let (done, wake) = (self.carried.0.clone(), self.wake_up());
        let started = std::thread::Builder::new().name("inbox-calendar".into()).spawn(move || {
            let _gone = done.send(Carried::Calendar(save(&to, &text).is_ok()));
            wake();
        });
        if started.is_err() {
            self.calendar_result(false, tx.clock(), Some(tx));
        }
    }

    pub(super) fn calendar_result(&mut self, saved: bool, now: f64, tx: Option<&mut Tx>) {
        let (kind, text) = if saved {
            (NoticeKind::Info, "Calendar file saved")
        } else {
            (NoticeKind::Failed, "Couldn’t save the calendar file.")
        };
        let fx = self.mail.compose_late_notice(kind, text.into(), None, UndoRef::None, crate::mail::PLAIN_SECS, now);
        self.run(fx, tx);
    }
}

/// Leave an existing file intact on any write failure.
#[cfg(not(target_arch = "wasm32"))]
fn save(to: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut temp = tempfile::NamedTempFile::new_in(to.parent().ok_or(std::io::ErrorKind::InvalidInput)?)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(to)?;
    Ok(())
}
