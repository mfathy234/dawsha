//! The diagram being edited: its text, the rows of the simple editor, and the drawing beside them.

use super::{wrap, DiagramMsg};
use crate::app::Msg;
use crate::diagram_draw::{self as draw, Colors, Fault, Picture};
use crate::diagram_edit::{self as edit, RowChange};
use crate::diagram_rows::{self, NotSimple, Rows};
use iced::widget::text_editor::{Action, Content};
use iced::Task;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Typing is drawn once it pauses this long.
const PAUSE: Duration = Duration::from_millis(150);

/// Numbers every drawing asked for, so that an answer for a closed editor fits no other.
static RUNS: AtomicU64 = AtomicU64::new(1);

/// Where the diagram goes when the editor is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Goal {
    /// The note with this id.
    Into(String),
    /// A new note.
    Fresh,
}

/// A field of the simple editor whose value is picked from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    From(usize),
    To(usize),
    NoteFrom(usize),
    NoteTo(usize),
    Shape(usize),
    ArrowTo(usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMenu {
    Save,
    Pick(Pick),
}

#[derive(Debug)]
pub struct Draft {
    pub goal: Goal,
    /// The diagram of the note being changed: its number and its text as it was.
    pub at: Option<(usize, String)>,
    pub text: Content,
    opened: String,
    /// Whether the simple editor was asked for; it shows only while the text allows it.
    pub simple: bool,
    pub rows: Result<Rows, NotSimple>,
    /// The last drawing that worked.
    pub picture: Option<Picture>,
    pub fault: Option<Fault>,
    pub colors: Colors,
    pub zoom: Option<f32>,
    pub said: Option<String>,
    pub menu: Option<EditorMenu>,
    /// Whether "discard the changes?" is being asked.
    pub leaving: bool,
    /// The box a removal is asked about, because arrows point at it.
    pub removing: Option<usize>,
    /// The most characters this diagram may have, for the note to stay within its limit.
    pub room: usize,
    run: u64,
    latest: Arc<AtomicU64>,
}

impl Draft {
    pub fn new(goal: Goal, at: Option<(usize, String)>, source: &str) -> Self {
        let text = Content::with_text(source);
        Self {
            goal,
            at,
            opened: text.text(),
            text,
            simple: true,
            rows: diagram_rows::read(source),
            picture: None,
            fault: None,
            colors: Colors::default(),
            zoom: None,
            said: None,
            menu: None,
            leaving: false,
            removing: None,
            room: draw::SOURCE_MAX,
            run: 0,
            latest: Arc::default(),
        }
    }

    pub fn note(&self) -> Option<&str> {
        match &self.goal {
            Goal::Into(id) => Some(id),
            Goal::Fresh => None,
        }
    }

    pub fn source(&self) -> String {
        self.text.text().trim_end().to_string()
    }

    pub fn changed(&self) -> bool {
        self.text.text() != self.opened
    }

    /// The simple editor's rows, when it is the one shown.
    pub fn shown_rows(&self) -> Option<&Rows> {
        self.rows
            .as_ref()
            .ok()
            .filter(|_| self.simple && self.fault.is_none())
    }

    /// Takes a press or a key; true when the text changed.
    pub(super) fn typed(&mut self, action: Action) -> bool {
        let edits = action.is_edit();
        self.text.perform(action);
        if edits {
            self.rows = diagram_rows::read(&self.text.text());
            self.said = None;
        }
        edits
    }

    /// Makes one change in the simple editor; only this rewrites the text.
    pub(super) fn row(&mut self, change: &RowChange) -> bool {
        self.menu = None;
        self.removing = None;
        let Ok(rows) = &self.rows else {
            return false;
        };
        if edit::full(rows, change) {
            self.said = Some(format!("A diagram holds {} rows.", edit::ROWS_MAX));
            return false;
        }
        let next = edit::apply(rows, change);
        if next == *rows {
            return false;
        }
        let text = diagram_rows::print(&next);
        let long = text.chars().count();
        if long > self.room && long > self.text.text().chars().count() {
            self.said = Some("No room left: a note holds 20,000 characters.".into());
            return false;
        }
        self.text = Content::with_text(&text);
        self.rows = Ok(next);
        self.said = None;
        true
    }

    fn ask(&mut self, colors: Colors) -> u64 {
        self.colors = colors;
        self.run = RUNS.fetch_add(1, Ordering::Relaxed);
        self.latest.store(self.run, Ordering::Relaxed);
        self.run
    }

    /// Draws the text away from the window's thread once typing pauses; only the newest text is drawn.
    pub(super) fn draw(&mut self, colors: Colors) -> Task<Msg> {
        let run = self.ask(colors);
        let wait = self.picture.is_some() || self.fault.is_some();
        let latest = self.latest.clone();
        let source = self.source();
        crate::work::perform(
            async move {
                if wait {
                    tokio::time::sleep(PAUSE).await;
                }
                (latest.load(Ordering::Relaxed) == run).then(|| draw::paint(&source, colors))
            },
            |drawn| drawn,
        )
        .then(move |drawn| match drawn {
            Some(drawn) => Task::done(wrap(DiagramMsg::Drawn(run, drawn))),
            None => Task::none(),
        })
    }

    /// Takes a drawing, unless a newer one was asked for.
    pub(super) fn accept(&mut self, run: u64, drawn: Result<Picture, Fault>) {
        if run != self.run {
            return;
        }
        match drawn {
            Ok(picture) => {
                self.picture = Some(picture);
                self.fault = None;
            }
            Err(fault) => self.fault = Some(fault),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_drawing_is_ignored_and_a_fault_keeps_the_last_good_one() {
        let colors = Colors::default();
        let mut draft = Draft::new(Goal::Fresh, None, "flowchart TD\n    A-->B");
        let old = draft.ask(colors);
        let new = draft.ask(colors);
        draft.accept(old, draw::paint("flowchart TD\n    A-->B", colors));
        assert!(draft.picture.is_none());
        draft.accept(new, draw::paint("flowchart TD\n    A-->B", colors));
        let next = draft.ask(colors);
        draft.accept(next, draw::paint("nonsense", colors));
        assert!(draft.picture.is_some() && draft.fault.is_some());
        assert!(!draft.changed());
    }
}
