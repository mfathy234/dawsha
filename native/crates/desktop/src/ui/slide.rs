//! The selection indicator shared by the view switch, segmented controls and tabs: one pill
//! (or tab fill) drawn under a row of items that slides to the chosen item instead of jumping.
//! It moves only when the choice changes; a resize, a new neighbour or a scroll puts it in place at once.
//! The lit row of a list uses it too ([`glide`]) and moves only when a key chose the row.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::animation::Animation;
use iced::{
    window, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Shadow, Size,
    Theme, Vector,
};
use std::time::Instant;

/// What the indicator looks like.
#[derive(Debug, Clone, Copy)]
pub enum Mark {
    /// A filled pill behind the chosen item.
    Pill {
        fill: Color,
        edge: Color,
        radius: iced::border::Radius,
    },
    /// A thick line of chalk under the chosen item.
    Line { color: Color },
    /// A rounded fill behind the chosen tab, `inset` in from its top and bottom.
    Tab {
        fill: Color,
        edge: Color,
        inset: f32,
    },
    /// A list's lit row, `inset` in from its sides.
    Row {
        fill: Color,
        inset: f32,
        radius: f32,
    },
}

/// A row of items with a sliding indicator. Build with [`slide`].
pub struct Slide<'a, M> {
    content: Element<'a, M>,
    selected: Option<usize>,
    mark: Mark,
    /// For a list: the lit row's own number, which stays when the rows around it are built or dropped.
    row: Option<usize>,
}

/// `items` (a row whose children are the items) with `mark` under item `selected`.
pub fn slide<'a, M>(
    items: impl Into<Element<'a, M>>,
    selected: Option<usize>,
    mark: Mark,
) -> Slide<'a, M> {
    Slide {
        content: items.into(),
        selected,
        mark,
        row: None,
    }
}

/// `items` (a column of rows) with `mark` under child `selected`, the row numbered `row`. The mark glides
/// when an arrow or paging key moved it and jumps otherwise.
pub fn glide<'a, M>(
    items: impl Into<Element<'a, M>>,
    selected: Option<usize>,
    row: usize,
    mark: Mark,
) -> Slide<'a, M> {
    Slide {
        row: Some(row),
        ..slide(items, selected, mark)
    }
}

#[derive(Default)]
struct State {
    from: Option<Rectangle>,
    to: Option<Rectangle>,
    progress: Option<Animation<bool>>,
    /// The choice and the number of items `to` was worked out from.
    chosen: Option<(Option<usize>, usize)>,
    /// The last key or pointer move was a key that moves a list's lit row.
    by_key: bool,
}

fn steps(event: &Event) -> Option<bool> {
    use iced::keyboard::{self, key::Named, Key};
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => Some(matches!(
            key,
            Key::Named(
                Named::ArrowUp
                    | Named::ArrowDown
                    | Named::Home
                    | Named::End
                    | Named::PageUp
                    | Named::PageDown
                    | Named::Tab
            )
        )),
        Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::WheelScrolled { .. }) => {
            Some(false)
        }
        _ => None,
    }
}

/// How thick the line round the mark is.
fn line(edge: Color) -> f32 {
    if edge.a > 0.0 {
        super::paper::line_width()
    } else {
        0.0
    }
}

fn count(layout: Layout<'_>) -> usize {
    layout
        .children()
        .next()
        .map_or(0, |row| row.children().count())
}

fn lerp(a: Rectangle, b: Rectangle, t: f32) -> Rectangle {
    let f = |x: f32, y: f32| motion::between(x, y, t);
    Rectangle {
        x: f(a.x, b.x),
        y: f(a.y, b.y),
        width: f(a.width, b.width),
        height: f(a.height, b.height),
    }
}

/// The chosen item's bounds, relative to the row so scrolling and moving windows do not animate.
fn target(layout: Layout<'_>, selected: Option<usize>) -> Option<Rectangle> {
    let row = layout.children().next()?;
    let origin = layout.bounds().position();
    let item = row.children().nth(selected?)?.bounds();
    Some(Rectangle {
        x: item.x - origin.x,
        y: item.y - origin.y,
        ..item
    })
}

impl State {
    fn current(&self, now: Instant) -> Option<Rectangle> {
        let to = self.to?;
        match (&self.from, &self.progress) {
            (Some(from), Some(p)) => Some(lerp(*from, to, motion::value(p, now))),
            _ => Some(to),
        }
    }
    fn animating(&self, now: Instant) -> bool {
        self.progress.as_ref().is_some_and(|p| p.is_animating(now))
    }
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Slide<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let now = Instant::now();
        let state = tree.state.downcast_mut::<State>();
        if let Some(by_key) = steps(event) {
            state.by_key = by_key;
        }
        let goal = target(layout, self.selected);
        let chosen = match self.row {
            Some(row) => (Some(row), 0),
            None => (self.selected, count(layout)),
        };
        let switched = state
            .chosen
            .is_some_and(|was| was.0 != chosen.0 && was.1 == chosen.1);
        let moves = switched && (self.row.is_none() || state.by_key);
        state.chosen = Some(chosen);
        if goal != state.to {
            // Start from wherever the indicator is now, so an interrupted move retargets smoothly.
            state.from = match (state.current(now), goal) {
                (Some(here), Some(_)) if moves => Some(here),
                _ => None,
            };
            let by_row = self.row.is_some();
            state.progress = state.from.zip(goal).map(|(from, to)| {
                let animation = if by_row {
                    motion::flag(false, motion::GLIDE)
                } else {
                    let far = (to.x - from.x).hypot(to.y - from.y);
                    motion::spring(false, motion::travel(far))
                };
                animation.go(true, now)
            });
            state.to = goal;
            shell.request_redraw();
        } else if state.animating(now)
            && matches!(event, Event::Window(window::Event::RedrawRequested(_)))
        {
            shell.request_redraw();
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let origin = layout.bounds().position();
        let at = state
            .current(Instant::now())
            .or_else(|| target(layout, self.selected));
        let content = |renderer: &mut Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout.children().next().unwrap(),
                cursor,
                viewport,
            );
        };
        if let Some(r) = at {
            let r = Rectangle {
                x: r.x + origin.x,
                y: r.y + origin.y,
                ..r
            };
            let (bounds, fill, border) = match self.mark {
                Mark::Pill { fill, edge, radius } => (
                    r,
                    fill,
                    Border {
                        color: edge,
                        width: line(edge),
                        radius,
                    },
                ),
                Mark::Line { color } => (
                    Rectangle {
                        x: r.x + 8.0,
                        y: r.y + r.height - 4.0,
                        width: (r.width - 16.0).max(0.0),
                        height: 3.0,
                    },
                    color,
                    Border {
                        radius: 1.5.into(),
                        ..Border::default()
                    },
                ),
                Mark::Tab { fill, edge, inset } => (
                    Rectangle {
                        y: r.y + inset,
                        height: (r.height - inset * 2.0).max(0.0),
                        ..r
                    },
                    fill,
                    Border {
                        color: edge,
                        width: line(edge),
                        radius: super::tokens::R_CONTROL.into(),
                    },
                ),
                Mark::Row {
                    fill,
                    inset,
                    radius,
                } => (
                    Rectangle {
                        x: r.x + inset,
                        width: (r.width - inset * 2.0).max(0.0),
                        ..r
                    },
                    fill,
                    Border {
                        radius: radius.into(),
                        ..Border::default()
                    },
                ),
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border,
                    shadow: Shadow::default(),
                    snap: true,
                },
                Background::Color(fill),
            );
        }
        content(renderer);
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().unwrap(),
            cursor,
            viewport,
            renderer,
        )
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: 'a> From<Slide<'a, M>> for Element<'a, M> {
    fn from(slide: Slide<'a, M>) -> Self {
        Element::new(slide)
    }
}
