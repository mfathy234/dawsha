//! Composed typing (an input method) for what is not a text field, the terminal first. [`caret`]
//! says where the terminal's cursor is; [`host`], round the whole window, asks Windows for
//! composition there when no field did, shows the composed text and hands it over once. It also
//! sees every press, so a click or Escape gives the keyboard back from a field reached by Tab, and on
//! a Mac keeps a Control key typed in a text field from the terminal behind it.

use iced::advanced::input_method::{self, InputMethod, Preedit, Purpose};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Id, Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::keyboard::{self, key::Named, Key};
use iced::{window, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::any::Any;
use std::cell::Cell;

thread_local! {
    static CARET: Cell<Option<Rectangle>> = const { Cell::new(None) };
}

struct Host<'a, M> {
    content: Element<'a, M>,
    commit: fn(String) -> M,
}

#[derive(Default)]
struct State {
    /// The last request for composition was the host's own, not a text field's.
    owner: bool,
    preedit: Option<Preedit>,
}

/// Wraps the window; `commit` gets each composed text meant for the terminal.
pub fn host<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    commit: fn(String) -> M,
) -> Element<'a, M> {
    Element::new(Host {
        content: content.into(),
        commit,
    })
}

/// Finds out whether a text field has the keyboard. A pressable piece says what it is just before.
#[derive(Default)]
struct FieldFocus {
    pressable: bool,
    found: bool,
}

impl Operation for FieldFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn custom(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Any) {
        self.pressable = state.is::<super::focus::FocusState>();
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        let pressable = std::mem::take(&mut self.pressable);
        self.found |= !pressable && state.is_focused();
    }
}

struct Caret<'a, M> {
    content: Element<'a, M>,
    at: Rectangle,
}

/// The terminal that has the keyboard; `at` is its cursor, from the content's corner.
pub fn caret<'a, M: 'a>(content: impl Into<Element<'a, M>>, at: Rectangle) -> Element<'a, M> {
    Element::new(Caret {
        content: content.into(),
        at,
    })
}

impl<M> Widget<M, Theme, Renderer> for Host<'_, M> {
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
        let redraw = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if redraw {
            CARET.set(None);
        }
        if matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { .. })) {
            super::focus::took_key();
        }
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
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(window::Event::RedrawRequested(_)) => {
                let caret = CARET.get().filter(|_| !shell.input_method().is_enabled());
                state.owner = caret.is_some();
                match caret {
                    Some(cursor) => shell.request_input_method(&InputMethod::Enabled {
                        cursor,
                        purpose: Purpose::Terminal,
                        preedit: state.preedit.as_ref().map(Preedit::as_ref),
                    }),
                    None => state.preedit = None,
                }
            }
            Event::InputMethod(event) if state.owner && !shell.is_event_captured() => {
                match event {
                    input_method::Event::Preedit(content, selection) => {
                        state.preedit = (!content.is_empty()).then(|| Preedit {
                            content: content.clone(),
                            selection: selection.clone(),
                            text_size: None,
                        });
                    }
                    input_method::Event::Commit(text) => {
                        state.preedit = None;
                        shell.publish((self.commit)(text.clone()));
                        shell.capture_event();
                    }
                    input_method::Event::Opened | input_method::Event::Closed => {
                        state.preedit = None;
                    }
                }
                shell.request_redraw();
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                if matches!(key, Key::Named(Named::Escape)) {
                    super::focus::set_field(false);
                }
                // A key that is still composing is never a shortcut or terminal input.
                if state.owner && state.preedit.is_some() {
                    shell.capture_event();
                }
                if crate::input::is_control_itself(key, *modifiers) && !shell.is_event_captured() {
                    let mut field = FieldFocus::default();
                    self.content.as_widget_mut().operate(
                        &mut tree.children[0],
                        layout,
                        renderer,
                        &mut field,
                    );
                    if field.found {
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(_)) => super::focus::set_field(false),
            _ => {}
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

impl<M> Widget<M, Theme, Renderer> for Caret<'_, M> {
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
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            let corner = layout.bounds();
            CARET.set(Some(Rectangle {
                x: corner.x + self.at.x,
                y: corner.y + self.at.y,
                ..self.at
            }));
        }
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
