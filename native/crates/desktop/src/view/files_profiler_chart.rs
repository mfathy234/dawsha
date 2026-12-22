//! Canvas drawing for the Files profiler: the flame chart with hit testing and the counter lines.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, ProfilerState};
use crate::run_output::FlameLayout;
use crate::ui::{self, Look};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Program};
use iced::{Element, Length, Point, Rectangle, Size, Theme};

const ROW_HEIGHT: f32 = 22.0;

/// Draws the opened trace with one clickable box per frame.
pub(super) fn chart(state: &ProfilerState, look: &Look) -> Element<'static, Msg> {
    let Some(data) = state.flame.clone() else {
        return ui::empty_line(look, "Open a trace to see its flame chart.");
    };
    let rows = FlameLayout::new(&data)
        .layout(1.0)
        .iter()
        .map(|item| item.depth)
        .max()
        .map_or(1, |depth| depth + 1);
    let chart = Canvas::new(FlameChart { data, look: *look })
        .width(Length::Fill)
        .height(Length::Fixed((rows as f32 * ROW_HEIGHT).max(ROW_HEIGHT)));
    chart.into()
}

struct FlameChart {
    data: dawsha_profiler::speedscope::FlameData,
    look: Look,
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
                0 => self.look.p.accent,
                1 => self.look.p.working,
                2 => self.look.p.needs,
                _ => self.look.p.text3,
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
                    self.look.p.needs
                } else {
                    color
                },
            );
            if rect.width > 28.0 {
                frame.fill_text(canvas::Text {
                    content: format!("{label}  {total:.1} ms"),
                    position: Point::new(rect.x + 4.0, rect.y + 4.0),
                    color: self.look.p.on_accent,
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

const PLOT_HEIGHT: f32 = 90.0;

/// Several series under one ceiling, oldest first, with the newest at the right edge.
pub(super) struct Lines {
    pub series: Vec<(Vec<f64>, iced::Color)>,
    pub ceiling: f64,
    pub slots: usize,
}

impl Lines {
    pub(super) fn view<'a>(self) -> Element<'a, Msg> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(PLOT_HEIGHT))
            .into()
    }
}

impl Program<Msg> for Lines {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let step = bounds.width / self.slots.saturating_sub(1).max(1) as f32;
        for (values, color) in &self.series {
            let first = self.slots.saturating_sub(values.len());
            let points: Vec<Point> = values
                .iter()
                .enumerate()
                .map(|(at, value)| {
                    let share = (value / self.ceiling).clamp(0.0, 1.0) as f32;
                    Point::new(
                        (first + at) as f32 * step,
                        bounds.height - 4.0 - (bounds.height - 8.0) * share,
                    )
                })
                .collect();
            let path = canvas::Path::new(|path| {
                for (at, point) in points.iter().enumerate() {
                    if at == 0 {
                        path.move_to(*point);
                    } else {
                        path.line_to(*point);
                    }
                }
            });
            frame.stroke(
                &path,
                canvas::Stroke::default().with_color(*color).with_width(1.8),
            );
        }
        vec![frame.into_geometry()]
    }
}
