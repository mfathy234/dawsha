//! The Services graph: the CPU and memory lines of the selected service, drawn with the canvas from the points the services crate
//! scales into the box (services/service_history.rs spark_points).

use crate::services_ui::GraphLines;
use iced::mouse;
use iced::widget::canvas::{self, Frame, LineCap, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Theme};

/// The stroke width of each line, in pixels.
const LINE_WIDTH: f32 = 1.5;

/// The two lines of a service's resource history, in their colours.
pub struct Graph {
    pub lines: GraphLines,
    pub cpu: Color,
    pub memory: Color,
}

impl<Message> canvas::Program<Message> for Graph {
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
        stroke(&mut frame, &self.lines.cpu, self.cpu);
        stroke(&mut frame, &self.lines.memory, self.memory);
        vec![frame.into_geometry()]
    }
}

fn stroke(frame: &mut Frame, points: &[(f64, f64)], color: Color) {
    if points.len() < 2 {
        return;
    }
    let path = Path::new(|builder| {
        for (index, (x, y)) in points.iter().enumerate() {
            let point = Point::new(*x as f32, *y as f32);
            if index == 0 {
                builder.move_to(point);
            } else {
                builder.line_to(point);
            }
        }
    });
    frame.stroke(
        &path,
        Stroke::default()
            .with_color(color)
            .with_width(LINE_WIDTH)
            .with_line_cap(LineCap::Round),
    );
}
