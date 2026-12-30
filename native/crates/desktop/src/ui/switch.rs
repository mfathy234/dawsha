//! The on/off switch: a 38 x 22 track whose thumb slides and whose colour eases when it flips.

use super::look::{mix, Look};
use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::animation::Animation;
use iced::{
    touch, window, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Shadow,
    Size, Theme, Vector,
};
use std::rc::Rc;
use std::time::Instant;

const WIDTH: f32 = 38.0;
const HEIGHT: f32 = 22.0;
const INSET: f32 = 3.0;

/// An on/off switch. Build with [`switch`].
pub struct Switch<'a, M> {
    on: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> M + 'a>>,
    look: Look,
}

/// A switch showing `on`; `on_toggle` gets the new value.
pub fn switch<'a, M>(look: &Look, on: bool, on_toggle: impl Fn(bool) -> M + 'a) -> Switch<'a, M> {
    switch_maybe(look, on, Some(Box::new(on_toggle)))
}

/// A switch that can be disabled while an update is in flight.
pub fn switch_maybe<'a, M>(
    look: &Look,
    on: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> M + 'a>>,
) -> Switch<'a, M> {
    Switch {
        on,
        on_toggle,
        look: *look,
    }
}

/// The switch of Front page and Pixel: a square that slides in a box, which is filled while it is on.
fn blocky(renderer: &mut Renderer, look: &Look, b: Rectangle, t: f32, fade: f32) {
    use iced::advanced::Renderer as _;
    let faded = |color: Color| Color {
        a: color.a * fade,
        ..color
    };
    let (line, width) = look.edge();
    let part = t.clamp(0.0, 1.0);
    let track = mix(look.p.accent, look.p.well, 100.0 * part);
    let mut draw = |bounds: Rectangle, border: Border, color: Color| {
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border,
                ..renderer::Quad::default()
            },
            Background::Color(faded(color)),
        );
    };
    let border = Border {
        color: faded(line),
        width,
        radius: 0.0.into(),
    };
    draw(b, border, track);
    let inset = width + 2.0;
    let side = HEIGHT - inset * 2.0;
    let thumb = Rectangle {
        x: b.x + inset + (WIDTH - inset * 2.0 - side) * t,
        y: b.y + inset,
        width: side,
        height: side,
    };
    let ink = mix(look.p.on_accent, look.p.text2, 100.0 * part);
    draw(thumb, Border::default(), ink);
}

struct State {
    shown: Option<bool>,
    thumb: Animation<bool>,
    hover: Animation<bool>,
    pressed: bool,
}

impl<'a, M> Widget<M, Theme, Renderer> for Switch<'a, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State {
            shown: None,
            thumb: motion::spring(self.on, motion::TOGGLE),
            hover: motion::flag(false, motion::HOVER),
            pressed: false,
        })
    }
    fn size(&self) -> Size<Length> {
        Size {
            width: Length::Fixed(WIDTH),
            height: Length::Fixed(HEIGHT),
        }
    }
    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(WIDTH, HEIGHT, Size::new(WIDTH, HEIGHT)))
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let now = Instant::now();
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds()) && self.on_toggle.is_some();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if over =>
            {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. })
                if state.pressed =>
            {
                state.pressed = false;
                if let (true, Some(toggle)) = (over, &self.on_toggle) {
                    shell.publish(toggle(!self.on));
                }
                shell.capture_event();
            }
            _ => {}
        }
        let mut changed = false;
        if state.shown != Some(self.on) {
            if state.shown.is_some() {
                state.thumb.go_mut(self.on, now);
            }
            state.shown = Some(self.on);
            changed = true;
        }
        if state.hover.value() != over {
            state.hover.go_mut(over, now);
            changed = true;
        }
        let animating = state.thumb.is_animating(now) || state.hover.is_animating(now);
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
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State>();
        let now = Instant::now();
        let t = motion::value(&state.thumb, now);
        let h = motion::value(&state.hover, now);
        let look = &self.look;
        let off = mix(look.p.text, look.p.surface, 18.0 + 6.0 * h);
        let on = mix(look.p.accent, look.accent_hover, 100.0 * h);
        let mut track = mix(on, off, 100.0 * t.clamp(0.0, 1.0));
        if self.on_toggle.is_none() {
            track.a *= 0.5;
        }
        let b = layout.bounds();
        if look.sharp() {
            let fade = if self.on_toggle.is_none() { 0.5 } else { 1.0 };
            return blocky(renderer, look, b, t, fade);
        }
        renderer.fill_quad(
            renderer::Quad {
                bounds: b,
                border: Border {
                    radius: (HEIGHT / 2.0).into(),
                    ..Border::default()
                },
                ..renderer::Quad::default()
            },
            Background::Color(track),
        );
        let d = HEIGHT - INSET * 2.0;
        let x = b.x + INSET + (WIDTH - INSET * 2.0 - d) * t;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x,
                    y: b.y + INSET,
                    width: d,
                    height: d,
                },
                border: Border {
                    radius: (d / 2.0).into(),
                    ..Border::default()
                },
                shadow: Shadow {
                    color: Color {
                        a: 0.25,
                        ..Color::BLACK
                    },
                    offset: Vector::new(0.0, 1.0),
                    blur_radius: 2.0,
                },
                snap: false,
            },
            Background::Color(Color::WHITE),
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
        if self.on_toggle.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, M: 'a> From<Switch<'a, M>> for Element<'a, M> {
    fn from(mut switch: Switch<'a, M>) -> Self {
        let on = switch.on;
        let toggle: Option<Rc<dyn Fn(bool) -> M + 'a>> = switch.on_toggle.take().map(Rc::from);
        let by_key = toggle.clone();
        switch.on_toggle =
            toggle.map(|toggle| Box::new(move |on| toggle(on)) as Box<dyn Fn(bool) -> M + 'a>);
        let stop = super::focus::stop(Element::new(switch)).radius(HEIGHT / 2.0);
        match by_key {
            Some(toggle) => stop.press(move || vec![toggle(!on)]).into(),
            None => stop.into(),
        }
    }
}
