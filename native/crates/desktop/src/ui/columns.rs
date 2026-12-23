//! Stacked columns: one per place, flat at the foot and round at the head, with a share per series.

use super::look::Look;
use super::tokens::{R_BADGE, SP1};
use super::typo::Role;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Path};
use iced::widget::{column, container, row};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Theme};

/// The widest a column grows.
const WIDEST: f32 = 96.0;

/// One column: its word under it, the values from the foot up and what the pointer says.
pub struct Stack {
    pub label: String,
    pub parts: Vec<(f64, Color)>,
    pub tip: String,
}

struct Column {
    parts: Vec<(f64, Color)>,
    top: f64,
}

/// Half the width of a column `width` wide at `y`, when its round head starts at `head`; its foot is flat.
fn half_width(y: f32, width: f32, head: f32) -> f32 {
    let radius = R_BADGE.min(width / 2.0);
    let depth = (head + radius - y).clamp(0.0, radius);
    width / 2.0 - radius + (radius * radius - depth * depth).max(0.0).sqrt()
}

impl<M> canvas::Program<M> for Column {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = bounds.width.min(WIDEST);
        let (middle, height) = (bounds.width / 2.0, bounds.height);
        let mut foot = height;
        let whole: f64 = self.parts.iter().map(|part| part.0.max(0.0)).sum();
        let share = if self.top > 0.0 {
            whole / self.top
        } else {
            0.0
        };
        let crown = height - share.clamp(0.0, 1.0) as f32 * height;
        for &(value, color) in &self.parts {
            if value <= 0.0 || self.top <= 0.0 {
                continue;
            }
            let tall = (value / self.top).clamp(0.0, 1.0) as f32 * height;
            let head = (foot - tall).max(0.0);
            let steps = (foot - head).ceil().max(1.0) as usize;
            let at = |i: usize| head + (foot - head) * i as f32 / steps as f32;
            let shape = Path::new(|path| {
                path.move_to(Point::new(middle - half_width(at(0), width, crown), at(0)));
                for i in 0..=steps {
                    path.line_to(Point::new(middle + half_width(at(i), width, crown), at(i)));
                }
                for i in (0..=steps).rev() {
                    path.line_to(Point::new(middle - half_width(at(i), width, crown), at(i)));
                }
                path.close();
            });
            frame.fill(&shape, color);
            foot = head;
        }
        vec![frame.into_geometry()]
    }
}

/// The columns side by side under the ceiling `top`, `height` tall, each with its word below.
pub fn stacked<'a, M: 'a>(
    look: &Look,
    stacks: Vec<Stack>,
    top: f64,
    height: f32,
) -> Element<'a, M> {
    let mut places = row![].spacing(SP1).width(Length::Fill);
    for stack in stacks {
        let drawn = canvas::Canvas::new(Column {
            parts: stack.parts,
            top,
        })
        .width(Length::Fill)
        .height(Length::Fixed(height));
        let word = container(super::typo::line(
            look,
            Role::MonoSm,
            super::look::Ink::Text3,
            stack.label,
        ))
        .center_x(Length::Fill);
        places = places.push(super::tip_on(
            look,
            column![drawn, word].spacing(SP1).width(Length::Fill),
            stack.tip,
        ));
    }
    places.into()
}
