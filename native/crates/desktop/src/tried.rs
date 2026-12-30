//! What an agent tried in the running app, with a picture of each: the Checks tab's "Tried in the app".
//! Pictures come from paths an agent names, so only plain image files of the session's folder or the temp folder are
//! read, and only shrunk copies are kept, in memory.

use crate::markup::{Comment, Marking, Which};
use crate::mockup::{Mockup, Suggestion};
use dawsha_cli::session_mcp::{SHOW_STEPS_MAX, TEXT_MAX};
use dawsha_core::ids::SessionId;
use dawsha_core::local_path::{is_local, stays_local};
use iced::widget::image::Handle;
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};

/// The most things one session keeps; the oldest make room.
pub const HELD_MAX: usize = 12;
const FILE_MAX: u64 = 20 * 1024 * 1024;
const SIDE_MAX: u32 = 10_000;
const FULL: u32 = 1600;
/// A picture the person can zoom into keeps more.
const LARGE: u32 = 2560;
/// The row's picture at twice its size on screen.
const THUMB: (u32, u32) = (192, 120);

/// A picture, small for its row and larger for the dialog.
#[derive(Debug, Clone)]
pub struct Shot {
    pub thumb: Handle,
    pub full: Handle,
    /// The larger one's size.
    pub size: iced::Size,
    /// How tall it is for its width.
    pub ratio: f32,
}

impl Shot {
    /// The larger picture as a file's bytes.
    pub fn encoded(&self) -> Option<bytes::Bytes> {
        match &self.full {
            Handle::Bytes(_, bytes) => Some(bytes.clone()),
            _ => None,
        }
    }
}

/// One thing the agent tried.
#[derive(Debug, Clone)]
pub struct Tried {
    pub title: String,
    pub worked: bool,
    /// A drawing of how it should look, not the running app.
    pub drawn: bool,
    /// What was wrong.
    pub note: Option<String>,
    pub steps: Vec<String>,
    pub after: Shot,
    /// The after picture's path, as the agent named it.
    pub picture: String,
    pub before: Option<Shot>,
    /// Unix milliseconds.
    pub at: i64,
    /// The person said it looks right.
    pub right: bool,
    /// The mockup the person approved for it.
    pub mockup: Option<Mockup>,
    /// The mockup an agent suggests, until the person answers.
    pub suggested: Option<Suggestion>,
    /// What the person is writing about it.
    pub draft: String,
    /// The numbered comments last sent about it, until the person says it looks right.
    pub asked: Vec<Comment>,
    /// A marked copy of this picture was sent.
    pub told: bool,
}

/// What an agent asks to show, before its pictures are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    title: String,
    worked: bool,
    drawn: bool,
    note: Option<String>,
    steps: Vec<String>,
    picture: String,
    before: Option<String>,
}

/// Everything tried, by session, and the one that is open.
#[derive(Debug, Default)]
pub struct Tries {
    held: HashMap<SessionId, Vec<Tried>>,
    pub open: Option<(SessionId, String)>,
    /// The sessions whose failures went to the agent.
    pub sent: HashSet<SessionId>,
    /// The mockup and the built screen shown together.
    pub compare: Option<CompareView>,
    /// What the person is being asked about removing: one title, or all of the session's.
    pub removing: Option<(SessionId, Option<String>)>,
    /// The open one fills the window.
    pub full: Option<Full>,
    /// The picture last copied, while its button says so.
    pub copied: Option<Copied>,
    /// The marks drawn on pictures.
    pub marking: Marking,
}

/// How a picture that fills the window is seen.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Full {
    /// The picture from before the change.
    pub before: bool,
    pub lens: crate::ui::zoomed::Lens,
}

/// Which picture of which tried thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub session: SessionId,
    pub title: String,
    pub before: bool,
}

/// The compare dialog of one check.
#[derive(Debug, Clone)]
pub struct CompareView {
    pub session: SessionId,
    pub title: String,
    pub side: bool,
    /// Where the slider stands, 0 to 1.
    pub at: f32,
    /// The place being renamed and what is written.
    pub renaming: Option<(usize, String)>,
}

impl CompareView {
    pub fn new(session: SessionId, title: String) -> Self {
        Self {
            session,
            title,
            side: false,
            at: 0.52,
            renaming: None,
        }
    }
}

impl Tries {
    pub fn of(&self, session: SessionId) -> &[Tried] {
        self.held.get(&session).map_or(&[], Vec::as_slice)
    }

    /// The one shown large.
    pub fn opened(&self) -> Option<(SessionId, &Tried)> {
        let (session, title) = self.open.as_ref()?;
        let tried = self.get(*session, title)?;
        Some((*session, tried))
    }

    pub fn get(&self, session: SessionId, title: &str) -> Option<&Tried> {
        self.of(session).iter().find(|t| t.title == title)
    }

    pub fn get_mut(&mut self, session: SessionId, title: &str) -> Option<&mut Tried> {
        let held = self.held.get_mut(&session)?;
        held.iter_mut().find(|t| t.title == title)
    }

    /// The one the compare dialog shows.
    pub fn compared(&self) -> Option<(&CompareView, &Tried)> {
        let view = self.compare.as_ref()?;
        Some((view, self.get(view.session, &view.title)?))
    }

    /// Adds one; trying the same thing again takes the old one's place.
    pub fn add(&mut self, session: SessionId, tried: Tried) {
        self.sent.remove(&session);
        let held = self.held.entry(session).or_default();
        match held.iter_mut().find(|t| t.title == tried.title) {
            Some(old) => {
                // The mockup stays with the check; its places are looked for again.
                let mockup = old.mockup.take().map(|mockup| Mockup {
                    compared: None,
                    ..mockup
                });
                let suggested = old.suggested.take();
                let draft = std::mem::take(&mut old.draft);
                let asked = std::mem::take(&mut old.asked);
                *old = Tried {
                    asked,
                    mockup,
                    suggested,
                    draft,
                    ..tried
                };
            }
            None => held.push(tried),
        }
        // The oldest without unsent marks makes room; marks nobody sent yet are never dropped.
        while held.len() > HELD_MAX {
            let older = &held[..held.len() - 1];
            let unmarked = older
                .iter()
                .position(|t| !self.marking.unsent(session, &t.title));
            let Some(at) = unmarked else {
                break;
            };
            held.remove(at);
        }
    }

    /// The side of a check whose unsent marks sit on an earlier picture.
    pub fn older_marks(&self, session: SessionId, tried: &Tried) -> Option<Which> {
        let mockup = tried.mockup.as_ref().map(|m| (Which::Mockup, &m.shot.full));
        [Some((Which::Built, &tried.after.full)), mockup]
            .into_iter()
            .flatten()
            .find(|(which, now)| self.marking.older(session, &tried.title, *which, now))
            .map(|(which, _)| which)
    }

    /// Where the open one stands among its session's, and how many there are.
    pub fn place(&self) -> Option<(usize, usize)> {
        let (session, title) = self.open.as_ref()?;
        let list = self.of(*session);
        Some((list.iter().position(|t| t.title == *title)?, list.len()))
    }

    /// Opens the one `by` places on; at either end it stays.
    pub fn step(&mut self, by: isize) {
        let Some((at, _)) = self.place() else {
            return;
        };
        if let Some(to) = at.checked_add_signed(by) {
            self.open_at(to);
        }
    }

    fn open_at(&mut self, at: usize) {
        let Some(session) = self.open.as_ref().map(|open| open.0) else {
            return;
        };
        if let Some(title) = self.of(session).get(at).map(|t| t.title.clone()) {
            self.open = Some((session, title));
            // The next picture shows all of itself first.
            self.full = self.full.map(|_| Full::default());
        }
    }

    /// Marks the open one and moves to the next, or the one before at the end.
    pub fn mark_right(&mut self) {
        let Some((at, count)) = self.place() else {
            return;
        };
        let Some((session, title)) = self.open.clone() else {
            return;
        };
        if let Some(tried) = self.get_mut(session, &title) {
            tried.right = true;
            tried.asked.clear();
        }
        match at {
            _ if count == 1 => self.open = None,
            _ if at + 1 == count => self.step(-1),
            _ => self.step(1),
        }
    }

    /// Takes away one, or all of a session's. Only Dawsha's copies go; no file is touched.
    pub fn remove(&mut self, session: SessionId, title: Option<&str>) -> Vec<PathBuf> {
        let gone = |held: &str| title.is_none_or(|title| title == held);
        let stood = self.place().map(|(at, _)| at);
        if let Some(held) = self.held.get_mut(&session) {
            held.retain(|tried| !gone(&tried.title));
        }
        if self.of(session).iter().all(|tried| tried.worked) {
            self.sent.remove(&session);
        }
        let shown = |at: SessionId, held: &str| at == session && gone(held);
        if self
            .open
            .as_ref()
            .is_some_and(|(at, held)| shown(*at, held))
        {
            // The one that took its place, or the last; none when nothing is left.
            let left = self.of(session).len();
            match stood.filter(|_| left > 0) {
                Some(at) => self.open_at(at.min(left - 1)),
                None => self.open = None,
            }
        }
        if self
            .compare
            .as_ref()
            .is_some_and(|v| shown(v.session, &v.title))
        {
            self.compare = None;
        }
        self.marking.forget(shown)
    }

    /// Forgets the sessions that are gone.
    pub fn keep(&mut self, live: &[SessionId]) -> Vec<PathBuf> {
        self.held.retain(|session, _| live.contains(session));
        self.sent.retain(|session| live.contains(session));
        self.marking.forget(|session, _| !live.contains(&session))
    }
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    let fits =
        !text.is_empty() && text.chars().count() <= TEXT_MAX && !text.chars().any(char::is_control);
    fits.then(|| text.to_owned())
}

/// Whether the title itself says it is a mockup, for an agent that forgot to say so apart.
fn says_mockup(title: &str) -> bool {
    let first = title.split(|c: char| !c.is_alphanumeric()).next();
    first.is_some_and(|word| word.eq_ignore_ascii_case("mockup"))
}

/// Reads what the tool sent. The program that sent it is not trusted to have checked it.
pub fn asked(words: &str) -> Result<Asked, String> {
    let wrong = || "Give a title, whether it worked, and a picture.".to_string();
    let value: Value = serde_json::from_str(words).map_err(|_| wrong())?;
    let steps = value["steps"].as_array().map_or(&[][..], Vec::as_slice);
    if steps.len() > SHOW_STEPS_MAX {
        return Err(format!("Give at most {SHOW_STEPS_MAX} steps."));
    }
    let title = text(&value["title"]).ok_or_else(wrong)?;
    Ok(Asked {
        drawn: value["mockup"].as_bool().unwrap_or(false) || says_mockup(&title),
        title,
        worked: value["worked"].as_bool().ok_or_else(wrong)?,
        note: text(&value["note"]),
        steps: steps
            .iter()
            .map(|step| text(step).ok_or_else(wrong))
            .collect::<Result<_, _>>()?,
        picture: value["picture"].as_str().ok_or_else(wrong)?.to_owned(),
        before: value["before"].as_str().map(str::to_owned),
    })
}

/// Reads the pictures of `asked` from `folder` or `temp`. Reads the disk: call it off the window's thread.
pub fn read(asked: Asked, folder: &Path, temp: &Path, at: i64) -> Result<Tried, String> {
    let after = shot(&asked.picture, folder, temp)?;
    let picture = asked.picture;
    let before = asked.before.as_deref();
    let before = before.map(|path| shot(path, folder, temp)).transpose()?;
    Ok(Tried {
        title: asked.title,
        worked: asked.worked,
        drawn: asked.drawn,
        note: asked.note,
        steps: asked.steps,
        after,
        picture,
        before,
        at,
        right: false,
        mockup: None,
        suggested: None,
        draft: String::new(),
        asked: Vec::new(),
        told: false,
    })
}

/// The file `path` names, when it is a plain local one inside the folder or the temp folder.
pub(crate) fn allowed(path: &str, folder: &Path, temp: &Path) -> Result<PathBuf, String> {
    let outside = || {
        "Save the picture in this project's folder or in the temp folder, then give its path."
            .to_string()
    };
    let named = Path::new(path);
    // Refused before any file call: opening a network path signs in to the other computer.
    if !is_local(named) {
        return Err(outside());
    }
    let full = folder.join(named);
    if !is_local(&full) || !stays_local(&full) {
        return Err(outside());
    }
    let missing = |_| "The picture could not be found.".to_string();
    let real = std::fs::canonicalize(&full).map_err(missing)?;
    let inside = [folder, temp].into_iter().any(|root| {
        stays_local(root) && std::fs::canonicalize(root).is_ok_and(|root| real.starts_with(root))
    });
    if inside {
        Ok(real)
    } else {
        Err(outside())
    }
}

/// Both sizes of the picture `path` names. Reads the disk: call it off the window's thread.
pub(crate) fn shot(path: &str, folder: &Path, temp: &Path) -> Result<Shot, String> {
    let picture = picture_of(path, folder, temp, LARGE)?;
    let small = thumb(&picture);
    let size = iced::Size::new(picture.width() as f32, picture.height() as f32);
    let ratio = picture.height() as f32 / picture.width().max(1) as f32;
    let mut full = Cursor::new(Vec::new());
    picture
        .into_rgba8()
        .write_to(&mut full, ImageFormat::Png)
        .map_err(|_| {
            "The picture could not be read. Use a PNG, JPEG or WebP picture.".to_string()
        })?;
    Ok(Shot {
        thumb: small,
        full: Handle::from_bytes(full.into_inner()),
        size,
        ratio,
    })
}

/// The picture `path` names, shrunk to what a dialog shows. Reads the disk: call it off the window's thread.
pub(crate) fn picture(path: &str, folder: &Path, temp: &Path) -> Result<DynamicImage, String> {
    picture_of(path, folder, temp, FULL)
}

fn picture_of(path: &str, folder: &Path, temp: &Path, most: u32) -> Result<DynamicImage, String> {
    let file = allowed(path, folder, temp)?;
    let bad = || "The picture could not be read. Use a PNG, JPEG or WebP picture.".to_string();
    let about = std::fs::metadata(&file).map_err(|_| bad())?;
    if !about.is_file() {
        return Err(bad());
    }
    if about.len() > FILE_MAX {
        return Err("The picture is larger than 20 MB.".into());
    }
    let bytes = std::fs::read(&file).map_err(|_| bad())?;
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| bad())?;
    let known = [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP];
    if !reader
        .format()
        .is_some_and(|format| known.contains(&format))
    {
        return Err(bad());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE_MAX);
    limits.max_image_height = Some(SIDE_MAX);
    reader.limits(limits);
    let picture = reader.decode().map_err(|_| bad())?;
    Ok(if picture.width().max(picture.height()) > most {
        picture.thumbnail(most, most)
    } else {
        picture
    })
}

/// The top of the picture cut to the row's shape: a tall page is known by its top.
fn thumb(picture: &DynamicImage) -> Handle {
    let (width, height) = (picture.width(), picture.height());
    let (wide, tall) = THUMB;
    let cut = if width * tall > height * wide {
        let part = (height * wide / tall).max(1);
        picture.crop_imm((width - part) / 2, 0, part, height)
    } else {
        picture.crop_imm(0, 0, width, (width * tall / wide).max(1))
    };
    let small = cut.thumbnail_exact(wide, tall).into_rgba8();
    Handle::from_rgba(wide, tall, small.into_raw())
}

/// What to send the agent about everything that did not work.
pub fn failures(list: &[Tried]) -> Option<String> {
    let failed: Vec<String> = list
        .iter()
        .filter(|tried| !tried.worked)
        .map(|tried| match &tried.note {
            Some(note) => format!("“{}”: {note}", tried.title),
            None => format!("“{}”", tried.title),
        })
        .collect();
    (!failed.is_empty()).then(|| {
        format!(
            "This did not work when you tried it in the app: {}. Fix it, try it again and show it with checks_show under the same title.",
            failed.join("; ")
        )
    })
}

/// What to send the agent when the person says what is wrong with one.
pub fn sent_back(title: &str, note: &str) -> String {
    format!("About “{title}” in the app: {note}. Fix it, try it again and show it with checks_show under the same title.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(title: &str, worked: bool) -> Tried {
        let picture = Handle::from_rgba(1, 1, vec![0; 4]);
        Tried {
            title: title.into(),
            worked,
            drawn: false,
            note: None,
            steps: Vec::new(),
            after: Shot {
                thumb: picture.clone(),
                full: picture,
                size: iced::Size::new(1.0, 1.0),
                ratio: 1.0,
            },
            picture: String::new(),
            before: None,
            at: 0,
            right: false,
            mockup: None,
            suggested: None,
            draft: String::new(),
            asked: Vec::new(),
            told: false,
        }
    }

    #[test]
    fn marks_stay_with_the_picture_they_were_made_on() {
        let (mut tries, session) = (Tries::default(), SessionId(1));
        tries.add(session, tried("Pay", true));
        let first = tried("Pay", true).after.full;
        tries.add(session, tried("Pay", true));
        let now = tries.of(session)[0].after.full.clone();
        tries
            .marking
            .show(session, "Pay", Which::Built, now.clone(), 1.0);
        if let Some(drawing) = tries.marking.open_mut() {
            drawing.pin([10.0, 10.0]);
        }
        assert!(!tries.marking.older(session, "Pay", Which::Built, &now));
        tries.add(session, tried("Pay", true));
        assert_eq!(
            tries.older_marks(session, &tries.of(session)[0]),
            Some(Which::Built)
        );
        tries.marking.keep_marks();
        tries
            .marking
            .show(session, "Pay", Which::Built, first.clone(), 1.0);
        let shown = tries.marking.open().map(|(_, d)| d.picture.id());
        assert_eq!(shown, Some(now.id()));
        tries.marking.discard();
        tries
            .marking
            .show(session, "Pay", Which::Built, first.clone(), 1.0);
        let shown = tries.marking.open().map(|(_, d)| d.picture.id());
        assert_eq!(shown, Some(first.id()));
    }

    #[test]
    fn a_mockup_is_told_from_the_running_app() {
        let drawn = |words: &str| asked(words).map(|asked| asked.drawn);
        let real = r#"{"title":"Pay","worked":true,"picture":"a.png"}"#;
        assert_eq!(drawn(real), Ok(false));
        let said = r#"{"title":"Pay","worked":true,"mockup":true,"picture":"a.png"}"#;
        assert_eq!(drawn(said), Ok(true));
        let named = r#"{"title":"Mockup: pay","worked":true,"picture":"a.png"}"#;
        assert_eq!(drawn(named), Ok(true));
    }

    #[test]
    fn stepping_stops_at_the_ends_and_removal_opens_the_neighbour() {
        let session = SessionId(1);
        let mut tries = Tries::default();
        for title in ["a", "b", "c"] {
            tries.add(session, tried(title, true));
        }
        tries.open = Some((session, "a".into()));
        tries.step(-1);
        assert_eq!(tries.place(), Some((0, 3)));
        tries.step(1);
        tries.step(1);
        tries.step(1);
        assert_eq!(tries.place(), Some((2, 3)));
        tries.remove(session, Some("c"));
        assert_eq!(tries.open, Some((session, "b".into())));
        tries.remove(session, Some("b"));
        assert_eq!(tries.open, Some((session, "a".into())));
        tries.remove(session, Some("a"));
        assert!(tries.open.is_none());
    }

    #[test]
    fn removing_takes_only_what_was_named_and_forgets_what_was_sent() {
        let (session, other) = (SessionId(1), SessionId(2));
        let mut tries = Tries::default();
        tries.add(session, tried("Pay", false));
        tries.add(session, tried("Stamp", true));
        tries.add(other, tried("Pay", false));
        tries.sent.insert(session);
        tries.open = Some((session, "Pay".into()));
        tries.remove(session, Some("Pay"));
        assert_eq!(tries.of(session).len(), 1);
        assert_eq!(tries.of(other).len(), 1);
        assert_eq!(tries.open, Some((session, "Stamp".into())));
        assert!(!tries.sent.contains(&session));
        tries.remove(session, None);
        assert!(tries.of(session).is_empty());
    }
}
