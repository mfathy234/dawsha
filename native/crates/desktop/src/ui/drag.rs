//! Wraps a block that can be dragged, dropped on, or both (Electron's `drag.ts`). A drag starts
//! once the pressed pointer moves past a threshold; the window decides what a drop does.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::Quad;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Renderer as _, Shell};
use iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    Vector,
};
use std::time::{Duration, Instant};

const THRESHOLD: f32 = 6.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const LINE: f32 = 2.0;

/// Where the landing place is shown on a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Ring,
    Above,
    Below,
    Before,
}

pub struct Drag<'a, M> {
    content: Element<'a, M>,
    on_start: Option<M>,
    on_drop: Option<M>,
    on_click: Option<M>,
    on_double: Option<M>,
    on_over: Option<Box<dyn Fn(bool) -> M + 'a>>,
    /// Whether a press a child took may still become a drag.
    through: bool,
    keep_right: f32,
    mark: Option<(Mark, Color)>,
    veil: Option<Color>,
}

pub fn drag<'a, M>(content: impl Into<Element<'a, M>>) -> Drag<'a, M> {
    Drag {
        content: content.into(),
        on_start: None,
        on_drop: None,
        on_click: None,
        on_double: None,
        on_over: None,
        through: false,
        keep_right: 0.0,
        mark: None,
        veil: None,
    }
}

impl<'a, M> Drag<'a, M> {
    /// Lets the block be picked up.
    pub fn source(mut self, on_start: M, on_drop: M) -> Self {
        self.on_start = Some(on_start);
        self.on_drop = Some(on_drop);
        self
    }
    /// A press and release without a drag, outside the children's own controls.
    pub fn on_click(mut self, message: M) -> Self {
        self.on_click = Some(message);
        self
    }
    /// Two clicks in quick succession.
    pub fn on_double_click(mut self, message: M) -> Self {
        self.on_double = Some(message);
        self
    }
    /// Told when the pointer comes over the block and when it leaves.
    pub fn target(mut self, on_over: impl Fn(bool) -> M + 'a) -> Self {
        self.on_over = Some(Box::new(on_over));
        self
    }
    /// For a block that is itself pressable: a drag may start on it, except in `keep_right`
    /// pixels at its right edge, where its buttons are.
    pub fn through(mut self, keep_right: f32) -> Self {
        self.through = true;
        self.keep_right = keep_right;
        self
    }
    pub fn mark(mut self, mark: Option<(Mark, Color)>) -> Self {
        self.mark = mark;
        self
    }
    /// Fades the block while it is carried.
    pub fn veil(mut self, color: Option<Color>) -> Self {
        self.veil = color;
        self
    }
}

#[derive(Default)]
struct State {
    from: Option<Point>,
    dragging: bool,
    over: bool,
    clicked: Option<Instant>,
}

impl<'a, M: Clone + 'a> Widget<M, Theme, Renderer> for Drag<'a, M> {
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        let bounds = layout.bounds();
        let released = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        );
        // The release that ends a drag must not press anything under it.
        let carried = released && tree.state.downcast_ref::<State>().dragging;
        let below = if carried {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            below,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let taken = shell.is_event_captured();
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(bounds) && cursor.is_over(*viewport);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                let spare = cursor
                    .position()
                    .filter(|p| p.x < bounds.x + bounds.width - self.keep_right);
                state.from = spare.filter(|_| self.through || !taken);
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let (Some(from), false, Some(start)) =
                    (state.from, state.dragging, &self.on_start)
                {
                    if from.distance(*position) >= THRESHOLD {
                        state.dragging = true;
                        shell.publish(start.clone());
                    }
                }
                if let Some(on_over) = &self.on_over {
                    if over != state.over {
                        state.over = over;
                        shell.publish(on_over(over));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let pressed = state.from.take().is_some();
                if std::mem::take(&mut state.dragging) {
                    if let Some(drop) = &self.on_drop {
                        shell.publish(drop.clone());
                    }
                    shell.capture_event();
                } else if pressed && over {
                    let twice = state.clicked.is_some_and(|at| at.elapsed() < DOUBLE_CLICK);
                    state.clicked = (!twice).then(Instant::now);
                    let message = match &self.on_double {
                        Some(double) if twice => Some(double),
                        _ => self.on_click.as_ref(),
                    };
                    if let Some(message) = message {
                        shell.publish(message.clone());
                    }
                }
            }
            // A drop outside the window lands nowhere.
            Event::Mouse(mouse::Event::CursorLeft) if state.over => {
                state.over = false;
                if let Some(on_over) = &self.on_over {
                    shell.publish(on_over(false));
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        // Only over itself: a stack hides the pointer from the layers under one that claims it.
        if tree.state.downcast_ref::<State>().dragging && cursor.is_over(layout.bounds()) {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        if self.mark.is_none() && self.veil.is_none() {
            return;
        }
        let bounds = layout.bounds();
        renderer.with_layer(bounds, |renderer| {
            if let Some(veil) = self.veil {
                renderer.fill_quad(
                    Quad {
                        bounds,
                        ..Quad::default()
                    },
                    Background::Color(veil),
                );
            }
            let Some((mark, color)) = self.mark else {
                return;
            };
            let line = |x, y, width, height| Quad {
                bounds: Rectangle {
                    x,
                    y,
                    width,
                    height,
                },
                ..Quad::default()
            };
            let quad = match mark {
                Mark::Ring => Quad {
                    bounds,
                    border: Border {
                        color,
                        width: LINE,
                        radius: super::tokens::R_CARD.into(),
                    },
                    ..Quad::default()
                },
                Mark::Above => line(bounds.x, bounds.y, bounds.width, LINE),
                Mark::Below => line(
                    bounds.x,
                    bounds.y + bounds.height - LINE,
                    bounds.width,
                    LINE,
                ),
                Mark::Before => line(bounds.x, bounds.y, LINE, bounds.height),
            };
            let fill = if mark == Mark::Ring {
                Color::TRANSPARENT
            } else {
                color
            };
            renderer.fill_quad(quad, Background::Color(fill));
        });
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
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, M: Clone + 'a> From<Drag<'a, M>> for Element<'a, M> {
    fn from(drag: Drag<'a, M>) -> Self {
        Element::new(drag)
    }
}
