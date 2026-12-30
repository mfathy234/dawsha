//! A picture that is zoomed with the wheel and moved with the mouse.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{image as pixels, mouse, renderer, Clipboard, Renderer as _, Shell};
use iced::widget::image::Handle;
use iced::{window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use std::time::{Duration, Instant};

const MOST: f32 = 12.0;
/// How much closer one notch of the wheel goes.
const NOTCH: f32 = 1.2;
/// How close a double click goes.
const CLOSE: f32 = 2.5;
const TWICE: Duration = Duration::from_millis(400);
/// How quickly the picture gets to its new size.
const SPEED: f32 = 18.0;

/// Which part of the picture is shown, and how large.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    /// 1 shows the whole picture.
    pub zoom: f32,
    /// The place in the middle, as fractions of the picture.
    pub at: (f32, f32),
}

impl Default for Lens {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            at: (0.5, 0.5),
        }
    }
}

/// How large `picture` is in `area` when all of it shows; never larger than it is.
fn fit(area: Size, picture: Size) -> f32 {
    let (wide, tall) = (picture.width.max(1.0), picture.height.max(1.0));
    (area.width / wide).min(area.height / tall).min(1.0)
}

impl Lens {
    /// The size shown against the picture's own, in percent.
    pub fn percent(self, area: Size, picture: Size) -> u32 {
        (fit(area, picture) * self.zoom * 100.0).round() as u32
    }

    /// `by` times as close, on the same middle.
    pub fn closer(self, by: f32) -> Self {
        Self {
            zoom: (self.zoom * by).clamp(1.0, MOST),
            ..self
        }
    }

    /// Where the whole picture lies in `area`. No edge of it comes further in than it must.
    fn place(self, area: Size, picture: Size) -> Rectangle {
        let scale = fit(area, picture) * self.zoom;
        let size = Size::new(picture.width * scale, picture.height * scale);
        let start = |room: f32, long: f32, at: f32| {
            if long <= room {
                (room - long) / 2.0
            } else {
                (room / 2.0 - at * long).clamp(room - long, 0.0)
            }
        };
        let corner = Point::new(
            start(area.width, size.width, self.at.0),
            start(area.height, size.height, self.at.1),
        );
        Rectangle::new(corner, size)
    }

    /// The lens whose picture starts at `corner`.
    fn from(zoom: f32, corner: Point, area: Size, picture: Size) -> Self {
        let scale = fit(area, picture) * zoom;
        let middle = |room: f32, start: f32, long: f32| (room / 2.0 - start) / long.max(1.0);
        let lens = Self {
            zoom,
            at: (
                middle(area.width, corner.x, picture.width * scale),
                middle(area.height, corner.y, picture.height * scale),
            ),
        };
        // What the edges held back is forgotten, or the way back would start with nothing moving.
        let held = lens.place(area, picture);
        Self {
            zoom,
            at: (
                middle(area.width, held.x, held.width),
                middle(area.height, held.y, held.height),
            ),
        }
    }

    /// `by` times as close, with what is under `pointer` staying there.
    fn towards(self, by: f32, pointer: Point, area: Size, picture: Size) -> Self {
        let was = self.place(area, picture);
        let zoom = self.closer(by).zoom;
        let grown = zoom / self.zoom;
        let corner = pointer - (pointer - was.position()) * grown;
        Self::from(zoom, corner, area, picture)
    }

    fn moved(self, by: Vector, area: Size, picture: Size) -> Self {
        let corner = self.place(area, picture).position() + by;
        Self::from(self.zoom, corner, area, picture)
    }
}

pub struct Zoomed<'a, M> {
    picture: Handle,
    size: Size,
    lens: Lens,
    on: Box<dyn Fn(Lens) -> M + 'a>,
}

/// `picture`, of `size`, seen through `lens`; the person's zooms and moves come back as a new one.
pub fn zoomed<'a, M>(
    picture: Handle,
    size: Size,
    lens: Lens,
    on: impl Fn(Lens) -> M + 'a,
) -> Zoomed<'a, M> {
    Zoomed {
        picture,
        size,
        lens,
        on: Box::new(on),
    }
}

#[derive(Default)]
struct State {
    /// Several notches can come before the page has the first.
    lens: Lens,
    /// What the page last asked for, and the size of its picture.
    seen: Lens,
    picture: Size,
    shown: Option<Rectangle>,
    area: Size,
    last: Option<Instant>,
    drag: Option<Point>,
    pressed: Option<(Instant, Point)>,
}

impl State {
    /// Brings what is shown nearer to `goal`. Says whether it is still on its way.
    fn ease(&mut self, goal: Rectangle, now: Instant) -> bool {
        let dt = self.last.replace(now).map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32().min(0.05)
        });
        let Some(shown) = &mut self.shown else {
            self.shown = Some(goal);
            return false;
        };
        let far = (shown.x - goal.x).abs() + (shown.width - goal.width).abs();
        if far + (shown.y - goal.y).abs() < 0.5 || super::motion::reduced() {
            *shown = goal;
            self.last = None;
            return false;
        }
        let share = 1.0 - (-dt * SPEED).exp();
        let near = |from: f32, to: f32| from + (to - from) * share;
        *shown = Rectangle {
            x: near(shown.x, goal.x),
            y: near(shown.y, goal.y),
            width: near(shown.width, goal.width),
            height: near(shown.height, goal.height),
        };
        true
    }
}

impl<M> Zoomed<'_, M> {
    fn set(&self, state: &mut State, lens: Lens, shell: &mut Shell<'_, M>) {
        if lens != state.lens {
            state.lens = lens;
            shell.publish((self.on)(lens));
        }
        shell.request_redraw();
    }
}

impl<M> Widget<M, Theme, Renderer> for Zoomed<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            lens: self.lens,
            seen: self.lens,
            picture: self.size,
            ..State::default()
        })
    }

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
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let (area, picture) = (bounds.size(), self.size);
        // The page's own buttons and keys change it too.
        if state.seen != self.lens {
            (state.seen, state.lens) = (self.lens, self.lens);
        }
        if state.picture != picture {
            (state.picture, state.shown) = (picture, None);
        }
        let over = cursor.position_in(bounds);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if state.area != area {
                    (state.area, state.shown) = (area, None);
                }
                let goal = state.lens.place(area, picture);
                if state.shown != Some(goal) && state.ease(goal, *now) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(at) = over else { return };
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 60.0,
                };
                let lens = state.lens.towards(NOTCH.powf(notches), at, area, picture);
                self.set(state, lens, shell);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let (Some(at), Some(land)) = (over, cursor.position()) else {
                    return;
                };
                let twice = state
                    .pressed
                    .take()
                    .is_some_and(|(when, was)| when.elapsed() < TWICE && was.distance(at) < 6.0);
                if twice {
                    let by = if state.lens.zoom > 1.0 {
                        1.0 / MOST
                    } else {
                        CLOSE
                    };
                    let lens = state.lens.towards(by, at, area, picture);
                    self.set(state, lens, shell);
                } else {
                    state.pressed = Some((Instant::now(), at));
                    state.drag = Some(land);
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some(from), Some(to)) = (state.drag, cursor.land().position()) else {
                    return;
                };
                state.drag = Some(to);
                let lens = state.lens.moved(to - from, area, picture);
                // It stays under the hand; only a zoom takes its time.
                state.shown = Some(lens.place(area, picture));
                self.set(state, lens, shell);
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(window::Event::Unfocused) => state.drag = None,
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.lens.zoom <= 1.0 || !cursor.is_over(layout.bounds()) {
            mouse::Interaction::default()
        } else if state.drag.is_some() {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::Grab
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
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let goal = || state.lens.place(bounds.size(), self.size);
        let place = state.shown.unwrap_or_else(goal) + Vector::new(bounds.x, bounds.y);
        renderer.with_layer(bounds, |renderer| {
            use pixels::Renderer as _;
            let picture = pixels::Image::new(self.picture.clone());
            renderer.draw_image(picture, place, bounds);
        });
    }
}

impl<'a, M: 'a> From<Zoomed<'a, M>> for Element<'a, M> {
    fn from(zoomed: Zoomed<'a, M>) -> Self {
        Element::new(zoomed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Size = Size::new(1000.0, 600.0);
    const PICTURE: Size = Size::new(1600.0, 1200.0);

    #[test]
    fn what_is_under_the_pointer_stays_there_and_no_edge_comes_in() {
        let whole = Lens::default();
        assert_eq!(whole.percent(AREA, PICTURE), 50);
        assert_eq!(whole.percent(AREA, Size::new(200.0, 100.0)), 100);
        let pointer = Point::new(600.0, 250.0);
        let on = |lens: Lens| {
            let place = lens.place(AREA, PICTURE);
            let far = pointer - place.position();
            (far.x / place.width, far.y / place.height)
        };
        let near = whole.towards(3.0, pointer, AREA, PICTURE);
        let (was, now) = (on(whole), on(near));
        assert!((was.0 - now.0).abs() < 0.001 && (was.1 - now.1).abs() < 0.001);
        // Pulled far past the corner, it stops there and comes back at once.
        let corner = near.moved(Vector::new(9000.0, 9000.0), AREA, PICTURE);
        assert_eq!(corner.place(AREA, PICTURE).position(), Point::ORIGIN);
        let back = corner.moved(Vector::new(-10.0, 0.0), AREA, PICTURE);
        assert!((back.place(AREA, PICTURE).x + 10.0).abs() < 0.1);
        // All the way out is the whole picture again.
        let out = back.towards(0.01, pointer, AREA, PICTURE);
        assert_eq!(out.place(AREA, PICTURE), whole.place(AREA, PICTURE));
    }
}
