//! Draft with OpenCode's requests (crate::write): ⌘J and the change line ask the engine, and
//! its answer goes into the open draft. A child of app.rs, so it reaches the composer and the
//! engine as the app's own code does.

use inbox_api::{Answer, Fault};
use rune::Tx;

use super::App;
use crate::backend::Pending;
use crate::compose::Field as ComposeField;
use crate::host::Host;
use crate::write::{self, Act, Start};

impl App {
    /// What the person did (Event::Write, through ComposeAct::Write).
    pub(super) fn write(&mut self, act: Act, tx: Option<&mut Tx>) {
        match act {
            Act::Start => match write::start(&mut self.composer) {
                Start::Ask(r) => self.write_ask(r),
                Start::Field => self.write_field(tx),
                Start::Nothing => {}
            },
            Act::Change => {
                if let Some(r) = write::change(&mut self.composer) {
                    self.write_ask(r);
                }
            }
            Act::Again => {
                if let Some(r) = write::again(&mut self.composer) {
                    self.write_ask(r);
                }
            }
            Act::Step(redo) => {
                write::step(&mut self.composer, redo);
            }
            Act::Close => {
                write::close(&mut self.composer);
                self.composer.focus(ComposeField::Body);
                if let Some(tx) = tx {
                    self.compose_moving(tx.clock());
                    tx.focus(crate::parts::compose::BODY_KEY.to_owned(), true);
                }
            }
        }
    }

    fn write_ask(&mut self, r: write::Request) {
        let id = self.submit(r.command(), Pending::Write);
        write::asked(&mut self.composer, r, id);
    }

    /// The keys to the change line, off the composer's fields.
    fn write_field(&mut self, tx: Option<&mut Tx>) {
        for f in [ComposeField::To, ComposeField::Cc, ComposeField::Bcc, ComposeField::Subject, ComposeField::Body, ComposeField::Quote] {
            self.composer.edit(f).focused = false;
        }
        self.composer.writer.field.focused = true;
        if let Some(tx) = tx {
            self.compose_moving(tx.clock());
            tx.focus(write::FIELD_KEY.to_owned(), true);
        }
    }

    /// Scenes: the demo's conversation of this subject open, after connecting to this Mac's
    /// OpenCode when `connect` (the registration XDG_STATE_HOME names: a stand-in in proofs;
    /// up to three seconds for its answer).
    pub(crate) fn write_scene(&mut self, subject: &str, connect: bool) {
        let started = std::time::Instant::now();
        let id = if connect { self.submit(inbox_api::Command::ConnectOpenCode { address: None, password: None }, Pending::OpenCode) } else { None };
        while id.is_some_and(|id| self.pending.contains_key(&id)) && started.elapsed() < std::time::Duration::from_secs(3) {
            self.drain(0.0, None);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let key = self.mail.list().held().iter().find_map(|r| match r {
            inbox_api::Row::Thread(t) | inbox_api::Row::Member { row: t, .. } if t.facts.subject == subject => Some(t.key.clone()),
            _ => None,
        });
        if let Some(key) = key {
            self.step(crate::mail::Event::Activate(crate::mail::Item::Thread(key)));
        }
    }

    /// The engine's answer (Pending::Write).
    pub(super) fn write_answer(&mut self, id: u64, result: Result<Answer, Fault>) {
        write::answer(&mut self.composer, id, result);
    }
}
