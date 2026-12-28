//! The open drawing: tool, colour, history and what is being asked. The sheet's pixels are cached
//! here and thrown away only when the finished items change.

use super::history::{self, Full, History, Items};
use super::model::{Ink, Item, Mark, Pt, Rect, Shape, Weight, NAME_MAX, STROKE_POINTS_MAX};
use super::model::{WORDS_MAX, WORDS_SIZE};
use super::svg;
use iced::widget::canvas::Cache;
use iced::{Point, Size};
use std::cell::Cell;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    Select,
    #[default]
    Pen,
    Line,
    Arrow,
    Box,
    Words,
    Eraser,
}

/// Words being typed: where they go on the sheet and where the box stands over it.
#[derive(Debug, Clone, PartialEq)]
pub struct Typing {
    pub at: Pt,
    pub screen: Point,
    pub scale: f32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Clear,
    Discard,
}

/// How sheet units become the canvas's pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub scale: f32,
    pub offset: [f32; 2],
}

impl View {
    const MARGIN: f32 = 40.0;
    const CLOSEST: f32 = 1.5;

    pub fn fitted(size: Size, extent: Rect) -> Self {
        let all = extent.grown(Self::MARGIN);
        let scale = (size.width / all.width())
            .min(size.height / all.height())
            .clamp(0.01, Self::CLOSEST);
        Self {
            scale,
            offset: [
                size.width / 2.0 - (all.x0 + all.x1) / 2.0 * scale,
                size.height / 2.0 - (all.y0 + all.y1) / 2.0 * scale,
            ],
        }
    }

    pub fn screen(self, p: Pt) -> Point {
        Point::new(
            p[0] * self.scale + self.offset[0],
            p[1] * self.scale + self.offset[1],
        )
    }

    pub fn sheet(self, p: Point) -> Pt {
        [
            (p.x - self.offset[0]) / self.scale,
            (p.y - self.offset[1]) / self.scale,
        ]
    }
}

#[derive(Debug, Clone)]
pub enum EditorMsg {
    Tool(Tool),
    Ink(Ink),
    Weight(Weight),
    Name(String),
    /// A finished gesture.
    Add(Mark),
    /// Items the eraser went over; `first` starts a new step.
    Erase {
        gone: Vec<Arc<Item>>,
        first: bool,
    },
    Select(Option<Arc<Item>>),
    Move(Arc<Item>, f32, f32),
    WordsAt {
        at: Pt,
        screen: Point,
        scale: f32,
    },
    Typed(String),
    WordsDone,
    Undo,
    Redo,
    DeleteSelected,
    AskClear,
    Clear,
    KeepIt,
    Full(Full),
}

#[derive(Debug)]
pub struct Editor {
    pub name: String,
    pub history: History,
    pub tool: Tool,
    pub ink: Ink,
    pub weight: Weight,
    /// A sheet of this size fills the canvas, whatever is drawn: marks on a picture stay where they are.
    pub frame: Option<Size>,
    pub selected: Option<usize>,
    pub typing: Option<Typing>,
    pub ask: Option<Ask>,
    /// What the line under the sheet says instead of its usual words.
    pub said: Option<String>,
    first_name: String,
    first: Arc<Items>,
    /// The finished items, drawn once.
    pub(super) cache: Cache,
    /// The colours the cache was drawn in.
    pub(super) painted: Cell<u64>,
    view: Cell<Option<(Size, View)>>,
    repaints: u64,
}

impl Editor {
    pub fn new(name: &str, items: Items) -> Self {
        let history = History::new(items);
        Self {
            name: name.to_string(),
            first_name: name.to_string(),
            first: history.now().clone(),
            history,
            tool: Tool::default(),
            ink: Ink::default(),
            weight: Weight::default(),
            frame: None,
            selected: None,
            typing: None,
            ask: None,
            said: None,
            cache: Cache::new(),
            painted: Cell::new(0),
            view: Cell::new(None),
            repaints: 0,
        }
    }

    pub fn items(&self) -> &Items {
        self.history.now()
    }

    /// How many times the finished items had to be drawn again.
    pub fn repaints(&self) -> u64 {
        self.repaints
    }

    pub fn changed(&self) -> bool {
        self.name != self.first_name
            || !Arc::ptr_eq(self.history.now(), &self.first)
            || self
                .typing
                .as_ref()
                .is_some_and(|t| !t.text.trim().is_empty())
    }

    /// The view for a sheet of `size`: fitted when first shown and when the size changes.
    pub fn view_for(&self, size: Size) -> View {
        if let Some(frame) = self.frame {
            return View {
                scale: size.width / frame.width,
                offset: [0.0, 0.0],
            };
        }
        match self.view.get() {
            Some((was, view)) if was == size => view,
            _ => {
                let view = View::fitted(size, svg::extent(self.items()));
                self.view.set(Some((size, view)));
                view
            }
        }
    }

    fn repaint(&mut self) {
        self.cache.clear();
        self.repaints += 1;
    }

    fn show(&mut self, history: History) {
        self.history = history;
        self.repaint();
    }

    fn commit(&mut self, next: Items) {
        self.selected = None;
        self.said = None;
        self.show(self.history.commit(next));
    }

    fn at(&self, item: &Arc<Item>) -> Option<usize> {
        self.items().iter().position(|i| Arc::ptr_eq(i, item))
    }

    fn add(&mut self, mark: Mark) {
        if !mark.valid() {
            return;
        }
        let long = mark.points() >= STROKE_POINTS_MAX;
        match history::added(self.items(), Item::new(mark)) {
            Ok(next) => {
                self.commit(next);
                if long {
                    self.said = Some("That pen line is as long as one can be.".to_string());
                }
            }
            Err(full) => self.said = Some(full.words().to_string()),
        }
    }

    fn erase(&mut self, gone: &[Arc<Item>], first: bool) {
        let places: Vec<usize> = gone.iter().filter_map(|item| self.at(item)).collect();
        if places.is_empty() {
            return;
        }
        let next = history::without(self.items(), &places);
        match first {
            true => self.commit(next),
            false => self.show(self.history.amend(next)),
        }
    }

    fn select(&mut self, item: Option<&Arc<Item>>) {
        let selected = item.and_then(|item| self.at(item));
        if selected != self.selected {
            self.selected = selected;
            self.repaint();
        }
    }

    fn shift(&mut self, item: &Arc<Item>, dx: f32, dy: f32) {
        let Some(at) = self.at(item) else {
            return;
        };
        self.commit(history::moved(self.items(), at, dx, dy));
        self.selected = Some(at);
    }

    /// Puts the words being typed on the sheet.
    pub fn finish_words(&mut self) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        let words = super::block::one_line(&typing.text, WORDS_MAX);
        if !words.is_empty() {
            self.add(Mark {
                c: self.ink,
                w: self.weight,
                shape: Shape::Words {
                    at: typing.at,
                    s: words,
                },
            });
        }
    }

    fn start_words(&mut self, at: Pt, screen: Point, scale: f32) {
        self.finish_words();
        self.typing = Some(Typing {
            at: [at[0], at[1] + WORDS_SIZE / 3.0],
            screen,
            scale,
            text: String::new(),
        });
    }

    fn type_words(&mut self, text: String) {
        let Some(typing) = self.typing.as_mut() else {
            return;
        };
        if text.chars().count() <= WORDS_MAX {
            typing.text = text;
        } else {
            self.said = Some("Words hold 200 characters.".to_string());
        }
    }

    fn delete_selected(&mut self) {
        if let Some(at) = self.selected {
            self.commit(history::without(self.items(), &[at]));
        }
    }

    fn step(&mut self, next: History) {
        self.selected = None;
        self.typing = None;
        self.said = None;
        self.show(next);
    }

    pub fn update(&mut self, message: EditorMsg) {
        match message {
            EditorMsg::Tool(tool) => {
                self.finish_words();
                self.tool = tool;
                self.select(None);
            }
            EditorMsg::Ink(ink) => self.ink = ink,
            EditorMsg::Weight(weight) => self.weight = weight,
            EditorMsg::Name(name) => {
                if name.chars().count() <= NAME_MAX {
                    self.name = name;
                }
            }
            EditorMsg::Add(mark) => self.add(mark),
            EditorMsg::Erase { gone, first } => self.erase(&gone, first),
            EditorMsg::Select(item) => {
                self.finish_words();
                self.select(item.as_ref());
            }
            EditorMsg::Move(item, dx, dy) => self.shift(&item, dx, dy),
            EditorMsg::WordsAt { at, screen, scale } => self.start_words(at, screen, scale),
            EditorMsg::Typed(text) => self.type_words(text),
            EditorMsg::WordsDone => self.finish_words(),
            EditorMsg::Undo => {
                if self.history.can_undo() {
                    self.step(self.history.undone());
                }
            }
            EditorMsg::Redo => {
                if self.history.can_redo() {
                    self.step(self.history.redone());
                }
            }
            EditorMsg::DeleteSelected => self.delete_selected(),
            EditorMsg::AskClear => {
                self.finish_words();
                self.ask = (!self.items().is_empty()).then_some(Ask::Clear);
            }
            EditorMsg::Clear => {
                self.ask = None;
                self.commit(Items::new());
            }
            EditorMsg::KeepIt => self.ask = None,
            EditorMsg::Full(full) => self.said = Some(full.words().to_string()),
        }
    }

    /// What Escape does before it cancels the editor; false when there was nothing to put away.
    pub fn escape(&mut self) -> bool {
        if self.typing.take().is_some() || self.ask.take().is_some() {
            return true;
        }
        let had = self.selected.is_some();
        self.select(None);
        had
    }
}
