//! A small loading spinner: an arc that turns once every 900 ms, drawn on the canvas in the
//! muted text colour, once per displayed frame while it is on screen. Under reduced motion it stays still, as a
//! static arc.

use super::look::Look;
use super::motion;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::widget::canvas::{path::Arc, Frame, LineCap, Path, Stroke};
use iced::{
    window, Color, Element, Event, Length, Point, Radians, Rectangle, Renderer, Size, Theme, Vector,
};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The spinner's diameter.
pub const SIZE: f32 = 14.0;
/// How long one turn takes.
pub const TURN: Duration = Duration::from_millis(900);
/// The arc covers three quarters of the circle, so the turning reads.
const SWEEP: f32 = PI * 1.5;
const WIDTH: f32 = 2.0;
/// Whole turns, so it comes to rest where it set off.
const TURNS: u32 = 5;

/// About 30 pictures a second: it turns for as long as the work does, so it must stay cheap.
const FRAME: Duration = Duration::from_millis(33);

static START: OnceLock<Instant> = OnceLock::new();

/// The spinner's start angle, in radians, after `elapsed`: one full turn every `TURN`, wrapping
/// back to zero, and zero throughout under reduced motion.
pub fn spinner_angle(elapsed: Duration, reduced: bool) -> f32 {
    if reduced {
        return 0.0;
    }
    (elapsed.as_secs_f32() / TURN.as_secs_f32()).fract() * TAU
}

/// The spinner, in the muted text colour.
pub fn spinner<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    Element::new(Spinner {
        color: look.p.text3,
        side: SIZE,
        rests: None,
    })
}

/// The smaller spinner beside a line that says what is being worked on, in the working colour.
pub fn working<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    Element::new(Spinner {
        color: look.p.working,
        side: 12.0,
        rests: None,
    })
}

/// [`working`] that turns a few times whenever `key` changes and then rests: for a mark that may be up for hours,
/// as turning redraws the window.
pub fn working_rests<'a, M: 'a>(look: &Look, key: u64) -> Element<'a, M> {
    Element::new(Spinner {
        color: look.p.working,
        side: 12.0,
        rests: Some(key),
    })
}

struct Spinner {
    color: Color,
    side: f32,
    /// Rests after [`TURNS`]; a new number sets it off again.
    rests: Option<u64>,
}

impl Spinner {
    fn turning(&self, tree: &Tree) -> bool {
        match (self.rests, tree.state.downcast_ref::<Since>()) {
            (Some(_), Some((_, since))) => motion::moving(*since, TURN * TURNS),
            _ => !motion::reduced(),
        }
    }
}

/// The number it last set off for, and when.
type Since = Option<(u64, Instant)>;

impl<M> Widget<M, Theme, Renderer> for Spinner {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Since>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Since::None)
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.side), Length::Fixed(self.side))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let side = self.side;
        layout::Node::new(limits.resolve(side, side, Size::new(side, side)))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let since = tree.state.downcast_mut::<Since>();
            if let Some(key) = self
                .rests
                .filter(|key| since.is_none_or(|(old, _)| old != *key))
            {
                *since = Some((key, *now));
            }
            if self.turning(tree) && layout.bounds().intersects(viewport) {
                shell.request_redraw_at(*now + FRAME);
            }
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
        viewport: &Rectangle,
    ) {
        use iced::advanced::graphics::geometry::Renderer as _;
        use iced::advanced::Renderer as _;
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let mut frame = Frame::new(renderer, bounds.size());
        let gone = match (self.rests, tree.state.downcast_ref::<Since>()) {
            (Some(_), Some((_, since))) => since.elapsed(),
            _ => START.get_or_init(Instant::now).elapsed(),
        };
        let start = spinner_angle(gone, !self.turning(tree));
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let radius = bounds.width.min(bounds.height) / 2.0 - WIDTH / 2.0;
        let arc = Path::new(|path| {
            path.arc(Arc {
                center,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + SWEEP),
            });
        });
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(WIDTH)
            .with_line_cap(LineCap::Round);
        frame.stroke(&arc, stroke);
        let geometry = frame.into_geometry();
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}
