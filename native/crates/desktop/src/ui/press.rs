//! The pressable surface under every button, row, chip, tab and segment: it eases its colours
//! between rest, hover and press instead of switching them in one frame.
//! Its structure follows iced's own button widget (MIT licence).

use super::focus::{FocusState, Kind};
use super::motion;
use super::tokens::R_CONTROL;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::animation::Animation;
use iced::widget::button::{Status, Style};
use iced::{
    touch, window, Background, Border, Color, Element, Event, Length, Padding, Rectangle, Renderer,
    Shadow, Size, Theme, Vector,
};
use std::time::Instant;

type StyleFn<'a> = Box<dyn Fn(&Theme, Status) -> Style + 'a>;

/// A pressable surface. Build with [`press`].
pub struct Press<'a, M> {
    content: Element<'a, M>,
    on_press: Option<M>,
    width: Length,
    height: Length,
    padding: Padding,
    style: StyleFn<'a>,
    kind: Kind,
    ring: Option<f32>,
    inset: bool,
    danger: bool,
    consent: bool,
    key: u64,
}

/// A pressable surface around `content`, drop-in for iced's button.
pub fn press<'a, M>(content: impl Into<Element<'a, M>>) -> Press<'a, M> {
    Press {
        content: content.into(),
        on_press: None,
        width: Length::Shrink,
        height: Length::Shrink,
        padding: Padding::new(5.0),
        style: Box::new(|_, _| Style::default()),
        kind: Kind::Single,
        ring: None,
        inset: false,
        danger: false,
        consent: false,
        key: 0,
    }
}

impl<'a, M> Press<'a, M> {
    /// What pressing sends; without it the surface is disabled.
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }
    /// Like [`Press::on_press`], disabled when `None`.
    pub fn on_press_maybe(mut self, message: Option<M>) -> Self {
        self.on_press = message;
        self
    }
    /// Sets the width.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }
    /// Sets the height.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
    /// Sets the padding.
    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }
    /// Sets the look of each state; the surface eases between them.
    pub fn style(mut self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.style = Box::new(style);
        self
    }
    /// Lights up softly under the pointer and shows nothing at rest.
    pub fn lit(self, look: &super::Look) -> Self {
        let hover = look.hover;
        self.style(move |_, status| Style {
            background: matches!(status, Status::Hovered | Status::Pressed).then_some(hover.into()),
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..Style::default()
        })
    }
    /// Lights up under the pointer, and stays lit while what it opens is `open`.
    pub fn lit_while(self, look: &super::Look, open: bool) -> Self {
        let (hover, press) = (look.hover, look.press);
        self.style(move |_, status| Style {
            background: match status {
                Status::Pressed => Some(press.into()),
                Status::Hovered => Some(hover.into()),
                _ => open.then_some(hover.into()),
            },
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..Style::default()
        })
    }
    /// A row of a menu with the grounds of [`super::menu::item_style`].
    pub fn menu_item(self, look: &super::Look, checked: bool) -> Self {
        let look = *look;
        self.menu_row()
            .style(move |_, status| super::menu::item_style(&look, checked, status))
    }
    /// Takes content's own width and height, as iced's button does.
    pub fn hug(mut self) -> Self {
        let size = self.content.as_widget().size_hint();
        self.width = size.width.fluid();
        self.height = size.height.fluid();
        self
    }
    /// A row of a list: one Tab stop with its neighbours, the arrows move between them.
    pub fn row(mut self) -> Self {
        self.kind = Kind::Row;
        self
    }
    /// A row of a menu: the arrows move between them too.
    pub fn menu_row(mut self) -> Self {
        self.kind = Kind::MenuRow;
        self
    }
    /// Draws the focus ring inside the edge, as tabs do.
    pub fn inset(mut self) -> Self {
        self.inset = true;
        self
    }
    /// The corner the focus ring follows, when the surface itself draws none.
    pub fn ring(mut self, radius: f32) -> Self {
        self.ring = Some(radius);
        self
    }
    /// Destroys something: never the control the keyboard starts on.
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }
    /// Answers a question: the keyboard lets go after pressing it.
    pub fn consent(mut self) -> Self {
        self.consent = true;
        self
    }
    /// Names what the control is, so focus does not pass to another one that takes its place.
    pub fn key(mut self, key: impl std::hash::Hash) -> Self {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.key.hash(&mut hasher);
        key.hash(&mut hasher);
        self.key = hasher.finish();
        self
    }
}

struct State {
    pressed: bool,
    hover: Animation<bool>,
    down: Animation<bool>,
    focus: FocusState,
}

impl Default for State {
    fn default() -> Self {
        Self {
            pressed: false,
            hover: motion::flag(false, motion::HOVER),
            down: motion::flag(false, motion::PRESS),
            focus: FocusState::default(),
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

fn solid(background: Option<Background>) -> Option<Color> {
    match background {
        None => Some(Color::TRANSPARENT),
        Some(Background::Color(color)) => Some(color),
        Some(_) => None,
    }
}

/// `a` eased toward `b` by `t`; gradients switch at the halfway point.
fn blend(a: Style, b: Style, t: f32) -> Style {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let background = match (solid(a.background), solid(b.background)) {
        (Some(x), Some(y)) => Some(Background::Color(mix(x, y, t))),
        _ if t < 0.5 => a.background,
        _ => b.background,
    };
    Style {
        background,
        text_color: mix(a.text_color, b.text_color, t),
        border: Border {
            color: mix(a.border.color, b.border.color, t),
            width: a.border.width + (b.border.width - a.border.width) * t,
            radius: a.border.radius,
        },
        shadow: Shadow {
            color: mix(a.shadow.color, b.shadow.color, t),
            ..a.shadow
        },
        snap: a.snap,
    }
}

impl<'a, M: Clone + 'a> Widget<M, Theme, Renderer> for Press<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            focus: FocusState::new(self.key),
            ..State::default()
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.state.downcast_mut::<State>().focus.retarget(self.key);
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: self.height,
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::padded(limits, self.width, self.height, self.padding, |limits| {
            self.content
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, limits)
        })
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let focus = &mut tree.state.downcast_mut::<State>().focus;
        focus.kind = self.kind;
        focus.danger = self.danger;
        focus.operate(self.on_press.is_some(), layout.bounds(), operation);
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout.children().next().unwrap(),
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
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        if !shell.is_event_captured() {
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                | Event::Touch(touch::Event::FingerPressed { .. }) => {
                    if self.on_press.is_some() && cursor.is_over(bounds) {
                        state.pressed = true;
                        shell.capture_event();
                    }
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                | Event::Touch(touch::Event::FingerLifted { .. }) => {
                    if state.pressed {
                        state.pressed = false;
                        if let (Some(message), true) = (&self.on_press, cursor.is_over(bounds)) {
                            shell.publish(message.clone());
                        }
                        shell.capture_event();
                    }
                }
                Event::Touch(touch::Event::FingerLost { .. }) => state.pressed = false,
                _ => {}
            }
        }
        let on_press = &self.on_press;
        state
            .focus
            .update(event, self.consent, shell, || on_press.clone());
        let now = Instant::now();
        let hovered = self.on_press.is_some() && cursor.is_over(bounds);
        let down = hovered && state.pressed;
        let mut changed = false;
        if state.hover.value() != hovered {
            // Leaving clears at once: a pointer run down a list would light several rows.
            state.hover = if hovered {
                state.hover.clone().go(true, now)
            } else {
                motion::flag(false, motion::HOVER)
            };
            changed = true;
        }
        if state.down.value() != down {
            // Pressing shows at once; releasing eases back.
            state.down = if down {
                motion::flag(true, motion::PRESS)
            } else {
                state.down.clone().go(false, now)
            };
            changed = true;
        }
        let animating = state.hover.is_animating(now) || state.down.is_animating(now);
        if changed
            || (animating && matches!(event, Event::Window(window::Event::RedrawRequested(_))))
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
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let style = if self.on_press.is_none() {
            (self.style)(theme, Status::Disabled)
        } else {
            let now = Instant::now();
            let hover = motion::value(&state.hover, now);
            let down = motion::value(&state.down, now);
            let rest = (self.style)(theme, Status::Active);
            let hovered = (self.style)(theme, Status::Hovered);
            let pressed = (self.style)(theme, Status::Pressed);
            blend(blend(rest, hovered, hover), pressed, down)
        };
        if style.background.is_some() || style.border.width > 0.0 || style.shadow.color.a > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: style.border,
                    shadow: style.shadow,
                    snap: style.snap,
                },
                style
                    .background
                    .unwrap_or(Background::Color(Color::TRANSPARENT)),
            );
        }
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            &renderer::Style {
                text_color: style.text_color,
            },
            layout.children().next().unwrap(),
            cursor,
            viewport,
        );
        // A face with no fill of its own has no corner to follow.
        let bare = self.kind == Kind::Single
            && !self.inset
            && style.border.radius == iced::border::Radius::default();
        let corner = if bare {
            R_CONTROL.into()
        } else {
            style.border.radius
        };
        state.focus.draw(
            renderer,
            bounds,
            viewport,
            self.ring.map_or(corner, Into::into),
            self.inset || self.kind != Kind::Single,
        );
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.on_press.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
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

impl<'a, M: Clone + 'a> From<Press<'a, M>> for Element<'a, M> {
    fn from(press: Press<'a, M>) -> Self {
        Element::new(press)
    }
}
