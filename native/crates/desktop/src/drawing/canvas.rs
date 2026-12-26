//! The sheet. A gesture lives in the widget until the button is released, so moving the pointer
//! sends no message and only the live layer is drawn again.

use super::editor::{Editor, EditorMsg, Tool, View};
use super::history::{self, Full};
use super::model::{Item, Mark, Pt, Shape, POINTS_MAX, STROKE_POINTS_MAX, WORDS_SIZE};
use super::stroke::{self, Seg};
use super::svg::Colors;
use iced::widget::canvas::{self, Action, Frame, LineCap, LineJoin, Path, Stroke};
use iced::widget::text::{LineHeight, Shaping};
use iced::{
    alignment, mouse, touch, Color, Event, Pixels, Point, Rectangle, Renderer, Size, Theme,
};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Screen pixels around a line that still take it.
const TOLERANCE: f32 = 7.0;
/// Sheet units under which a line or box is a slip.
const SHORTEST: f32 = 4.0;

pub struct Sheet<'a, M> {
    pub editor: &'a Editor,
    pub colors: Colors,
    /// The fill behind the selected item.
    pub marked: Color,
    pub send: Box<dyn Fn(EditorMsg) -> M + 'a>,
}

#[derive(Debug, Clone)]
pub enum Held {
    Pen { points: Vec<Pt>, budget: usize },
    Shape { tool: Tool, from: Pt, to: Pt },
    Erase { any: bool },
    Move { item: Arc<Item>, from: Pt, to: Pt },
}

#[derive(Default)]
pub struct State {
    held: Option<Held>,
    finger: Option<touch::Finger>,
}

enum Input {
    Down(Point),
    Move(Point),
    Up,
}

impl<M> Sheet<'_, M> {
    fn mark(&self, shape: Shape) -> Mark {
        Mark {
            c: self.editor.ink,
            w: self.editor.weight,
            shape,
        }
    }

    fn shape(&self, tool: Tool, a: Pt, b: Pt) -> Mark {
        self.mark(match tool {
            Tool::Arrow => Shape::Arrow { a, b },
            Tool::Box => Shape::Box { a, b },
            _ => Shape::Line { a, b },
        })
    }

    fn top(&self, at: Pt, view: View) -> Option<&Arc<Item>> {
        let reach = TOLERANCE / view.scale;
        self.editor.items().iter().rev().find(|i| i.hit(at, reach))
    }

    fn under(&self, at: Pt, view: View) -> Vec<Arc<Item>> {
        let reach = TOLERANCE / view.scale;
        let items = self.editor.items().iter();
        items.filter(|i| i.hit(at, reach)).cloned().collect()
    }

    /// The message a gesture leaves behind when it ends.
    fn finish(&self, held: Held) -> Option<EditorMsg> {
        match held {
            Held::Pen { points, .. } => {
                Some(EditorMsg::Add(self.mark(Shape::Stroke { p: points })))
            }
            Held::Shape { tool, from, to } => ((to[0] - from[0]).hypot(to[1] - from[1]) > SHORTEST)
                .then(|| EditorMsg::Add(self.shape(tool, from, to))),
            Held::Move { item, from, to } => {
                (from != to).then(|| EditorMsg::Move(item, to[0] - from[0], to[1] - from[1]))
            }
            Held::Erase { .. } => None,
        }
    }

    /// A press: what is held from now on and what it says at once.
    fn start(&self, at: Pt, screen: Point, view: View) -> (Option<Held>, Option<EditorMsg>) {
        match self.editor.tool {
            Tool::Pen => {
                let used = history::points(self.editor.items());
                let budget = POINTS_MAX.saturating_sub(used).min(STROKE_POINTS_MAX);
                if budget == 0 {
                    return (None, Some(EditorMsg::Full(Full::Points)));
                }
                let points = vec![at];
                (Some(Held::Pen { points, budget }), None)
            }
            tool @ (Tool::Line | Tool::Arrow | Tool::Box) => (
                Some(Held::Shape {
                    tool,
                    from: at,
                    to: at,
                }),
                None,
            ),
            Tool::Eraser => {
                let gone = self.under(at, view);
                let any = !gone.is_empty();
                let message = any.then_some(EditorMsg::Erase { gone, first: true });
                (Some(Held::Erase { any }), message)
            }
            Tool::Select => {
                let item = self.top(at, view).cloned();
                let held = item.clone().map(|item| Held::Move {
                    item,
                    from: at,
                    to: at,
                });
                (held, Some(EditorMsg::Select(item)))
            }
            Tool::Words => {
                let scale = view.scale;
                (None, Some(EditorMsg::WordsAt { at, screen, scale }))
            }
        }
    }

    fn drag(&self, held: &mut Held, at: Pt, view: View) -> Option<EditorMsg> {
        match held {
            Held::Pen { points, budget } => {
                let far = points
                    .last()
                    .is_none_or(|last| stroke::keeps(*last, at, view.scale));
                if far && points.len() < *budget {
                    points.push(at);
                }
                None
            }
            Held::Shape { to, .. } | Held::Move { to, .. } => {
                *to = at;
                None
            }
            Held::Erase { any } => {
                let gone = self.under(at, view);
                if gone.is_empty() {
                    return None;
                }
                let first = !std::mem::replace(any, true);
                Some(EditorMsg::Erase { gone, first })
            }
        }
    }

    fn input(&self, state: &mut State, input: Input, bounds: Rectangle) -> Option<Action<M>> {
        let view = self.editor.view_for(bounds.size());
        // A point off the sheet is held at its edge, so a line never jumps.
        let local = |p: Point| {
            Point::new(
                (p.x - bounds.x).clamp(0.0, bounds.width),
                (p.y - bounds.y).clamp(0.0, bounds.height),
            )
        };
        let message = match input {
            Input::Down(p) => {
                let screen = local(p);
                let lost = state.held.take().and_then(|held| self.finish(held));
                let (held, message) = self.start(view.sheet(screen), screen, view);
                state.held = held;
                lost.or(message)
            }
            Input::Move(p) => {
                let held = state.held.as_mut()?;
                self.drag(held, view.sheet(local(p)), view)
            }
            Input::Up => {
                let held = state.held.take()?;
                self.finish(held)
            }
        };
        Some(match message {
            Some(message) => Action::publish((self.send)(message)).and_capture(),
            None => Action::request_redraw().and_capture(),
        })
    }

    fn event(&self, state: &mut State, event: &Event, over: Option<Point>) -> Option<Input> {
        match event {
            Event::Mouse(_) if state.finger.is_some() => None,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => over.map(Input::Down),
            Event::Mouse(mouse::Event::CursorMoved { position }) => Some(Input::Move(*position)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => Some(Input::Up),
            Event::Touch(touch::Event::FingerPressed { id, .. }) => {
                let at = over.filter(|_| state.finger.is_none())?;
                state.finger = Some(*id);
                Some(Input::Down(at))
            }
            Event::Touch(touch::Event::FingerMoved { id, position }) => {
                (state.finger == Some(*id)).then_some(Input::Move(*position))
            }
            Event::Touch(
                touch::Event::FingerLifted { id, .. } | touch::Event::FingerLost { id, .. },
            ) => {
                let ours = state.finger == Some(*id);
                if ours {
                    state.finger = None;
                }
                ours.then_some(Input::Up)
            }
            _ => None,
        }
    }

    fn colors_key(&self) -> u64 {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        let c = self.colors;
        for color in [c.ink, c.red, c.blue, c.amber] {
            color.into_rgba8().hash(&mut hash);
        }
        hash.finish()
    }

    fn live(&self, frame: &mut Frame, held: Option<&Held>, view: View) {
        let selected = self
            .editor
            .selected
            .and_then(|i| self.editor.items().get(i));
        if let Some(item) = selected {
            let item = shifted(item, held);
            paint(frame, item.mark(), &self.colors, view);
        }
        match held {
            Some(Held::Pen { points, .. }) => {
                let mark = self.mark(Shape::Stroke { p: Vec::new() });
                pen(frame, points, &mark, &self.colors, view);
            }
            Some(Held::Shape { tool, from, to }) => {
                paint(frame, &self.shape(*tool, *from, *to), &self.colors, view);
            }
            _ => {}
        }
    }
}

/// The item where the drag has taken it.
fn shifted(item: &Arc<Item>, held: Option<&Held>) -> Arc<Item> {
    match held {
        Some(Held::Move {
            item: taken,
            from,
            to,
        }) if Arc::ptr_eq(taken, item) => Arc::new(item.moved(to[0] - from[0], to[1] - from[1])),
        _ => item.clone(),
    }
}

fn pen_stroke(mark: &Mark, colors: &Colors, view: View) -> Stroke<'static> {
    Stroke {
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
            .with_color(colors.get(mark.c))
            .with_width(mark.w.width() * view.scale)
    }
}

fn pen(frame: &mut Frame, points: &[Pt], mark: &Mark, colors: &Colors, view: View) {
    let Some(first) = points.first() else {
        return;
    };
    if points.len() == 1 {
        let dot = Path::circle(view.screen(*first), mark.w.width() * view.scale / 2.0);
        frame.fill(&dot, colors.get(mark.c));
        return;
    }
    let path = Path::new(|path| {
        path.move_to(view.screen(*first));
        for seg in stroke::smooth(points) {
            match seg {
                Seg::Quad { control, end } => {
                    path.quadratic_curve_to(view.screen(control), view.screen(end));
                }
                Seg::Line { end } => path.line_to(view.screen(end)),
            }
        }
    });
    frame.stroke(&path, pen_stroke(mark, colors, view));
}

fn paint(frame: &mut Frame, mark: &Mark, colors: &Colors, view: View) {
    let path = match &mark.shape {
        Shape::Stroke { p } => return pen(frame, p, mark, colors, view),
        Shape::Words { at, s } => return words(frame, *at, s, colors.get(mark.c), view),
        Shape::Line { a, b } => Path::line(view.screen(*a), view.screen(*b)),
        Shape::Arrow { a, b } => Path::new(|path| {
            path.move_to(view.screen(*a));
            path.line_to(view.screen(*b));
            for barb in stroke::barbs(*a, *b, mark.w.width()) {
                path.move_to(view.screen(*b));
                path.line_to(view.screen(barb));
            }
        }),
        Shape::Box { a, b } => {
            let from = view.screen([a[0].min(b[0]), a[1].min(b[1])]);
            let to = view.screen([a[0].max(b[0]), a[1].max(b[1])]);
            let size = Size::new(to.x - from.x, to.y - from.y);
            let round = (4.0 * view.scale)
                .min(size.width / 2.0)
                .min(size.height / 2.0);
            Path::rounded_rectangle(from, size, round.into())
        }
    };
    frame.stroke(&path, pen_stroke(mark, colors, view));
}

fn words(frame: &mut Frame, at: Pt, text: &str, color: Color, view: View) {
    let size = WORDS_SIZE * view.scale;
    let start = view.screen(at);
    frame.fill_text(canvas::Text {
        content: text.to_string(),
        position: Point::new(start.x, start.y - size * 0.35),
        color,
        size: Pixels(size),
        line_height: LineHeight::Relative(1.3),
        font: crate::ui::typo::font_for(text, crate::ui::fonts::ui_medium()),
        align_y: alignment::Vertical::Center,
        shaping: Shaping::Advanced,
        ..canvas::Text::default()
    });
}

impl<M> canvas::Program<M> for Sheet<'_, M> {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        let over = match event {
            Event::Touch(touch::Event::FingerPressed { position, .. }) => {
                bounds.contains(*position).then_some(*position)
            }
            _ => cursor.position().filter(|_| cursor.is_over(bounds)),
        };
        let input = self.event(state, event, over)?;
        self.input(state, input, bounds)
    }

    fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let view = self.editor.view_for(bounds.size());
        let key = self.colors_key();
        if self.editor.painted.replace(key) != key {
            self.editor.cache.clear();
        }
        let selected = self.editor.selected;
        let mut layers = Vec::new();
        if let Some(item) = selected.and_then(|i| self.editor.items().get(i)) {
            let mut back = Frame::new(renderer, bounds.size());
            let around = shifted(item, state.held.as_ref()).bounds().grown(8.0);
            let from = view.screen([around.x0, around.y0]);
            let size = Size::new(around.width() * view.scale, around.height() * view.scale);
            let path = Path::rounded_rectangle(from, size, (8.0 * view.scale).into());
            back.fill(&path, self.marked);
            layers.push(back.into_geometry());
        }
        layers.push(self.editor.cache.draw(renderer, bounds.size(), |frame| {
            for (at, item) in self.editor.items().iter().enumerate() {
                if Some(at) != selected {
                    paint(frame, item.mark(), &self.colors, view);
                }
            }
        }));
        let mut live = Frame::new(renderer, bounds.size());
        self.live(&mut live, state.held.as_ref(), view);
        layers.push(live.into_geometry());
        layers
    }

    fn mouse_interaction(
        &self,
        _state: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        match self.editor.tool {
            Tool::Select => mouse::Interaction::default(),
            Tool::Words => mouse::Interaction::Text,
            _ => mouse::Interaction::Crosshair,
        }
    }
}
