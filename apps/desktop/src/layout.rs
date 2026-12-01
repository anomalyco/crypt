//! A layout is data: which preset it reads, how its reader is set, what its rows show on the
//! cursor and how wide its list runs. The parts that genuinely differ (each layout's shell,
//! row template, headings and navigation) dispatch on [`Layout`]; everything else is shared.

use crate::mail::Mail;
use rune::TextStyle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layout {
    /// One centred column of well-set type; people first, stacks below.
    Column,
}

impl Layout {
    /// Column, the one desktop layout: a preset saved as Runway, Editorial or Shelf opens in it.
    pub fn of(_mail: &Mail) -> Layout {
        Layout::Column
    }

    pub fn reader(self) -> ReaderLook {
        match self {
            Layout::Column => ReaderLook {
                // Superhuman's subject: 21 px on 32 px lines, regular weight (live spec 2.2).
                title: TextStyle::new(21.0, 400.0).lh(32.0),
                body: TextStyle::new(16.0, 400.0).lh(26.0),
                sender: TextStyle::new(14.5, 600.0).lh(21.0),
                measure: 548.0,
                top: 20.0,
                title_in_band: false,
            },
        }
    }
}

impl Layout {
    /// The Feed's reading layout: an issue set to be read, a size up and a measure wider.
    pub fn feed(self) -> ReaderLook {
        ReaderLook { title: TextStyle::new(28.0, 600.0).lh(35.0).tracking(-0.3), body: TextStyle::new(17.0, 400.0).lh(28.0), measure: 600.0, top: 28.0, ..self.reader() }
    }
}

/// How the layout sets a conversation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReaderLook {
    pub title: TextStyle,
    pub body: TextStyle,
    pub sender: TextStyle,
    /// The body's measure, about 70 characters.
    pub measure: f32,
    /// Space above the title.
    pub top: f32,
    /// The subject is in the window's band (short windows, the frame's): the page leaves its
    /// title out.
    pub title_in_band: bool,
}
