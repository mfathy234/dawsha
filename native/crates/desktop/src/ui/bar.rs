//! The striped progress bar: a round track with a diagonal striped fill, always shown beside its number.

use super::look::{alpha, mix, Look};
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path};
use iced::widget::Canvas;
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Bar height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarSize {
    /// 6 px: tabs, footers, small meters.
    Sm,
    /// 8 px: the default.
    Md,
    /// 14 px.
    Lg,
    /// 22 px: the hero bar of an anchor card.
    Hero,
}

impl BarSize {
    /// The bar's height in pixels.
    pub fn height(self) -> f32 {
        match self {
            BarSize::Sm => 6.0,
            BarSize::Md => 8.0,
            BarSize::Lg => 14.0,
            BarSize::Hero => 22.0,
        }
    }
}

/// How full a bar's value is, which sets its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The accent.
    Normal,
    /// 80% or more: amber.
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

#[derive(Debug, Clone, Copy)]
struct Stripes {
    value: Option<f32>,
    track: Color,
    hatch: Color,
    a: Color,
    b: Color,
    rtl: bool,
}

/// A striped bar. `value` is 0 to 1; `None` means there is no reading, drawn as a hatched track.
pub fn bar<'a, M: 'a>(
    look: &Look,
    value: Option<f32>,
    size: BarSize,
    level: Level,
    on_anchor: bool,
) -> Element<'a, M> {
    let base = match level {
        Level::Normal => look.p.accent,
        Level::High => look.p.needs,
        Level::Full => look.p.err,
    };
    let stripes = Stripes {
        value: value.map(|v| v.clamp(0.0, 1.0)),
        track: if on_anchor {
            alpha(Color::WHITE, 10.0)
        } else {
            alpha(look.p.text, 9.0)
        },
        hatch: if on_anchor {
            alpha(Color::WHITE, 12.0)
        } else {
            alpha(look.p.text, 9.0)
        },
        a: base,
        b: mix(base, Color::WHITE, 65.0),
        rtl: false,
    };
    Canvas::new(stripes)
        .width(Length::Fill)
        .height(Length::Fixed(size.height()))
        .into()
}

const THIN: f32 = 4.0;
const GROW: std::time::Duration = std::time::Duration::from_millis(240);

#[derive(Debug, Clone, Copy)]
struct Thin {
    value: f32,
    track: Color,
    fill: Color,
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
        self.from + (target - self.from) * super::motion::eased(since, GROW)
    }
}

/// A plain 4 px bar of `value` (0 to 1), which grows to a new value instead of jumping.
pub fn thin<'a, M: 'a>(look: &Look, value: f32) -> Element<'a, M> {
    Canvas::new(Thin {
        value: value.clamp(0.0, 1.0),
        track: look.fill_neutral,
        fill: look.p.accent,
    })
    .width(Length::Fill)
    .height(Length::Fixed(THIN))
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
            .is_some_and(|since| super::motion::moving(since, GROW))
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
        let round = |width: f32| {
            Path::rounded_rectangle(
                Point::ORIGIN,
                Size::new(width, bounds.height),
                (bounds.height / 2.0).into(),
            )
        };
        frame.fill(&round(bounds.width), self.track);
        let part = bounds.width * state.at(self.value);
        if part > 0.0 {
            frame.fill(&round(part.max(bounds.height)), self.fill);
        }
        vec![frame.into_geometry()]
    }
}

impl<M> canvas::Program<M> for Stripes {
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
        let r = h / 2.0;
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, Size::new(w, h), r.into()),
            self.track,
        );
        match self.value {
            None => hatch(&mut frame, w, h, self.hatch),
            Some(v) if v > 0.0 => {
                let fw = (v * w).max(h).min(w);
                let x0 = if self.rtl { w - fw } else { 0.0 };
                frame.fill(
                    &Path::rounded_rectangle(Point::new(x0, 0.0), Size::new(fw, h), r.into()),
                    self.a,
                );
                if fw > h {
                    // The stripes go on their own layer, drawn after the fill, so they sit on top of it.
                    let mut top = Frame::new(renderer, bounds.size());
                    stripes(&mut top, &pill(x0, fw, h), x0, fw, self.b);
                    return vec![frame.into_geometry(), top.into_geometry()];
                }
            }
            Some(_) => {}
        }
        vec![frame.into_geometry()]
    }
}

/// Diagonal stripes at -45 degrees, 5 px wide and 10 px apart measured across the stripe.
fn stripes(frame: &mut Frame, pill: &[Point], x0: f32, w: f32, color: Color) {
    let period = 10.0 * std::f32::consts::SQRT_2;
    bands(frame, pill, (x0, w), period, period / 2.0, color);
}

/// 1 px diagonal lines every 7 px: a bar with no reading.
fn hatch(frame: &mut Frame, w: f32, h: f32, color: Color) {
    bands(frame, &pill(0.0, w, h), (0.0, w), 7.0, 1.5, color);
}

/// Fills slanted bands, each cut to the pill so that none leaves its round ends. The cut is done on the points,
/// because a canvas clip is a rectangle.
fn bands(
    frame: &mut Frame,
    pill: &[Point],
    (x0, w): (f32, f32),
    period: f32,
    band: f32,
    color: Color,
) {
    let h = pill.iter().fold(0.0_f32, |top, point| top.max(point.y));
    let mut x = x0 - h;
    while x < x0 + w + h {
        let shape = within(
            vec![
                Point::new(x, 0.0),
                Point::new(x + band, 0.0),
                Point::new(x + band - h, h),
                Point::new(x - h, h),
            ],
            pill,
        );
        if let Some((first, others)) = shape.split_first() {
            let path = Path::new(|p| {
                p.move_to(*first);
                for point in others {
                    p.line_to(*point);
                }
                p.close();
            });
            frame.fill(&path, color);
        }
        x += period;
    }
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

/// One run of a split bar: how many units it covers, its colour, and whether it is striped.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub units: usize,
    pub color: Color,
    pub striped: bool,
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
        let mut top = Frame::new(renderer, bounds.size());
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
                frame.fill(&shape, part.color);
                if part.striped {
                    stripes(&mut top, &cut, x, wide, mix(part.color, Color::WHITE, 65.0));
                }
            }
            x += wide;
        }
        vec![frame.into_geometry(), top.into_geometry()]
    }
}

/// How many cells the small battery has.
const CHARGE_CELLS: u8 = 10;

/// A small battery: ten cells filled to the share used, coloured by how full it is.
pub fn charge<'a, M: 'a>(look: &Look, percent: f64) -> iced::Element<'a, M> {
    let color = match percent {
        p if p >= 90.0 => look.p.err,
        p if p >= 80.0 => look.p.needs,
        p if p >= 70.0 => look.p.working,
        _ => look.p.accent,
    };
    let mut cells = iced::widget::Row::new().spacing(1.5);
    for index in 0..CHARGE_CELLS {
        let on = f64::from(index) < (percent / f64::from(CHARGE_CELLS)).round();
        let fill = if on { color } else { alpha(look.p.text2, 18.0) };
        cells = cells.push(super::swatch(fill, 3.0, 12.0, 1.0));
    }
    cells.into()
}
