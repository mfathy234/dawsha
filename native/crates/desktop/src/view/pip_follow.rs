//! Moves a layer built around Pip's place along its walk or with the hand that drags it, drawing it shifted instead of rebuilding
//! the screen for every step.

use crate::app::{App, Msg, PipDrag};
use crate::pip_life::Walk;
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{
    layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget,
};
use iced::{window, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

struct Follow<'a> {
    content: Element<'a, Msg>,
    walk: Option<Walk>,
    drag: Rc<Cell<Option<PipDrag>>>,
    /// Pip's place when the layer was built.
    base: (f32, f32),
    still: bool,
}

/// `content`, built for where Pip is now, kept with it while it walks.
pub(super) fn follow<'a>(app: &App, content: Element<'a, Msg>) -> Element<'a, Msg> {
    Element::new(Follow {
        content,
        walk: app.pip_life.walk,
        drag: Rc::clone(&app.pip_ui.drag),
        base: crate::app::pip_place(app, Instant::now()),
        still: app.reduced_motion,
    })
}

impl Follow<'_> {
    fn offset(&self) -> Vector {
        if let Some((x, y)) = self.drag.get().and_then(|drag| drag.held_at()) {
            return Vector::new(x - self.base.0, y - self.base.1);
        }
        self.walk.map_or(Vector::ZERO, |walk| {
            let (x, y) = walk.at(Instant::now(), self.still);
            Vector::new(x - self.base.0, y - self.base.1)
        })
    }
}

impl Widget<Msg, Theme, Renderer> for Follow<'_> {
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
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if !self.still && self.walk.is_some_and(|walk| walk.moving(*now)) {
                shell.request_redraw();
            }
        }
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            if let Some(drag) = self.drag.get() {
                self.drag.set(Some(drag.to(*position, Instant::now())));
                shell.request_redraw();
            }
        }
        let cursor = cursor - self.offset();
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
        let offset = self.offset();
        renderer.with_translation(offset, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor - offset,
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
            layout,
            cursor - self.offset(),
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
    ) -> Option<overlay::Element<'b, Msg, Theme, Renderer>> {
        let offset = self.offset();
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation + offset,
        )
    }
}
