//! Progress bars: a quiet round track and a fill that fades in from 30% to the full colour, with a clear end.

use super::look::{alpha, Look};
use super::paper::Meter;
use iced::mouse;
use iced::widget::canvas::{self, gradient, Frame, LineCap, LineDash, Path, Stroke};
use iced::widget::{container, Canvas};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// How strong the fill is where it starts.
const FADE_FROM: f32 = 0.3;

/// Bar height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarSize {
    /// 6 px: tabs, footers, small meters.
    Sm,
    /// 8 px: the default.
    Md,
    /// 12 px: the Home hero.
    Lg,
}

impl BarSize {
    /// The bar's height in pixels.
    pub fn height(self) -> f32 {
        match self {
            BarSize::Sm => 6.0,
            BarSize::Md => 8.0,
            BarSize::Lg => 12.0,
        }
    }
}

/// How full a bar's value is, which sets its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The accent.
    Normal,
    /// 80% or more: the second colour.
    High,
    /// Full or failed: red.
    Full,
}

impl Level {
    /// The level a usage fraction falls in.
    pub fn of(value: f32) -> Self {
        if value >= 1.0 {
            Level::Full
        } else if value >= 0.8 {
            Level::High
        } else {
            Level::Normal
        }
    }
}

/// What a bar draws for a value.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    /// No reading: a dashed line, so it never reads as nothing used.
    Unknown,
    /// Nothing used: the bare track.
    Empty,
    Part(f32),
}

fn shown(value: Option<f32>) -> Shown {
    match value {
        None => Shown::Unknown,
        Some(v) if v > 0.0 => Shown::Part(v.min(1.0)),
        Some(_) => Shown::Empty,
    }
}

/// A fill that fades in along `from` to `to`.
fn fade(color: Color, from: f32, to: f32) -> gradient::Linear {
    gradient::Linear::new(Point::new(from, 0.0), Point::new(to, 0.0))
        .add_stop(0.0, alpha(color, 100.0 * FADE_FROM))
        .add_stop(1.0, color)
}

fn round(width: f32, height: f32) -> Path {
    Path::rounded_rectangle(
        Point::ORIGIN,
        Size::new(width, height),
        (height / 2.0).into(),
    )
}

#[derive(Debug, Clone, Copy)]
struct Soft {
    shown: Shown,
    track: Color,
    fill: Color,
    /// Notebook's pen line: the bar is an outline, hatched as far as it is full.
    pen: Option<Color>,
    meter: Option<Meter>,
}

fn level_color(look: &Look, level: Level) -> Color {
    match level {
        Level::Normal => look.bar_ink(),
        Level::High => look.second_fill,
        Level::Full => look.p.err,
    }
}

/// A bar of `value` (0 to 1); `None` means there is no reading.
pub fn bar<'a, M: 'a>(
    look: &Look,
    value: Option<f32>,
    size: BarSize,
    level: Level,
    on_anchor: bool,
) -> Element<'a, M> {
    let soft = Soft {
        shown: shown(value),
        track: if on_anchor {
            alpha(Color::WHITE, 10.0)
        } else {
            look.fill_neutral
        },
        fill: level_color(look, level),
        pen: look.outline.filter(|_| !on_anchor),
        meter: super::paper::meter(look).filter(|_| !on_anchor),
    };
    Canvas::new(soft)
        .width(Length::Fill)
        .height(Length::Fixed(
            size.height() + if look.sharp() { 2.0 } else { 0.0 },
        ))
        .into()
}

impl<M> canvas::Program<M> for Soft {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        if let (Some(pen), Shown::Empty | Shown::Part(_)) = (self.pen, self.shown) {
            let part = match self.shown {
                Shown::Part(v) => v,
                _ => 0.0,
            };
            match self.meter {
                Some(meter) => meter.draw(&mut frame, bounds.size(), part, self.fill),
                None => hatch(&mut frame, bounds.size(), part, (pen, self.fill)),
            }
            return vec![frame.into_geometry()];
        }
        match self.shown {
            Shown::Unknown => {
                let line = Path::line(Point::new(1.0, h / 2.0), Point::new(w - 1.0, h / 2.0));
                frame.stroke(
                    &line,
                    Stroke {
                        line_cap: LineCap::Round,
                        line_dash: LineDash {
                            segments: &[2.0, 6.0],
                            offset: 0,
                        },
                        ..Stroke::default()
                            .with_color(alpha(self.fill, 45.0))
                            .with_width(2.0)
                    },
                );
            }
            Shown::Empty => frame.fill(&round(w, h), self.track),
            Shown::Part(v) => {
                frame.fill(&round(w, h), self.track);
                let wide = (v * w).max(h).min(w);
                frame.fill(&round(wide, h), fade(self.fill, 0.0, wide));
            }
        }
        vec![frame.into_geometry()]
    }
}

const THIN: f32 = 4.0;

#[derive(Debug, Clone, Copy)]
struct Thin {
    value: f32,
    track: Color,
    fill: Color,
    pen: Option<Color>,
    meter: Option<Meter>,
}

#[derive(Default)]
struct Growing {
    target: Option<f32>,
    from: f32,
    since: Option<std::time::Instant>,
}

impl Growing {
    fn at(&self, target: f32) -> f32 {
        let Some(since) = self.since else {
            return target;
        };
        let t = super::motion::sprung(since, super::motion::GROW);
        super::motion::between(self.from, target, t).clamp(0.0, 1.0)
    }
}

/// A plain 4 px bar of `value` (0 to 1), which grows to a new value instead of jumping.
pub fn thin<'a, M: 'a>(look: &Look, value: f32) -> Element<'a, M> {
    Canvas::new(Thin {
        value: value.clamp(0.0, 1.0),
        track: look.fill_neutral,
        fill: look.bar_ink(),
        pen: look.outline,
        meter: super::paper::meter(look),
    })
    .width(Length::Fill)
    .height(Length::Fixed(match look.paper() {
        true if look.sharp() => THIN + 4.0,
        true => THIN + 2.0,
        false => THIN,
    }))
    .into()
}

impl<M> canvas::Program<M> for Thin {
    type State = Growing;

    fn update(
        &self,
        state: &mut Growing,
        event: &iced::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let iced::Event::Window(iced::window::Event::RedrawRequested(_)) = event else {
            return None;
        };
        if state.target != Some(self.value) {
            state.from = state.target.map_or(self.value, |was| state.at(was));
            state.since = (!super::motion::reduced() && state.from != self.value)
                .then(std::time::Instant::now);
            state.target = Some(self.value);
        }
        if state
            .since
            .is_some_and(|since| super::motion::moving(since, super::motion::GROW))
        {
            return Some(canvas::Action::request_redraw());
        }
        state.since = None;
        None
    }

    fn draw(
        &self,
        state: &Growing,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if let Some(pen) = self.pen {
            let value = state.at(self.value);
            match self.meter {
                Some(meter) => meter.draw(&mut frame, bounds.size(), value, self.fill),
                None => hatch(&mut frame, bounds.size(), value, (pen, self.fill)),
            }
            return vec![frame.into_geometry()];
        }
        frame.fill(&round(bounds.width, bounds.height), self.track);
        let part = bounds.width * state.at(self.value);
        if part > 0.0 {
            let part = part.max(bounds.height);
            frame.fill(&round(part, bounds.height), fade(self.fill, 0.0, part));
        }
        vec![frame.into_geometry()]
    }
}

/// A bar drawn with the pen: an outline, and slanted strokes over the first `part` (0 to 1) of it.
fn hatch(frame: &mut Frame, size: Size, part: f32, (pen, ink): (Color, Color)) {
    /// From one stroke to the next, a stroke's width, and how far its top leans.
    const STEP: f32 = 5.0;
    const WIDE: f32 = 2.0;
    let (w, h) = (size.width, size.height);
    let inside = pill(0.0, w, h);
    let (end, lean) = (w * part, h * 0.47);
    let mut x = 0.0;
    while x < end {
        let to = (x + WIDE).min(end);
        let shape = vec![
            Point::new(x + lean, 0.0),
            Point::new(to + lean, 0.0),
            Point::new(to, h),
            Point::new(x, h),
        ];
        let cut = within(shape, &inside);
        if let Some((first, others)) = cut.split_first() {
            let path = Path::new(|p| {
                p.move_to(*first);
                others.iter().for_each(|point| p.line_to(*point));
                p.close();
            });
            frame.fill(&path, ink);
        }
        x += STEP;
    }
    let edge = Path::rounded_rectangle(
        Point::new(0.5, 0.5),
        Size::new((w - 1.0).max(0.0), (h - 1.0).max(0.0)),
        ((h - 1.0) / 2.0).max(0.0).into(),
    );
    frame.stroke(&edge, Stroke::default().with_color(pen).with_width(1.0));
}

/// The corners of a bar with round ends, `w` wide from `x0`, going clockwise on the screen.
fn pill(x0: f32, w: f32, h: f32) -> Vec<Point> {
    const STEPS: u8 = 12;
    let r = (h / 2.0).min(w / 2.0);
    let end = |centre: f32, from: f32| {
        (0..=STEPS).map(move |step| {
            let turn = from + std::f32::consts::PI * f32::from(step) / f32::from(STEPS);
            Point::new(centre + r * turn.cos(), r + r * turn.sin())
        })
    };
    end(x0 + w - r, -std::f32::consts::FRAC_PI_2)
        .chain(end(x0 + r, std::f32::consts::FRAC_PI_2))
        .collect()
}

/// The part of a polygon inside a convex one that goes clockwise on the screen.
fn within(shape: Vec<Point>, clip: &[Point]) -> Vec<Point> {
    let mut shape = shape;
    for (index, from) in clip.iter().enumerate() {
        let to = clip[(index + 1) % clip.len()];
        let side = |point: Point| {
            (to.x - from.x) * (point.y - from.y) - (to.y - from.y) * (point.x - from.x)
        };
        let mut kept = Vec::with_capacity(shape.len() + 1);
        for (at, point) in shape.iter().enumerate() {
            let next = shape[(at + 1) % shape.len()];
            let (here, there) = (side(*point), side(next));
            if here >= 0.0 {
                kept.push(*point);
            }
            if (here >= 0.0) != (there >= 0.0) {
                let share = here / (here - there);
                kept.push(Point::new(
                    point.x + (next.x - point.x) * share,
                    point.y + (next.y - point.y) * share,
                ));
            }
        }
        shape = kept;
        if shape.is_empty() {
            break;
        }
    }
    shape
}

/// One run of a split bar: how many units it covers, its colour, and whether it fades in.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub units: usize,
    pub color: Color,
    pub fade: bool,
}

#[derive(Debug, Clone)]
struct Split {
    parts: Vec<Part>,
    total: usize,
    track: Color,
}

/// An 8 px bar on a dark card, filled from its start by each part in turn, out of `total` units.
pub fn split_bar<'a, M: 'a>(parts: Vec<Part>, total: usize) -> Element<'a, M> {
    let split = Split {
        parts,
        total: total.max(1),
        track: alpha(Color::WHITE, 10.0),
    };
    Canvas::new(split)
        .width(Length::Fill)
        .height(Length::Fixed(BarSize::Md.height()))
        .into()
}

impl<M> canvas::Program<M> for Split {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let round = pill(0.0, w, h);
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), (h / 2.0).into()),
            self.track,
        );
        let unit = w / self.total as f32;
        let mut x = 0.0_f32;
        for part in &self.parts {
            let wide = unit * part.units as f32;
            if wide <= 0.0 {
                continue;
            }
            let cut = within(
                vec![
                    Point::new(x, 0.0),
                    Point::new(x + wide, 0.0),
                    Point::new(x + wide, h),
                    Point::new(x, h),
                ],
                &round,
            );
            if let Some((first, others)) = cut.split_first() {
                let shape = Path::new(|p| {
                    p.move_to(*first);
                    for point in others {
                        p.line_to(*point);
                    }
                    p.close();
                });
                if part.fade {
                    frame.fill(&shape, fade(part.color, x, x + wide));
                } else {
                    frame.fill(&shape, part.color);
                }
            }
            x += wide;
        }
        vec![frame.into_geometry()]
    }
}

/// The width of the small limit bar beside a percentage.
const CHARGE: f32 = 44.0;

/// A small bar of the share of a limit used, coloured by how full it is.
pub fn charge<'a, M: 'a>(look: &Look, percent: f64) -> Element<'a, M> {
    let value = (percent / 100.0) as f32;
    container(bar(look, Some(value), BarSize::Md, Level::of(value), false))
        .width(Length::Fixed(CHARGE))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_warns_from_80_and_keeps_no_reading_apart_from_nothing() {
        assert_eq!(Level::of(0.79), Level::Normal);
        assert_eq!(Level::of(0.8), Level::High);
        assert_eq!(Level::of(1.0), Level::Full);
        assert_eq!(shown(None), Shown::Unknown);
        assert_eq!(shown(Some(0.0)), Shown::Empty);
        assert_eq!(shown(Some(1.4)), Shown::Part(1.0));
    }
}
