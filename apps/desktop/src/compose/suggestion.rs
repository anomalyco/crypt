//! A session's one chosen folder. Only a specific promise in a new message asks for
//! a lookup; the draft, the folder's contents and even misses are never indexed.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use rustix::fd::OwnedFd;
#[cfg(unix)]
use rustix::fs::{self, AtFlags, Dir, FileType, OFlags, Stat};

use super::{Composer, MAX_CARRIED, Mode, mentions_attachment, mime_of, now_ms, shown_name};

const LIMIT: usize = 256;
const RECENT: i64 = 48 * 60 * 60;

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).map(str::to_lowercase).collect()
}

// The subject names the document; the writer must independently name it in an
// attachment sentence. Don't infer intent from quoted mail, a signature or "attached" alone.
fn request(c: &Composer) -> Option<Vec<String>> {
    let d = c.draft.as_ref()?;
    if d.mode != Mode::New || !d.fields.attachments.is_empty() || c.subject.text.len() > 128 || c.body.text.len() > 8192 {
        return None;
    }
    let body = &c.body.text[..c.words_end()];
    if !mentions_attachment(body) {
        return None;
    }
    let mut subject = words(&c.subject.text);
    let named = subject.iter()
        .filter(|w| w.len() >= 3 && !matches!(w.as_str(), "the" | "and" | "for" | "your" | "our" | "file" | "attachment"))
        .collect::<std::collections::HashSet<_>>();
    if named.len() < 2 || subject.len() > 8 {
        return None;
    }
    let matches = body.lines().filter(|l| !l.trim_start().starts_with('>')).flat_map(|l| l.split(['.', '!', '?'])).any(|sentence| {
        let line = words(sentence);
        let Some(prefix) = line.strip_suffix(subject.as_slice()) else { return false };
        let prefix: Vec<_> = prefix.iter().map(String::as_str).collect();
        let prefix = prefix.strip_suffix(&["the"]).unwrap_or(&prefix);
        matches!(prefix,
            ["attached" | "enclosed", "is" | "are"] | ["attached" | "attaching" | "enclosed"]
            | ["i", "ve" | "have", "attached"] | ["i", "m" | "am", "attaching"]
            | ["please", "find" | "see", "attached"])
    });
    subject.sort();
    matches.then_some(subject)
}

#[derive(Clone)]
pub(crate) struct Folder {
    pub name: String,
    path: PathBuf,
    identity: (u64, u64),
}

#[cfg(unix)]
type Directory = OwnedFd;
#[cfg(windows)]
use inbox_platform::local_files::Directory;

// Resolve every component relative to a directory we already hold. A symlink
// anywhere in the chosen path, including a later replacement, fails closed.
#[cfg(unix)]
fn directory(path: &Path) -> Option<Directory> {
    use std::path::Component;

    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let mut components = path.components();
    if components.next()? != Component::RootDir { return None }
    let mut dir = fs::open("/", flags, fs::Mode::empty()).ok()?;
    for part in components {
        let Component::Normal(name) = part else { return None };
        dir = fs::openat(&dir, name, flags, fs::Mode::empty()).ok()?;
    }
    Some(dir)
}

#[cfg(windows)]
fn directory(path: &Path) -> Option<Directory> {
    Directory::open(path)
}

#[cfg(unix)]
fn stamp(dir: &Directory) -> Option<((u64, u64), (i64, i64))> {
    let m = fs::fstat(dir).ok()?;
    Some(((m.st_dev as u64, m.st_ino as u64), (m.st_mtime as i64, m.st_mtime_nsec as i64)))
}

#[cfg(windows)]
fn stamp(dir: &Directory) -> Option<((u64, u64), i64)> {
    dir.stamp()
}

impl Folder {
    fn choose(path: PathBuf) -> Option<Self> {
        let name = shown_name(path.file_name()?.to_str()?);
        let identity = stamp(&directory(&path)?)?.0;
        Some(Self { name, path, identity })
    }

    // A partial directory is ambiguous too. Only inspect metadata for plausible
    // names, without reading any document or requesting a thumbnail.
    fn find(&self, subject: &[String]) -> Option<(Candidate, Directory)> {
        let dir = directory(&self.path)?;
        let start = stamp(&dir)?;
        if self.identity != start.0 { return None }
        let mut found = None;
        #[cfg(unix)]
        let entries = Dir::read_from(&dir).ok()?;
        #[cfg(windows)]
        let entries = std::fs::read_dir(&dir.path).ok()?;
        for (n, entry) in entries.enumerate() {
            if n >= LIMIT { return None }
            let entry = entry.ok()?;
            let raw = entry.file_name();
            #[cfg(unix)]
            let Ok(name) = raw.to_str() else { continue };
            #[cfg(windows)]
            let Some(name) = raw.to_str() else { continue };
            if name.starts_with('.') { continue }
            let Some((stem, ext)) = name.rsplit_once('.') else { continue };
            if !matches!(ext.to_ascii_lowercase().as_str(), "pdf" | "doc" | "docx" | "pages" | "xls" | "xlsx" | "csv" | "numbers" | "ppt" | "pptx" | "key") { continue }
            let mut tokens = words(stem);
            if !subject.iter().all(|word| tokens.contains(word)) { continue }
            #[cfg(unix)]
            let candidate = Candidate::from_stat(name, &fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).ok()?);
            #[cfg(windows)]
            let candidate = Candidate::from_handle(name, &dir.document(name, false)?);
            let Some(file) = candidate else { continue };
            tokens.sort();
            // Another version (even "… (1).pdf") is reason to leave it to the picker.
            if found.is_some() || tokens != subject || shown_name(name) != name { return None }
            found = Some(file);
        }
        if start != stamp(&dir)? { return None }
        Some((found?, dir))
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct Candidate {
    pub name: String,
    identity: (u64, u64),
    bytes: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Candidate {
    #[cfg(windows)]
    fn from_handle(name: &str, file: &File) -> Option<Self> {
        let m = inbox_platform::local_files::info(file, false)?;
        if !(1..=MAX_CARRIED).contains(&m.size) { return None }
        // FILETIME counts 100 ns ticks from 1601. Keep subsecond precision when
        // checking a file again, even when the display only needs its age.
        let unix = |ticks: i64| (ticks / 10_000_000 - 11_644_473_600, ticks % 10_000_000 * 100);
        let modified = unix(m.modified);
        if !(0..RECENT).contains(&(now_ms() / 1000).saturating_sub(modified.0)) { return None }
        Some(Self {
            name: name.to_owned(),
            identity: m.identity,
            bytes: m.size,
            modified,
            changed: unix(m.changed),
        })
    }

    #[cfg(unix)]
    fn from_stat(name: &str, m: &Stat) -> Option<Self> {
        if !FileType::from_raw_mode(m.st_mode).is_file() || m.st_nlink != 1 || !(1..=MAX_CARRIED).contains(&(m.st_size as u64)) { return None }
        let modified = (m.st_mtime as i64, m.st_mtime_nsec as i64);
        if !(0..RECENT).contains(&((now_ms() / 1000).saturating_sub(modified.0))) { return None }
        Some(Self {
            name: name.to_owned(),
            identity: (m.st_dev as u64, m.st_ino as u64),
            bytes: m.st_size as u64,
            modified,
            changed: (m.st_ctime as i64, m.st_ctime_nsec as i64),
        })
    }

    pub fn age(&self) -> String {
        match (now_ms() / 1000 - self.modified.0) / 60 {
            0 => "Just now".into(),
            m @ 1..60 => format!("{m} min ago"),
            m => format!("{} hr ago", m / 60),
        }
    }

    // Only after Attach. Recheck uniqueness and identity, then give the engine
    // the verified bytes, never a path it could reopen after a swap.
    fn read(&self, folder: &Folder, subject: &[String]) -> Option<Vec<u8>> {
        let (current, dir) = folder.find(subject)?;
        if &current != self { return None }
        #[cfg(unix)]
        let file = {
            let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
            File::from(fs::openat(&dir, self.name.as_str(), flags, fs::Mode::empty()).ok()?)
        };
        #[cfg(windows)]
        let file = dir.document(&self.name, true)?;
        #[cfg(windows)]
        let check = || Self::from_handle(&self.name, &file);
        #[cfg(unix)]
        let check = || Self::from_stat(&self.name, &fs::fstat(&file).ok()?);
        if check().as_ref() != Some(self) { return None }
        let mut bytes = Vec::with_capacity(self.bytes as usize);
        (&file).take(self.bytes + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 != self.bytes || check().as_ref() != Some(self) { return None }
        // The name could also have been replaced or become ambiguous during the copy.
        (folder.find(subject)?.0 == *self).then_some(bytes)
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Due(f64),
    Offered(Candidate, f64),
    Reading(Candidate),
    Attached,
    Dismissed,
}

enum Answer {
    Found(Candidate),
    Copy(Option<Vec<u8>>),
}

#[derive(Default)]
pub(crate) struct Suggestion {
    pub folder: Option<Folder>,
    choice: rune::Latest<Option<Folder>>,
    pub unavailable: bool,
    revision: Option<u64>,
    subject: Option<Vec<String>>,
    phase: Phase,
    work: rune::Latest<Answer>,
}

impl Suggestion {
    pub fn set_waker(&self, waker: rune::Waker) {
        self.choice.set_waker(waker.clone());
        self.work.set_waker(waker);
    }

    pub fn choosing(&self) -> bool {
        self.choice.is_pending()
    }

    pub fn choose(&mut self, path: PathBuf) {
        self.unavailable = false;
        self.choice.request(path, Folder::choose);
    }

    pub fn disable(&mut self) {
        self.choice.cancel();
        self.folder = None;
        self.unavailable = false;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.work.cancel();
        self.revision = None;
        self.subject = None;
        self.phase = Phase::Idle;
    }

    pub fn attached(&self) -> bool {
        matches!(self.phase, Phase::Attached)
    }

    pub fn reading(&self) -> bool {
        matches!(self.phase, Phase::Reading(_))
    }

    pub fn offered(&self) -> Option<&Candidate> {
        match &self.phase {
            Phase::Offered(file, _) | Phase::Reading(file) => Some(file),
            _ => None,
        }
    }
}

impl Composer {
    pub(crate) fn dismiss_suggestion(&mut self) {
        self.suggestion.reset();
        self.suggestion.phase = Phase::Dismissed;
        self.revision += 1;
    }

    pub(crate) fn accept_suggestion(&mut self, file: &Candidate, tx: &rune::Tx) {
        let Phase::Offered(shown, until) = &self.suggestion.phase else { return };
        let Some(folder) = self.suggestion.folder.clone() else { return };
        let Some(subject) = request(self) else { return };
        if shown != file || tx.clock() >= *until || self.suggestion.subject.as_ref() != Some(&subject) { return }
        self.save_if_dirty();
        self.suggestion.phase = Phase::Reading(file.clone());
        self.suggestion.work.request(file.clone(), move |file| Answer::Copy(file.read(&folder, &subject)));
        self.revision += 1;
    }

    pub(crate) fn poll_suggestion(&mut self, tx: &mut rune::Tx) -> bool {
        let mut changed = false;
        if let Some(folder) = self.suggestion.choice.take() {
            self.suggestion.reset();
            self.suggestion.unavailable = folder.is_none();
            if folder.is_none() {
                tx.announce("Choose a local folder that isn’t a link.", rune::LiveRegion::Polite);
            }
            self.suggestion.folder = folder;
            self.revision += 1;
            changed = true;
        }
        let Some(folder) = &self.suggestion.folder else { return changed };
        if self.draft.is_none() || matches!(self.suggestion.phase, Phase::Dismissed | Phase::Attached) { return changed }
        let now = tx.clock();
        // Editing the promise, changing drafts and turning suggestions off all
        // cancel the lookup. Continuing the same message doesn't ask again.
        if self.suggestion.revision != Some(self.revision) {
            self.suggestion.revision = Some(self.revision);
            let subject = request(self);
            if subject != self.suggestion.subject {
                changed |= self.suggestion.offered().is_some();
                self.suggestion.work.cancel();
                self.suggestion.phase = if subject.is_some() { Phase::Due(now + 0.24) } else { Phase::Idle };
                self.suggestion.subject = subject;
            }
        }
        if let Phase::Due(at) = self.suggestion.phase {
            if now < at {
                tx.wake_at(at);
            } else if let Some(subject) = &self.suggestion.subject {
                let folder = folder.clone();
                self.suggestion.phase = Phase::Idle;
                self.suggestion.work.request_opt(subject.clone(), move |words| folder.find(&words).map(|(file, _)| Answer::Found(file)));
            }
        }
        if let Some(answer) = self.suggestion.work.take() {
            changed = true;
            match answer {
                Answer::Found(file) => {
                    self.suggestion.phase = Phase::Offered(file, now + 60.0);
                }
                Answer::Copy(copy) => {
                    let Phase::Reading(file) = &self.suggestion.phase else { return false };
                    let name = file.name.clone();
                    if let Some(said) = copy.and_then(|bytes| self.attach_copy(name.clone(), mime_of(&name), bytes)) {
                        self.said = Some(said);
                        self.suggestion.phase = Phase::Attached;
                        tx.wake_at(now);
                    } else {
                        self.line = Some((format!("Couldn’t attach “{name}”. Choose the file again."), false));
                        self.suggestion.phase = Phase::Dismissed;
                    }
                }
            }
        }
        if let Phase::Offered(_, until) = self.suggestion.phase {
            if now >= until {
                self.suggestion.phase = Phase::Idle;
                changed = true;
            } else {
                tx.wake_at(until);
            }
        }
        if changed {
            self.revision += 1;
            tx.animated();
        }
        changed
    }
}
