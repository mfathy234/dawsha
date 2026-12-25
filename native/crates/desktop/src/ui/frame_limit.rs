//! Keeps a window's animations to the pace of a fast screen. The windows do not wait for their screens, so that a slow
//! one never holds up the other; without a limit an animation would then draw as often as the processor allows.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell, Widget};
use iced::window::{self, RedrawRequest};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::time::{Duration, Instant};

/// The time between two frames of an animation: a little under a frame at 165 a second.
const FRAME: Duration = Duration::from_millis(6);

/// `content`, the whole of a window, drawing at most once every [`FRAME`] of its own accord.
pub fn frame_limit<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Limit {
        content: content.into(),
    })
}

struct Limit<'a, M> {
    content: Element<'a, M>,
}

/// Stands in for [`frame_limit`]'s content while its window is minimised, and keeps what that content remembers, such
/// as scrolling and typed text. `wake` is sent when the window is about to be drawn again, before the first picture.
pub fn asleep<'a, M: Clone + 'a>(wake: M) -> Element<'a, M> {
    Element::new(Asleep { wake })
}

struct Asleep<M> {
    wake: M,
}

impl<M: Clone> Widget<M, Theme, Renderer> for Asleep<M> {
    // The same tag as `Limit`, so the tree under it stays.
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Pace>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Pace::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::empty()]
    }

    fn diff(&self, _tree: &mut Tree) {}

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        // A minimised window has no size.
        let bounds = layout.bounds();
        let drawn = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if drawn && bounds.width >= 1.0 && bounds.height >= 1.0 {
            shell.publish(self.wake.clone());
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

#[derive(Debug, Default)]
pub struct Pace {
    drawn: Option<Instant>,
    /// The frame already promised to an animation.
    due: Option<Instant>,
}

impl Pace {
    /// When to draw, given what the content asked for while it heard an event at `now`.
    pub fn answer(&mut self, asked: RedrawRequest, now: Instant) -> RedrawRequest {
        self.due = self.due.filter(|due| *due > now);
        let at = match asked {
            RedrawRequest::Wait => return asked,
            RedrawRequest::NextFrame => self.drawn.map_or(now, |drawn| drawn + FRAME),
            RedrawRequest::At(at) => at,
        };
        // A later wish must not put off the frame an animation is waiting for.
        let at = self.due.map_or(at, |due| due.min(at));
        if at <= now {
            return RedrawRequest::NextFrame;
        }
        self.due = Some(at);
        RedrawRequest::At(at)
    }

    fn hear(&mut self, event: &Event) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            self.drawn = Some(*now);
            self.due = None;
        }
    }

    fn settle<M>(&mut self, shell: &mut Shell<'_, M>) {
        let request = self.answer(shell.redraw_request(), Instant::now());
        Shell::replace_redraw_request(shell, request);
    }
}

impl<M> Widget<M, Theme, Renderer> for Limit<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Pace>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Pace::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.content]);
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
        let pace = tree.state.downcast_mut::<Pace>();
        pace.hear(event);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        pace.settle(shell);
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
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let pace = tree.state.downcast_mut::<Pace>();
        let content = self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )?;
        Some(overlay::Element::new(Box::new(Over { content, pace })))
    }
}

/// The menus and dialogs over the window, held to the same pace.
struct Over<'a, M> {
    content: overlay::Element<'a, M, Theme, Renderer>,
    pace: &'a mut Pace,
}

impl<M> overlay::Overlay<M, Theme, Renderer> for Over<'_, M> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        self.content.as_overlay_mut().layout(renderer, bounds)
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content
            .as_overlay_mut()
            .operate(layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        self.pace.hear(event);
        self.content
            .as_overlay_mut()
            .update(event, layout, cursor, renderer, clipboard, shell);
        self.pace.settle(shell);
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_overlay()
            .mouse_interaction(layout, cursor, renderer)
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.content
            .as_overlay()
            .draw(renderer, theme, style, layout, cursor);
    }

    fn overlay<'b>(
        &'b mut self,
        layout: Layout<'b>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let content = self.content.as_overlay_mut().overlay(layout, renderer)?;
        Some(overlay::Element::new(Box::new(Over {
            content,
            pace: self.pace,
        })))
    }

    fn index(&self) -> f32 {
        self.content.as_overlay().index()
    }
}
