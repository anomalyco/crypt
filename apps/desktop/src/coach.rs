//! The coach in the first minutes: which basic key to teach next, on the person's own mail, and
//! how far through it they are. It holds the state only, no clock of its own (the app passes the
//! time in) and nothing drawn (parts::coach draws the bar): a press counts only when it is the
//! one the lesson asks for next, so the keys come in order, one at a time, and a finished lesson
//! stays HOLD_SECS, all its keys filled, before the next.

use crate::mail::Event;

/// One key of a lesson: what the bar shows as a keycap and what it reads from the person's
/// events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Down,
    Up,
    Open,
    Back,
    Done,
    Undo,
    Commands,
}

impl Press {
    /// Its keycap: "J", "K", "Return", "Esc", "E", "Z", "⌘K".
    pub fn cap(self) -> &'static str {
        match self {
            Press::Down => "J",
            Press::Up => "K",
            Press::Open => if cfg!(target_os = "macos") { "Return" } else { "Enter" },
            Press::Back => "Esc",
            Press::Done => "E",
            Press::Undo => "Z",
            Press::Commands => if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" },
        }
    }

    /// Whether the person's event is this press: a step down the list by J, a step up by K,
    /// opening the cursor's conversation by Return or a click, back to the list by Esc, marking
    /// it done by E (from the cursor or a row), undo by Z, and the command menu by ⌘K. Nothing
    /// else.
    pub fn is(self, e: &Event) -> bool {
        match self {
            Press::Down => matches!(e, Event::Move(1)),
            Press::Up => matches!(e, Event::Move(-1)),
            Press::Open => matches!(e, Event::OpenCursor | Event::Activate(_)),
            Press::Back => matches!(e, Event::Back),
            Press::Done => matches!(e, Event::Archive | Event::ArchiveItem(_)),
            Press::Undo => matches!(e, Event::Undo),
            Press::Commands => matches!(e, Event::ToggleCommands),
        }
    }
}

/// One lesson: its sentence and the presses it asks for, in order.
pub struct Lesson {
    pub words: &'static str,
    pub presses: &'static [Press],
}

/// The lessons, in order: moving, opening, going back, marking done and undoing it, and the
/// command menu.
pub const LESSONS: [Lesson; 5] = [
    Lesson { words: crate::words::COACH_MOVE, presses: &[Press::Down, Press::Up] },
    Lesson { words: crate::words::COACH_OPEN, presses: &[Press::Open] },
    Lesson { words: crate::words::COACH_BACK, presses: &[Press::Back] },
    Lesson { words: crate::words::COACH_DONE, presses: &[Press::Done, Press::Undo] },
    Lesson { words: crate::words::COACH_COMMANDS, presses: &[Press::Commands] },
];

/// How long a finished lesson stays (seconds), all its keys filled, before the next comes.
pub const HOLD_SECS: f64 = 0.2;

/// How long the closing line stays (seconds) before the bar goes.
pub const END_SECS: f64 = 4.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coach {
    /// The lesson it's on; LESSONS.len() once all are done (the closing line).
    pub lesson: usize,
    /// How many of that lesson's presses are done.
    pub pressed: usize,
    /// When the shown lesson's last press counted (the app's clock, seconds); the next lesson
    /// comes HOLD_SECS later.
    pub done_at: Option<f64>,
    /// When the closing line first showed (the app's clock, seconds).
    pub ended_at: Option<f64>,
    /// The closing line has gone and the offer to open email links in Crypt shows; the app sets
    /// it and the bar shows the offer while it's true.
    pub offering: bool,
}

impl Coach {
    /// A new coach: the first lesson, nothing pressed, no closing line.
    pub fn new() -> Coach {
        Coach::default()
    }

    /// The lesson showing, None once all are done.
    pub fn current(&self) -> Option<&'static Lesson> {
        LESSONS.get(self.lesson)
    }

    /// All lessons done (the closing line shows).
    pub fn finished(&self) -> bool {
        self.lesson >= LESSONS.len()
    }

    /// An event the person caused, at `now` (the app's clock, seconds): when it is the next press
    /// the lesson asks for, it counts. Its last press fills all the lesson's keys and holds it
    /// HOLD_SECS, the next lesson coming from `tick`. Any other event, and any while it holds,
    /// changes nothing. Returns whether anything changed.
    pub fn saw(&mut self, e: &Event, now: f64) -> bool {
        if self.done_at.is_some() {
            return false;
        }
        let Some(lesson) = self.current() else { return false };
        if !lesson.presses.get(self.pressed).is_some_and(|p| p.is(e)) {
            return false;
        }
        self.pressed += 1;
        if self.pressed == lesson.presses.len() {
            self.done_at = Some(now);
        }
        true
    }

    /// Moves on once a finished lesson has stayed HOLD_SECS: the next lesson, or the closing
    /// line, whose time starts now. Returns whether it moved.
    pub fn tick(&mut self, now: f64) -> bool {
        if !self.done_at.is_some_and(|at| now - at >= HOLD_SECS) {
            return false;
        }
        self.lesson += 1;
        self.pressed = 0;
        self.done_at = None;
        if self.finished() {
            self.ended_at = Some(now);
        }
        true
    }

    /// The closing line has stayed END_SECS: the bar goes.
    pub fn over(&self, now: f64) -> bool {
        self.ended_at.is_some_and(|at| now - at >= END_SECS)
    }
}
