//! A badge sliding into a merged pill from the right on the spring, after its turn comes.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::{window, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::time::{Duration, Instant};

const FROM: f32 = 26.0;
const TIME: Duration = Duration::from_millis(450);

pub struct SlideIn<'a, M> {
    content: Element<'a, M>,
    delay: Duration,
    /// A new number slides it in again.
    key: u64,
}

pub fn slide_in<'a, M>(
    content: impl Into<Element<'a, M>>,
    delay: Duration,
    key: u64,
) -> SlideIn<'a, M> {
    SlideIn {
        content: content.into(),
        delay,
        key,
    }
}

#[derive(Default)]
struct State(Option<(u64, Instant)>);

impl<'a, M: 'a> Widget<M, Theme, Renderer> for SlideIn<'a, M> {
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
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        if state.0.is_none_or(|(key, _)| key != self.key) {
            state.0 = Some((self.key, Instant::now()));
        }
        if state
            .0
            .is_some_and(|(_, since)| motion::moving(since, self.delay + TIME))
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
        let started = tree.state.downcast_ref::<State>().0;
        let offset = match started {
            _ if motion::reduced() => 0.0,
            // Its turn has not come.
            Some((_, since)) if since.elapsed() >= self.delay => {
                FROM * (1.0 - motion::sprung(since + self.delay, TIME))
            }
            _ => return,
        };
        let child = layout.children().next().unwrap();
        renderer.with_layer(*viewport, |renderer| {
            renderer.with_translation(Vector::new(offset, 0.0), |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    child,
                    cursor,
                    viewport,
                );
            });
        });
    }
}

impl<'a, M: 'a> From<SlideIn<'a, M>> for Element<'a, M> {
    fn from(badge: SlideIn<'a, M>) -> Self {
        Element::new(badge)
    }
}
