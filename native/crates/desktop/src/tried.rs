//! What an agent tried in the running app, with a picture of each: the Checks tab's "Tried in the app".
//! Pictures come from paths an agent names, so only plain image files of the session's folder or the temp folder are
//! read, and only shrunk copies are kept, in memory.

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
/// The row's picture at twice its size on screen.
const THUMB: (u32, u32) = (192, 120);

/// A picture, small for its row and larger for the dialog.
#[derive(Debug, Clone)]
pub struct Shot {
    pub thumb: Handle,
    pub full: Handle,
    /// How tall the larger one is for its width.
    pub ratio: f32,
}

/// One thing the agent tried.
#[derive(Debug, Clone)]
pub struct Tried {
    pub title: String,
    pub worked: bool,
    /// What was wrong.
    pub note: Option<String>,
    pub steps: Vec<String>,
    pub after: Shot,
    pub before: Option<Shot>,
    /// Unix milliseconds.
    pub at: i64,
    /// The person said it looks right.
    pub right: bool,
}

/// What an agent asks to show, before its pictures are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    title: String,
    worked: bool,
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
    pub note: String,
    /// The sessions whose failures went to the agent.
    pub sent: HashSet<SessionId>,
}

impl Tries {
    pub fn of(&self, session: SessionId) -> &[Tried] {
        self.held.get(&session).map_or(&[], Vec::as_slice)
    }

    /// The one shown large.
    pub fn opened(&self) -> Option<(SessionId, &Tried)> {
        let (session, title) = self.open.as_ref()?;
        let tried = self.of(*session).iter().find(|t| t.title == *title)?;
        Some((*session, tried))
    }

    /// Adds one; trying the same thing again takes the old one's place.
    pub fn add(&mut self, session: SessionId, tried: Tried) {
        self.sent.remove(&session);
        let held = self.held.entry(session).or_default();
        match held.iter_mut().find(|t| t.title == tried.title) {
            Some(old) => *old = tried,
            None => held.push(tried),
        }
        let over = held.len().saturating_sub(HELD_MAX);
        held.drain(..over);
    }

    pub fn mark_right(&mut self) {
        let Some((session, title)) = self.open.take() else {
            return;
        };
        let held = self.held.get_mut(&session);
        if let Some(tried) = held.and_then(|list| list.iter_mut().find(|t| t.title == title)) {
            tried.right = true;
        }
    }

    /// Forgets the sessions that are gone.
    pub fn keep(&mut self, live: &[SessionId]) {
        self.held.retain(|session, _| live.contains(session));
        self.sent.retain(|session| live.contains(session));
    }
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    let fits =
        !text.is_empty() && text.chars().count() <= TEXT_MAX && !text.chars().any(char::is_control);
    fits.then(|| text.to_owned())
}

/// Reads what the tool sent. The program that sent it is not trusted to have checked it.
pub fn asked(words: &str) -> Result<Asked, String> {
    let wrong = || "Give a title, whether it worked, and a picture.".to_string();
    let value: Value = serde_json::from_str(words).map_err(|_| wrong())?;
    let steps = value["steps"].as_array().map_or(&[][..], Vec::as_slice);
    if steps.len() > SHOW_STEPS_MAX {
        return Err(format!("Give at most {SHOW_STEPS_MAX} steps."));
    }
    Ok(Asked {
        title: text(&value["title"]).ok_or_else(wrong)?,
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
    let before = asked.before.as_deref();
    let before = before.map(|path| shot(path, folder, temp)).transpose()?;
    Ok(Tried {
        title: asked.title,
        worked: asked.worked,
        note: asked.note,
        steps: asked.steps,
        after,
        before,
        at,
        right: false,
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

fn shot(path: &str, folder: &Path, temp: &Path) -> Result<Shot, String> {
    let picture = picture(path, folder, temp)?;
    let small = thumb(&picture);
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
        ratio,
    })
}

/// The picture `path` names, shrunk to what a dialog shows. Reads the disk: call it off the window's thread.
pub(crate) fn picture(path: &str, folder: &Path, temp: &Path) -> Result<DynamicImage, String> {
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
    Ok(if picture.width().max(picture.height()) > FULL {
        picture.thumbnail(FULL, FULL)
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
