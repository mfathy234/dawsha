//! Keyboard focus for everything that can be pressed. iced gives focus to text fields only, so
//! each pressable piece holds a [`FocusState`]: Tab reaches it (see `focus_nav`), Enter or Space
//! presses it, a mouse press gives the keyboard back without ever showing the ring.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Id, Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::border::Radius;
use iced::keyboard::{self, key::Named, Key};
use iced::{
    touch, Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

const WIDTH: f32 = 2.0;
const OFFSET: f32 = 2.0;
/// The id a [`layer`] reports, so Tab stays inside the topmost one.
pub(crate) const LAYER: &str = "dawsha-focus-layer";

static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);

thread_local! {
    static HELD: Cell<usize> = const { Cell::new(0) };
    static LAYERS: Cell<usize> = const { Cell::new(0) };
    static FIELD: Cell<bool> = const { Cell::new(false) };
    static TOOK: Cell<bool> = const { Cell::new(false) };
    static RING: Cell<Color> = const { Cell::new(Color::WHITE) };
}

/// Sets whether Windows high contrast is on.
pub fn set_high_contrast(on: bool) {
    HIGH_CONTRAST.store(on, Ordering::Relaxed);
}

/// Whether Windows high contrast is on, as last read.
pub fn high_contrast() -> bool {
    HIGH_CONTRAST.load(Ordering::Relaxed)
}

/// The colour rings are drawn in from now on.
pub fn set_ring(color: Color) {
    RING.set(color);
}

/// Whether the keyboard is moving through the controls, so Tab belongs to them.
pub fn navigating() -> bool {
    HELD.get() > 0 || FIELD.get()
}

/// Whether a dialog, menu or popup is in front.
pub fn layered() -> bool {
    LAYERS.get() > 0
}

pub(crate) fn set_field(on: bool) {
    FIELD.set(on);
}

/// Whether a focused control used the last Enter or Space; reading it forgets it.
pub fn took_key() -> bool {
    TOOK.replace(false)
}

/// How a stop takes part in Tab and the arrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// One Tab stop of its own.
    #[default]
    Single,
    /// A row of a list: neighbouring rows are one Tab stop, the arrows move between them.
    Row,
    /// A row of a menu: Tab and the arrows both move between them.
    MenuRow,
}

struct Held;

impl Held {
    fn new() -> Self {
        HELD.set(HELD.get() + 1);
        Held
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        HELD.set(HELD.get().saturating_sub(1));
    }
}

/// The keyboard focus of one pressable piece.
#[derive(Default)]
pub(crate) struct FocusState {
    held: Option<Held>,
    layers: usize,
    pub kind: Kind,
    /// Never the stop the keyboard starts on.
    pub danger: bool,
    /// What the control is; a state handed to a different control loses the focus.
    key: u64,
}

impl FocusState {
    pub fn new(key: u64) -> Self {
        Self {
            key,
            ..Self::default()
        }
    }

    pub fn retarget(&mut self, key: u64) {
        if self.key != key {
            self.held = None;
            self.key = key;
        }
    }

    /// Puts the control into the walk of an operation; a disabled one is left out.
    pub fn operate(&mut self, enabled: bool, bounds: Rectangle, operation: &mut dyn Operation) {
        if !enabled {
            self.held = None;
            return;
        }
        operation.custom(None, bounds, self);
        operation.focusable(None, bounds, self);
    }

    /// Handles a mouse press or a key. `consent` gives the keyboard back after pressing, so a
    /// second Enter cannot answer whatever took this control's place.
    pub fn update<M, I: IntoIterator<Item = M>>(
        &mut self,
        event: &Event,
        consent: bool,
        shell: &mut Shell<'_, M>,
        messages: impl FnOnce() -> I,
    ) {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. }) => self.held = None,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                repeat,
                ..
            }) if self.is_focused() && !shell.is_event_captured() => {
                let plain = !modifiers.control() && !modifiers.alt() && !modifiers.logo();
                if plain && matches!(key, Key::Named(Named::Enter | Named::Space)) {
                    if !repeat {
                        for message in messages() {
                            shell.publish(message);
                        }
                        if consent {
                            self.held = None;
                        }
                    }
                    TOOK.set(true);
                    shell.capture_event();
                } else if plain
                    && text
                        .as_deref()
                        .is_some_and(|text| text.chars().any(|c| !c.is_control() && c != ' '))
                {
                    // Typing belongs to whatever had the keyboard before.
                    self.held = None;
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    /// Draws the ring round `bounds`, following `radius`. It goes inside when the surface around
    /// the control would cut it, or when `inset` (rows, tabs).
    pub fn draw(
        &self,
        renderer: &mut Renderer,
        bounds: Rectangle,
        viewport: &Rectangle,
        radius: Radius,
        inset: bool,
    ) {
        if !self.is_focused() {
            return;
        }
        ring(renderer, bounds, viewport, radius, inset);
    }
}

impl Focusable for FocusState {
    fn is_focused(&self) -> bool {
        self.held.is_some() && self.layers == LAYERS.get()
    }

    fn focus(&mut self) {
        if self.held.is_none() {
            self.held = Some(Held::new());
        }
        self.layers = LAYERS.get();
    }

    fn unfocus(&mut self) {
        self.held = None;
    }
}

fn grown(bounds: Rectangle, by: f32) -> Rectangle {
    Rectangle {
        x: bounds.x - by,
        y: bounds.y - by,
        width: bounds.width + by * 2.0,
        height: bounds.height + by * 2.0,
    }
}

fn ring(
    renderer: &mut Renderer,
    bounds: Rectangle,
    viewport: &Rectangle,
    radius: Radius,
    inset: bool,
) {
    use iced::advanced::Renderer as _;
    let out = grown(bounds, OFFSET + WIDTH);
    let fits = out.x >= viewport.x
        && out.y >= viewport.y
        && out.x + out.width <= viewport.x + viewport.width
        && out.y + out.height <= viewport.y + viewport.height;
    let inside = inset || !fits;
    let area = if inside { bounds } else { out };
    let grow = if inside { 0.0 } else { OFFSET + WIDTH };
    let half = area.width.min(area.height) / 2.0;
    let round = |corner: f32| {
        if corner > 0.0 {
            (corner + grow).min(half)
        } else {
            0.0
        }
    };
    let radius = Radius {
        top_left: round(radius.top_left),
        top_right: round(radius.top_right),
        bottom_right: round(radius.bottom_right),
        bottom_left: round(radius.bottom_left),
    };
    renderer.with_layer(*viewport, |renderer| {
        renderer.fill_quad(
            renderer::Quad {
                bounds: area,
                border: Border {
                    color: RING.get(),
                    width: WIDTH,
                    radius,
                },
                ..renderer::Quad::default()
            },
            Color::TRANSPARENT,
        );
    });
}

type Fire<'a, M> = Box<dyn Fn() -> Vec<M> + 'a>;
type Step<'a, M> = Box<dyn Fn(i8) -> Vec<M> + 'a>;

/// A stop round a piece that handles the pointer itself. Build with [`stop`].
pub struct Stop<'a, M> {
    content: Element<'a, M>,
    press: Option<Fire<'a, M>>,
    step: Option<Step<'a, M>>,
    kind: Kind,
    radius: f32,
}

/// Makes `content` reachable by Tab; say what the keys do with [`Stop::press`] or [`Stop::step`].
pub fn stop<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Stop<'a, M> {
    Stop {
        content: content.into(),
        press: None,
        step: None,
        kind: Kind::Single,
        radius: super::tokens::R_CONTROL,
    }
}

impl<'a, M> Stop<'a, M> {
    /// What Enter and Space send.
    pub fn press(mut self, press: impl Fn() -> Vec<M> + 'a) -> Self {
        self.press = Some(Box::new(press));
        self
    }

    /// The corner the ring follows.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// How the stop takes part in Tab and the arrows.
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// What Left (-1) and Right (1) send, for a slider.
    pub fn step(mut self, step: impl Fn(i8) -> Vec<M> + 'a) -> Self {
        self.step = Some(Box::new(step));
        self
    }

    fn enabled(&self) -> bool {
        self.press.is_some() || self.step.is_some()
    }
}

impl<M> Widget<M, Theme, Renderer> for Stop<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<FocusState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(FocusState::default())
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

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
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
        let enabled = self.enabled();
        let state = tree.state.downcast_mut::<FocusState>();
        state.kind = self.kind;
        state.operate(enabled, layout.bounds(), operation);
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
        let state = tree.state.downcast_mut::<FocusState>();
        if let (
            Some(step),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(named @ (Named::ArrowLeft | Named::ArrowRight)),
                ..
            }),
        ) = (&self.step, event)
        {
            if state.is_focused() && !shell.is_event_captured() {
                let by = if *named == Named::ArrowLeft { -1 } else { 1 };
                for message in step(by) {
                    shell.publish(message);
                }
                shell.capture_event();
                return;
            }
        }
        let press = &self.press;
        state.update(event, false, shell, || {
            press.as_ref().map(|press| press()).unwrap_or_default()
        });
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
        tree.state.downcast_ref::<FocusState>().draw(
            renderer,
            layout.bounds(),
            viewport,
            self.radius.into(),
            self.kind != Kind::Single,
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

impl<'a, M: 'a> From<Stop<'a, M>> for Element<'a, M> {
    fn from(stop: Stop<'a, M>) -> Self {
        Element::new(stop)
    }
}

struct Layer<'a, M> {
    content: Element<'a, M>,
    on_escape: Option<Box<dyn Fn() -> M + 'a>>,
}

/// One open layer and how many were open with it, itself included.
struct Open(usize);

impl Open {
    fn new() -> Self {
        LAYERS.set(LAYERS.get() + 1);
        Open(LAYERS.get())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        LAYERS.set(LAYERS.get().saturating_sub(1));
    }
}

/// Marks a dialog, menu or popup: while it shows, Tab stays inside it and the controls behind it
/// keep their focus but ignore the keyboard, so closing it returns the keyboard to them.
pub fn layer<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Layer {
        content: content.into(),
        on_escape: None,
    })
}

/// A [`layer`] that Escape closes while it is the one in front, whatever has the keyboard, so
/// the key never reaches the terminal or the agent behind it.
pub fn layer_closing<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    on_escape: M,
) -> Element<'a, M> {
    Element::new(Layer {
        content: content.into(),
        on_escape: Some(Box::new(move || on_escape.clone())),
    })
}

impl<M> Widget<M, Theme, Renderer> for Layer<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Open>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Open::new())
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

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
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
        let id = Id::new(LAYER);
        operation.container(Some(&id), layout.bounds());
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        });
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
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let Some(on_escape) = &self.on_escape else {
            return;
        };
        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            })
        );
        let front = tree.state.downcast_ref::<Open>().0 == LAYERS.get();
        if escape && front && !shell.is_event_captured() {
            shell.publish(on_escape());
            TOOK.set(true);
            shell.capture_event();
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
