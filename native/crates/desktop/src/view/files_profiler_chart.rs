//! Canvas drawing and hit testing for the Files profiler flame chart.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, ProfilerState};
use crate::run_output::FlameLayout;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Program};
use iced::{Color, Element, Length, Point, Rectangle, Size, Theme};

const ROW_HEIGHT: f32 = 22.0;

/// Draws the opened trace with one clickable box per frame.
pub(super) fn chart(state: &ProfilerState) -> Element<'static, Msg> {
    let Some(data) = state.flame.clone() else {
        return iced::widget::text("Open a trace to see its flame chart.")
            .size(12)
            .into();
    };
    let rows = data
        .rows
        .iter()
        .map(|row| row.4)
        .filter_map(|depth| usize::try_from(depth).ok())
        .max()
        .map_or(1, |depth| depth + 1);
    let chart = Canvas::new(FlameChart { data })
        .width(Length::Fill)
        .height(Length::Fixed(
            (rows as f32 * ROW_HEIGHT).clamp(ROW_HEIGHT, 440.0),
        ));
    chart.into()
}

struct FlameChart {
    data: dawsha_profiler::speedscope::FlameData,
}

#[derive(Default)]
struct ChartState {
    hovered: Option<usize>,
}

impl Program<Msg> for FlameChart {
    type State = ChartState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let boxes = FlameLayout::new(&self.data).layout(bounds.width);
        for item in boxes {
            let Some((name, kind, total, _, _)) = self.data.rows.get(item.row) else {
                continue;
            };
            let label = self.data.names.get(*name).map(String::as_str).unwrap_or("");
            let color = match kind {
                0 => Color::from_rgb8(37, 160, 112),
                1 => Color::from_rgb8(86, 121, 176),
                2 => Color::from_rgb8(180, 119, 54),
                _ => Color::from_rgb8(101, 103, 116),
            };
            let y = item.depth as f32 * ROW_HEIGHT;
            let rect = Rectangle {
                x: item.x,
                y,
                width: item.width.max(0.0),
                height: ROW_HEIGHT - 2.0,
            };
            frame.fill_rectangle(
                Point::new(rect.x, rect.y),
                Size::new(rect.width, rect.height),
                if state.hovered == Some(item.row) {
                    Color::from_rgb8(239, 191, 74)
                } else {
                    color
                },
            );
            if rect.width > 28.0 {
                frame.fill_text(canvas::Text {
                    content: format!("{label}  {total:.1} ms"),
                    position: Point::new(rect.x + 4.0, rect.y + 4.0),
                    color: Color::WHITE,
                    size: 11.0.into(),
                    ..canvas::Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Msg>> {
        let Some(position) = cursor.position_in(bounds) else {
            state.hovered = None;
            return None;
        };
        let hit = self.hit(position, bounds.width);
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                state.hovered = hit;
                let hovered = hit.and_then(|row| {
                    self.data.rows.get(row).and_then(|item| {
                        self.data
                            .names
                            .get(item.0)
                            .map(|name| (name.clone(), item.2))
                    })
                });
                Some(
                    canvas::Action::publish(Msg::Files(FilesMsg::ProfilerFrameHovered(hovered)))
                        .and_capture(),
                )
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let selected = hit
                    .and_then(|row| {
                        self.data
                            .rows
                            .get(row)
                            .and_then(|item| self.data.names.get(item.0))
                    })
                    .cloned();
                selected.map(|frame| {
                    canvas::Action::publish(Msg::Files(FilesMsg::ProfilerFrameSelected(frame)))
                        .and_capture()
                })
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.hovered.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl FlameChart {
    fn hit(&self, point: Point, width: f32) -> Option<usize> {
        FlameLayout::new(&self.data)
            .layout(width)
            .into_iter()
            .find(|item| {
                point.y >= item.depth as f32 * ROW_HEIGHT
                    && point.y < (item.depth as f32 + 1.0) * ROW_HEIGHT
                    && point.x >= item.x
                    && point.x < item.x + item.width
            })
            .map(|item| item.row)
    }
}
