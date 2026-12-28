//! How surfaces arrive: dialogs and notices rise a few pixels into place as they open, a menu comes a few pixels
//! from the control that opened it, and a dialog's scrim fades in, instead of appearing in one frame.

use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::animation::Animation;
use iced::{
    window, Background, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A surface that eases in. Build with [`enter`].
pub struct Enter<'a, M> {
    content: Element<'a, M>,
    rise: f32,
    scrim: Option<Color>,
    duration: Duration,
    /// Set by a menu's layout when it stands above its control, which turns `rise` round.
    above: Option<Rc<Cell<bool>>>,
}

/// `content` arriving from `rise` px below (negative: from above) over `duration`.
pub fn enter<'a, M>(
    content: impl Into<Element<'a, M>>,
    rise: f32,
    duration: Duration,
) -> Enter<'a, M> {
    Enter {
        content: content.into(),
        rise,
        scrim: None,
        duration,
        above: None,
    }
}

/// A menu hung on a control, coming from the control's side: from over it, or from under it when the menu's
/// layout sets `above`.
pub(super) fn hung<'a, M>(
    content: impl Into<Element<'a, M>>,
    above: Rc<Cell<bool>>,
) -> Enter<'a, M> {
    Enter {
        above: Some(above),
        ..enter(content, -motion::MENU_RISE, motion::MENU)
    }
}

impl<'a, M> Enter<'a, M> {
    /// Fills the whole area with `color`, fading in with the surface.
    pub fn scrim(mut self, color: Color) -> Self {
        self.scrim = Some(color);
        self
    }
}

#[derive(Default)]
struct State {
    progress: Option<Animation<bool>>,
}

impl State {
    fn t(&self, now: Instant) -> f32 {
        self.progress
            .as_ref()
            .map_or(0.0, |p| motion::value(p, now))
    }
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Enter<'a, M> {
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
        match &state.progress {
            None => {
                state.progress = Some(motion::spring(false, self.duration).go(true, now));
                shell.request_redraw();
            }
            Some(p)
                if p.is_animating(now)
                    && matches!(event, Event::Window(window::Event::RedrawRequested(_))) =>
            {
                shell.request_redraw()
            }
            Some(_) => {}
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
        let t = tree.state.downcast_ref::<State>().t(Instant::now());
        if let Some(scrim) = self.scrim {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    ..renderer::Quad::default()
                },
                Background::Color(Color {
                    a: scrim.a * t.clamp(0.0, 1.0),
                    ..scrim
                }),
            );
        }
        let turned = self.above.as_ref().is_some_and(|above| above.get());
        let rise = if turned { -self.rise } else { self.rise };
        let offset = Vector::new(0.0, rise * (1.0 - t));
        let child = layout.children().next().unwrap();
        renderer.with_translation(offset, |renderer| {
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

impl<'a, M: 'a> From<Enter<'a, M>> for Element<'a, M> {
    fn from(enter: Enter<'a, M>) -> Self {
        Element::new(enter)
    }
}
