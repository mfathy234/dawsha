//! The In this chat tab's live activity: a row that arrives or is touched again, the dot that
//! says so, and a number that counts up. Each asks for its own frames only while it moves.

use super::look::Look;
use super::motion;
use super::tokens::R_CONTROL;
use super::typo::Role;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{mouse, overlay, renderer, Clipboard, Shell};
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::Canvas;
use iced::{
    window, Background, Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle,
    Renderer, Size, Theme, Vector,
};
use std::time::{Duration, Instant};

const STAYS: Duration = Duration::from_secs(6);
const DOT: f32 = 16.0;

/// `content` marked as moved at `since`: a new one slides into place, and a tint behind both fades once.
pub fn arrived<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    since: Option<(Instant, bool)>,
) -> Element<'a, M> {
    Element::new(Arrived {
        content: content.into(),
        since,
        tint: look.p.accent,
    })
}

struct Arrived<'a, M> {
    content: Element<'a, M>,
    since: Option<(Instant, bool)>,
    tint: Color,
}

impl<M> Arrived<'_, M> {
    fn moving(&self) -> Option<(Duration, bool)> {
        self.since
            .map(|(at, new)| (at.elapsed(), new))
            .filter(|(gone, _)| !motion::reduced() && *gone < motion::TOUCH_TINT)
    }
}

impl<'a, M: 'a> Widget<M, Theme, Renderer> for Arrived<'a, M> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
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
        if self.moving().is_some()
            && matches!(event, Event::Window(window::Event::RedrawRequested(_)))
        {
            shell.request_redraw();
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
        let mut offset = 0.0;
        if let Some((gone, new)) = self.moving() {
            let left = 1.0 - gone.as_secs_f32() / motion::TOUCH_TINT.as_secs_f32();
            let strength = if new { 0.14 } else { 0.22 };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        radius: R_CONTROL.into(),
                        ..Border::default()
                    },
                    ..renderer::Quad::default()
                },
                Background::Color(Color {
                    a: strength * left,
                    ..self.tint
                }),
            );
            if new && gone < motion::TOUCH_IN {
                let rest = 1.0 - gone.as_secs_f32() / motion::TOUCH_IN.as_secs_f32();
                offset = motion::ARRIVE_RISE * rest * rest * rest;
            }
        }
        let child = layout.children().next().unwrap();
        renderer.with_translation(Vector::new(0.0, offset), |renderer| {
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

/// The dot of something the agent just touched: one ring goes out from it, then it rests until it is old.
pub fn ping<'a, M: 'a>(look: &Look, since: Instant) -> Element<'a, M> {
    Canvas::new(Ping {
        color: look.p.accent,
        since,
    })
    .width(Length::Fixed(DOT))
    .height(Length::Fixed(DOT))
    .into()
}

struct Ping {
    color: Color,
    since: Instant,
}

impl<M> canvas::Program<M> for Ping {
    type State = ();

    fn update(
        &self,
        _state: &mut (),
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return None;
        }
        let gone = self.since.elapsed();
        if gone < motion::PING && !motion::reduced() {
            Some(canvas::Action::request_redraw())
        } else {
            // One more frame when the dot is old, which takes it away.
            (gone < STAYS).then(|| canvas::Action::request_redraw_at(self.since + STAYS))
        }
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let gone = self.since.elapsed();
        if gone >= STAYS {
            return vec![frame.into_geometry()];
        }
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        if gone < motion::PING && !motion::reduced() {
            let step = motion::eased(self.since, motion::PING);
            frame.stroke(
                &Path::circle(center, 3.5 + 4.0 * step),
                Stroke::default().with_width(1.0).with_color(Color {
                    a: 0.55 * (1.0 - step),
                    ..self.color
                }),
            );
        }
        frame.fill(&Path::circle(center, 3.5), self.color);
        vec![frame.into_geometry()]
    }
}

/// The height of the line [`count_up`] draws.
const NUMBER_LINE: f32 = 20.0;

/// A summary number whose leading digits count from what it showed before.
pub fn count_up<'a, M: 'a>(
    font: Font,
    color: Color,
    value: String,
    animate: bool,
) -> Element<'a, M> {
    count_up_sized(
        (Role::Label.metrics().0, NUMBER_LINE),
        font,
        color,
        value,
        animate,
    )
}

/// [`count_up`] in a size and line height of its own.
pub fn count_up_sized<'a, M: 'a>(
    (size, line): (f32, f32),
    font: Font,
    color: Color,
    value: String,
    animate: bool,
) -> Element<'a, M> {
    Canvas::new(Count {
        size,
        line,
        font,
        color,
        value,
        animate,
    })
    .width(Length::Fill)
    .height(Length::Fixed(line))
    .into()
}

struct Count {
    size: f32,
    line: f32,
    font: Font,
    color: Color,
    value: String,
    animate: bool,
}

#[derive(Default)]
struct Counting {
    target: Option<u64>,
    from: u64,
    since: Option<Instant>,
}

fn leading(value: &str) -> Option<(u64, &str)> {
    let end = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    Some((value[..end].parse().ok()?, &value[end..]))
}

impl Counting {
    fn at(&self, target: u64) -> u64 {
        let Some(since) = self.since else {
            return target;
        };
        let eased = motion::eased(since, motion::COUNT);
        let from = self.from as f64;
        (from + (target as f64 - from) * f64::from(eased)).round() as u64
    }
}

impl<M> canvas::Program<M> for Count {
    type State = Counting;

    fn update(
        &self,
        state: &mut Counting,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            return None;
        }
        let target = leading(&self.value)?.0;
        if state.target != Some(target) {
            state.from = state.target.map_or(target, |was| state.at(was));
            state.since =
                (self.animate && !motion::reduced() && state.from != target).then(Instant::now);
            state.target = Some(target);
        }
        state
            .since
            .filter(|since| motion::moving(*since, motion::COUNT))
            .map(|_| canvas::Action::request_redraw())
    }

    fn draw(
        &self,
        state: &Counting,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let shown = match leading(&self.value) {
            Some((target, rest)) if state.target == Some(target) => {
                format!("{}{rest}", state.at(target))
            }
            _ => self.value.clone(),
        };
        frame.fill_text(canvas::Text {
            content: shown,
            position: Point::ORIGIN,
            color: self.color,
            size: Pixels(self.size),
            line_height: iced::widget::text::LineHeight::Absolute(Pixels(self.line)),
            font: self.font,
            shaping: iced::widget::text::Shaping::Advanced,
            ..canvas::Text::default()
        });
        vec![frame.into_geometry()]
    }
}
