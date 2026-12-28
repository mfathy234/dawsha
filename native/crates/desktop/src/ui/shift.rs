//! A surface that moves once from a moment on: it comes into its place, or goes out of it. The move is worked out
//! from that moment, so a surface built later (after a scroll or a switch) is simply where it belongs. It is laid
//! out and pressed at its final place; one that is leaving takes no press at all.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::{window, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::time::{Duration, Instant};

/// Where the surface comes from or goes to.
#[derive(Debug, Clone, Copy)]
pub enum Way {
    /// This far below its place.
    Below(f32),
    /// Its own width and this much more to the right.
    Right(f32),
}

pub struct Shift<'a, M> {
    content: Element<'a, M>,
    since: Instant,
    duration: Duration,
    way: Way,
    leaving: bool,
}

/// `content` coming into its place from `way`, from `since` on.
pub fn arrive<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    since: Instant,
    duration: Duration,
    way: Way,
) -> Element<'a, M> {
    Element::new(Shift {
        content: content.into(),
        since,
        duration,
        way,
        leaving: false,
    })
}

/// `content` going out of its place to `way`, from `since` on.
pub fn leave<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    since: Instant,
    duration: Duration,
    way: Way,
) -> Element<'a, M> {
    Element::new(Shift {
        content: content.into(),
        since,
        duration: duration.min(motion::LEAVE),
        way,
        leaving: true,
    })
}

impl<M> Shift<'_, M> {
    fn offset(&self, size: Size) -> Vector {
        let gone = if self.leaving {
            motion::eased(self.since, self.duration)
        } else if matches!(self.way, Way::Right(_)) {
            motion::settled(self.since, self.duration)
        } else {
            motion::sprung(self.since, self.duration)
        };
        let away = |far: f32| {
            if self.leaving {
                far * gone
            } else {
                motion::between(far, 0.0, gone)
            }
        };
        match self.way {
            Way::Below(far) => Vector::new(0.0, away(far)),
            Way::Right(more) => Vector::new(away(size.width + more), 0.0),
        }
    }
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Shift<'a, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }
    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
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
        self.content.as_widget_mut().layout(tree, renderer, limits)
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
            .operate(tree, layout, renderer, operation);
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
        let redraw = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if redraw && motion::moving(self.since, self.duration) {
            shell.request_redraw();
        }
        // One that is leaving only draws itself out; nothing inside it is pressed or asks for more frames after.
        if !self.leaving || redraw && motion::moving(self.since, self.duration) {
            self.content.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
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
        // Gone for good: nothing is left to draw while the view still holds it.
        if self.leaving && !motion::moving(self.since, self.duration) {
            return;
        }
        let offset = self.offset(layout.bounds().size());
        renderer.with_translation(offset, |renderer| {
            self.content
                .as_widget()
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        });
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.leaving {
            return mouse::Interaction::None;
        }
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        if self.leaving {
            return None;
        }
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}
