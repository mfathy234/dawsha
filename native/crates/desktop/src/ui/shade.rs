//! A session's state mark or its word, whose colour eases to the new state's instead of switching. The words
//! inside must have no colour of their own.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::animation::Animation;
use iced::{
    window, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme,
};
use std::time::Instant;

/// The colours of a state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tones {
    /// The words, and the ring round the box when it has one.
    pub ink: Color,
    /// The box behind them.
    pub fill: Color,
}

pub struct Shade<'a, M> {
    content: Element<'a, M>,
    /// Whose state this is: another one in the same place takes its colour at once.
    of: u64,
    tones: Tones,
    radius: f32,
    ring: f32,
}

/// `content` in `tones`, on a box of `radius` with a ring `ring` wide.
pub fn shade<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    of: u64,
    tones: Tones,
    radius: f32,
    ring: f32,
) -> Element<'a, M> {
    Element::new(Shade {
        content: content.into(),
        of,
        tones,
        radius,
        ring,
    })
}

#[derive(Default)]
struct State {
    of: u64,
    from: Option<Tones>,
    to: Option<Tones>,
    progress: Option<Animation<bool>>,
}

impl State {
    fn current(&self, now: Instant) -> Option<Tones> {
        let to = self.to?;
        let (Some(from), Some(progress)) = (self.from, &self.progress) else {
            return Some(to);
        };
        let t = motion::value(progress, now);
        let mix = |a: Color, b: Color| Color {
            r: a.r + (b.r - a.r) * t,
            g: a.g + (b.g - a.g) * t,
            b: a.b + (b.b - a.b) * t,
            a: a.a + (b.a - a.a) * t,
        };
        Some(Tones {
            ink: mix(from.ink, to.ink),
            fill: mix(from.fill, to.fill),
        })
    }
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Shade<'a, M> {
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
        if state.of != self.of || state.to != Some(self.tones) {
            state.from = state.current(now).filter(|_| state.of == self.of);
            state.progress = state
                .from
                .map(|_| motion::flag(false, motion::STATE).go(true, now));
            state.of = self.of;
            state.to = Some(self.tones);
            shell.request_redraw();
        } else if matches!(event, Event::Window(window::Event::RedrawRequested(_)))
            && state.progress.as_ref().is_some_and(|p| p.is_animating(now))
        {
            shell.request_redraw();
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let tones = state
            .current(Instant::now())
            .filter(|_| state.of == self.of)
            .unwrap_or(self.tones);
        if tones.fill.a > 0.0 || self.ring > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        color: tones.ink,
                        width: self.ring,
                        radius: self.radius.into(),
                    },
                    ..renderer::Quad::default()
                },
                Background::Color(tones.fill),
            );
        }
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            &renderer::Style {
                text_color: tones.ink,
            },
            layout.children().next().unwrap(),
            cursor,
            viewport,
        );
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
}
