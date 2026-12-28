//! Marks and numbered comments on a picture, to point at what is wrong. Everything is kept in sheet units of the
//! picture, so it stays in place at any window size. The picture's own file is never read or written here.

use crate::drawing::editor::{Editor, Tool};
use crate::drawing::model::{Ink, Pt};
use crate::drawing::store::new_id;
use crate::drawing::svg::{self, Colors};
use iced::widget::image::Handle;
use iced::Size;
use image::{ImageFormat, RgbaImage};
use std::collections::HashMap;
use std::fmt::Write;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use dawsha_core::ids::SessionId;

/// How wide the sheet is, whatever the picture's pixels: lines and words look the same on every picture.
pub const SHEET: f32 = 800.0;
pub const PINS_MAX: usize = 20;
pub const TEXT_MAX: usize = 200;
/// The radius of a numbered pin, in sheet units.
pub const PIN: f32 = 11.0;
/// The id of the field a comment is written in.
pub const FIELD_ID: &str = "markup-comment";
/// Older marked pictures are removed when a new one is written.
const KEPT_DAYS: u64 = 7;
const KEPT_MAX: usize = 40;

/// Which picture of a check is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Which {
    Built,
    Mockup,
}

/// One numbered comment before it is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub at: Pt,
    pub text: String,
}

/// One sent comment: where it points, in percent from the left and the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub number: usize,
    pub text: String,
    pub left: u32,
    pub top: u32,
}

/// The sheet of a picture of `ratio` (height for width).
pub fn sheet(ratio: f32) -> Size {
    Size::new(SHEET, SHEET * ratio.max(0.01))
}

/// The unsent marks of one picture.
#[derive(Debug)]
pub struct Drawing {
    /// The picture the marks were made on; a newer one never takes them.
    pub picture: Handle,
    pub editor: Editor,
    pub pins: Vec<Pin>,
    /// The comment tool is the one in use.
    pub commenting: bool,
    /// The comment being written, and its words.
    pub field: Option<(usize, String)>,
    /// The picture is being written for sending.
    pub busy: bool,
}

impl Drawing {
    pub fn new(picture: Handle, ratio: f32) -> Self {
        let mut editor = Editor::new("", Vec::new());
        editor.ink = Ink::Red;
        editor.frame = Some(sheet(ratio));
        Self {
            picture,
            editor,
            pins: Vec::new(),
            commenting: false,
            field: None,
            busy: false,
        }
    }

    pub fn marked(&self) -> bool {
        !self.pins.is_empty() || !self.editor.items().is_empty() || self.editor.typing.is_some()
    }

    /// Drops a pin and opens its field.
    pub fn pin(&mut self, at: Pt) {
        self.keep_text();
        if self.pins.len() < PINS_MAX {
            self.pins.push(Pin {
                at,
                text: String::new(),
            });
            self.field = Some((self.pins.len() - 1, String::new()));
        }
    }

    /// Takes the written words into their comment.
    pub fn keep_text(&mut self) {
        let Some((at, words)) = self.field.take() else {
            return;
        };
        if let Some(pin) = self.pins.get_mut(at) {
            pin.text = crate::drawing::block::one_line(&words, TEXT_MAX);
        }
    }

    pub fn remove_pin(&mut self, at: usize) {
        self.keep_text();
        if at < self.pins.len() {
            self.pins.remove(at);
        }
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.keep_text();
        self.commenting = false;
        self.editor
            .update(crate::drawing::editor::EditorMsg::Tool(tool));
    }

    pub fn comments(&self) -> Vec<Comment> {
        let tall = self.editor.frame.map_or(SHEET, |frame| frame.height);
        let percent =
            |part: f32, whole: f32| (part / whole * 100.0).round().clamp(0.0, 100.0) as u32;
        self.pins
            .iter()
            .enumerate()
            .map(|(at, pin)| Comment {
                number: at + 1,
                text: pin.text.clone(),
                left: percent(pin.at[0], SHEET),
                top: percent(pin.at[1], tall),
            })
            .collect()
    }

    /// The marks and pins alone, as an SVG of the sheet at `width` by `height` pixels.
    pub fn overlay(&self, colors: &Colors) -> String {
        let frame = self.editor.frame.unwrap_or_else(|| sheet(1.0));
        let (width, height) = (frame.width, frame.height);
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
        );
        out.push_str(&svg::body(self.editor.items(), colors));
        let [r, g, b, _] = colors.red.into_rgba8();
        for (at, pin) in self.pins.iter().enumerate() {
            let [x, y] = pin.at;
            let _ = write!(
                out,
                "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{PIN}\" fill=\"#{r:02x}{g:02x}{b:02x}\"/><text x=\"{x:.1}\" y=\"{:.1}\" font-family=\"sans-serif\" font-size=\"13\" font-weight=\"700\" text-anchor=\"middle\" fill=\"#ffffff\">{}</text>",
                y + 4.5,
                at + 1
            );
        }
        out.push_str("</svg>");
        out
    }
}

/// Lays the transparent `marks` (premultiplied) over the picture.
fn over(picture: &mut RgbaImage, marks: &[u8]) {
    for (under, top) in picture.pixels_mut().zip(marks.as_chunks::<4>().0) {
        let left = 255 - u16::from(top[3]);
        for channel in 0..3 {
            let mixed = u16::from(top[channel]) + u16::from(under.0[channel]) * left / 255;
            under.0[channel] = mixed.min(255) as u8;
        }
    }
}

/// Removes marked pictures that are old, keeping the folder small.
fn prune(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("marked-"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    let age = std::time::Duration::from_secs(KEPT_DAYS * 86_400);
    for (at, (changed, path)) in files.into_iter().enumerate() {
        if at >= KEPT_MAX || changed.elapsed().is_ok_and(|since| since > age) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Writes a new PNG of the picture with `overlay` on it into `folder`. Call it off the window's thread.
pub fn write(picture: &Handle, overlay: &str, folder: &Path) -> Result<PathBuf, String> {
    let failed = || "Could not make the marked picture.".to_string();
    let Handle::Bytes(_, bytes) = picture else {
        return Err(failed());
    };
    let mut picture = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|_| failed())?
        .into_rgba8();
    let marks = crate::diagram_draw::layer(overlay, picture.width(), picture.height())
        .ok_or_else(failed)?;
    over(&mut picture, marks.data());
    let mut png = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| failed())?;
    if !dawsha_core::local_path::is_local(folder) {
        return Err(failed());
    }
    std::fs::create_dir_all(folder).map_err(|_| failed())?;
    prune(folder);
    let path = folder.join(format!("marked-{}.png", new_id()));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| file.write_all(png.get_ref()))
        .map_err(|_| failed())?;
    Ok(path)
}

/// What to send the agent about a marked picture.
pub fn sent_back(title: &str, which: Which, path: &Path, comments: &[Comment]) -> String {
    let picture = match which {
        Which::Built => "your picture",
        Which::Mockup => "the mockup",
    };
    let listed: Vec<String> = comments
        .iter()
        .map(|c| {
            let words = match c.text.as_str() {
                "" => "see the mark",
                text => text.trim_end_matches('.'),
            };
            format!(
                "({}) {words}: {}% from the left, {}% from the top",
                c.number, c.left, c.top
            )
        })
        .collect();
    let listed = match listed.is_empty() {
        true => "The marks show what is wrong".to_owned(),
        false => format!("Comments: {}", listed.join("; ")),
    };
    format!(
        "About “{title}” in the app: I marked what to change on {picture}. Open the marked picture at {}. {listed}. Fix it, try it again and show it with checks_show under the same title.",
        path.display()
    )
}

/// Sent comments as an agent reads them.
pub fn listed(comments: &[Comment]) -> Vec<serde_json::Value> {
    comments
        .iter()
        .map(|c| {
            serde_json::json!({
                "number": c.number,
                "text": c.text,
                "left_percent": c.left,
                "top_percent": c.top,
            })
        })
        .collect()
}

/// The dialog for drawing on a picture.
#[derive(Debug, Clone)]
pub struct MarkupView {
    pub session: SessionId,
    pub title: String,
    pub which: Which,
    /// Whether to keep or discard the marks is being asked.
    pub asking: bool,
}

type Of = (SessionId, String, Which);

/// Every unsent drawing, the one being drawn on, and the files written.
#[derive(Debug, Default)]
pub struct Marking {
    pub view: Option<MarkupView>,
    drawings: HashMap<Of, Drawing>,
    written: Vec<(SessionId, String, PathBuf)>,
}

impl Marking {
    pub fn get(&self, session: SessionId, title: &str, which: Which) -> Option<&Drawing> {
        self.drawings.get(&(session, title.to_owned(), which))
    }

    /// The drawing that is open.
    pub fn open(&self) -> Option<(&MarkupView, &Drawing)> {
        let view = self.view.as_ref()?;
        Some((view, self.get(view.session, &view.title, view.which)?))
    }

    pub fn open_mut(&mut self) -> Option<&mut Drawing> {
        let view = self.view.as_ref()?;
        let of = (view.session, view.title.clone(), view.which);
        self.drawings.get_mut(&of)
    }

    /// Whether marks not yet sent sit on another picture than `current`.
    pub fn older(&self, session: SessionId, title: &str, which: Which, current: &Handle) -> bool {
        self.get(session, title, which)
            .is_some_and(|d| d.marked() && d.picture.id() != current.id())
    }

    /// Whether any picture of a check has marks not yet sent.
    pub fn unsent(&self, session: SessionId, title: &str) -> bool {
        [Which::Built, Which::Mockup]
            .into_iter()
            .any(|which| self.get(session, title, which).is_some_and(Drawing::marked))
    }

    /// Opens the drawing of a picture. Unsent marks come with the picture they were made on.
    pub fn show(
        &mut self,
        session: SessionId,
        title: &str,
        which: Which,
        picture: Handle,
        ratio: f32,
    ) {
        let of = (session, title.to_owned(), which);
        let stale = self.drawings.get(&of);
        if stale.is_some_and(|d| !d.marked() && d.picture.id() != picture.id()) {
            self.drawings.remove(&of);
        }
        self.drawings
            .entry(of)
            .or_insert_with(|| Drawing::new(picture, ratio));
        self.view = Some(MarkupView {
            session,
            title: title.to_owned(),
            which,
            asking: false,
        });
    }

    /// Closes the dialog; with marks on the picture it asks first.
    pub fn close(&mut self) {
        if self.open().is_some_and(|(_, drawing)| drawing.marked()) {
            if let Some(view) = self.view.as_mut() {
                view.asking = true;
            }
        } else {
            self.discard();
        }
    }

    /// Closes and keeps the marks for later.
    pub fn keep_marks(&mut self) {
        if let Some(drawing) = self.open_mut() {
            drawing.editor.finish_words();
            drawing.keep_text();
        }
        self.view = None;
    }

    pub fn discard(&mut self) {
        if let Some(view) = self.view.take() {
            self.drawings
                .remove(&(view.session, view.title, view.which));
        }
    }

    /// Takes in what became of a send: the marks go only when the agent took them.
    pub fn sent(
        &mut self,
        session: SessionId,
        title: &str,
        which: Which,
        path: &Path,
        taken: bool,
    ) {
        let of = (session, title.to_owned(), which);
        if taken {
            self.drawings.remove(&of);
            self.view = None;
            let kept = (session, title.to_owned(), path.to_owned());
            self.written.push(kept);
        } else if let Some(drawing) = self.drawings.get_mut(&of) {
            drawing.busy = false;
        }
    }

    /// Forgets the drawings `gone` names and returns the files to remove.
    pub fn forget(&mut self, gone: impl Fn(SessionId, &str) -> bool) -> Vec<PathBuf> {
        self.drawings
            .retain(|(session, title, _), _| !gone(*session, title));
        if self
            .view
            .as_ref()
            .is_some_and(|v| gone(v.session, &v.title))
        {
            self.view = None;
        }
        let (out, kept) = std::mem::take(&mut self.written)
            .into_iter()
            .partition::<Vec<_>, _>(|(session, title, _)| gone(*session, title));
        self.written = kept;
        out.into_iter().map(|(.., path)| path).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn() -> (Marking, SessionId) {
        let (mut marking, session) = (Marking::default(), SessionId(1));
        let picture = Handle::from_bytes(Vec::new());
        marking.show(session, "Pay", Which::Built, picture, 0.5);
        if let Some(drawing) = marking.open_mut() {
            drawing.pin([600.0, 100.0]);
            drawing.field = Some((0, "Too low".into()));
            drawing.keep_text();
        }
        (marking, session)
    }

    #[test]
    fn a_mark_stays_on_the_same_spot_at_any_size() {
        let (marking, _) = drawn();
        let (_, drawing) = marking.open().expect("open");
        assert_eq!(drawing.comments()[0].left, 75);
        assert_eq!(drawing.comments()[0].top, 25);
        for width in [400.0, 1200.0] {
            let view = drawing.editor.view_for(Size::new(width, width / 2.0));
            let at = view.screen(drawing.pins[0].at);
            assert!((at.x - width * 0.75).abs() < 0.5 && (at.y - width / 8.0).abs() < 0.5);
        }
    }

    #[test]
    fn a_refused_send_keeps_the_marks_and_a_taken_one_clears_them() {
        let (mut marking, session) = drawn();
        let path = Path::new("marked-x.png");
        marking.sent(session, "Pay", Which::Built, path, false);
        assert!(marking.get(session, "Pay", Which::Built).is_some());
        marking.sent(session, "Pay", Which::Built, path, true);
        assert!(marking.get(session, "Pay", Which::Built).is_none());
        assert_eq!(marking.forget(|at, _| at == session), [path.to_owned()]);
    }

    #[test]
    fn writing_makes_a_new_file_and_leaves_the_picture_alone() {
        let folder = std::env::temp_dir().join(format!("dawsha-markup-{}", new_id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let original = folder.join("screen.png");
        RgbaImage::from_pixel(80, 40, image::Rgba([255, 255, 255, 255]))
            .save(&original)
            .expect("saved");
        let before = std::fs::read(&original).expect("read");
        let picture = Handle::from_bytes(before.clone());
        let overlay = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"80\" height=\"40\"><rect width=\"10\" height=\"10\" fill=\"#ff0000\"/></svg>";
        let written = write(&picture, overlay, &folder.join("marked")).expect("written");
        assert_eq!(std::fs::read(&original).expect("read"), before);
        let marked = image::open(&written).expect("opens").into_rgba8();
        assert_eq!(marked.get_pixel(2, 2).0, [255, 0, 0, 255]);
        assert_eq!(marked.get_pixel(40, 20).0, [255, 255, 255, 255]);
        let _ = std::fs::remove_dir_all(folder);
    }
}
