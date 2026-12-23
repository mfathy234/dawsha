//! Canvas drawing for the Files profiler: the flame chart with hit testing and the counter lines.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, ProfilerState};
use crate::run_output::FlameLayout;
use crate::ui::{self, Look};
use iced::keyboard::{self, key::Named};
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Program};
use iced::{Element, Length, Point, Rectangle, Size, Theme};

const ROW_HEIGHT: f32 = 22.0;
/// The width one letter of a frame's label takes, rounded up.
const LETTER: f32 = 6.0;
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(400);

/// Draws the opened trace with one clickable box per frame.
pub(super) fn chart(state: &ProfilerState, look: &Look) -> Element<'static, Msg> {
    let Some(data) = state.flame.clone() else {
        return ui::empty_line(look, "Open a trace to see its flame chart.");
    };
    let root = Some(state.flame_root)
        .filter(|root| *root < data.rows.len())
        .unwrap_or(0);
    let rows = FlameLayout::new(&data).height(root);
    let chart = Canvas::new(FlameChart {
        data,
        root,
        selected: state.flame_selected,
        search: state.flame_search.trim().to_lowercase(),
        look: *look,
    })
    .width(Length::Fill)
    .height(Length::Fixed((rows as f32 * ROW_HEIGHT).max(ROW_HEIGHT)));
    chart.into()
}

struct FlameChart {
    data: dawsha_profiler::speedscope::FlameData,
    root: usize,
    selected: Option<usize>,
    search: String,
    look: Look,
}

#[derive(Default)]
struct ChartState {
    hovered: Option<usize>,
    /// Whether the keys move the picked frame: the last press was on the chart.
    focused: bool,
    pressed: Option<(usize, std::time::Instant)>,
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
        let boxes = FlameLayout::new(&self.data).layout_from(self.root, bounds.width);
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
            let dim = !self.search.is_empty() && !label.to_lowercase().contains(&self.search);
            let fill = if state.hovered == Some(item.row) {
                self.look.p.needs
            } else {
                color
            };
            frame.fill_rectangle(
                Point::new(rect.x, rect.y),
                Size::new(rect.width, rect.height),
                if dim { fill.scale_alpha(0.25) } else { fill },
            );
            if self.selected == Some(item.row) {
                frame.stroke_rectangle(
                    Point::new(rect.x + 1.0, rect.y + 1.0),
                    Size::new((rect.width - 2.0).max(0.0), rect.height - 2.0),
                    canvas::Stroke::default()
                        .with_color(self.look.p.text)
                        .with_width(2.0),
                );
            }
            let text = fitting_label(label, *total, rect.width - 8.0);
            if !text.is_empty() {
                frame.fill_text(canvas::Text {
                    content: text,
                    position: Point::new(rect.x + 4.0, rect.y + 4.0),
                    color: if dim {
                        self.look.p.text
                    } else {
                        self.look.p.on_accent
                    },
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
        if let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) = event {
            return state.focused.then(|| self.key(key)).flatten();
        }
        let press = matches!(
            event,
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        );
        let Some(position) = cursor.position_in(bounds) else {
            state.hovered = None;
            if press {
                state.focused = false;
            }
            return None;
        };
        let hit = self.hit(position, bounds.width);
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                state.hovered = hit;
                let layout = FlameLayout::new(&self.data);
                let hovered = hit.and_then(|row| {
                    self.data
                        .rows
                        .get(row)
                        .map(|item| (layout.name(row).to_string(), item.2))
                });
                Some(
                    canvas::Action::publish(Msg::Files(FilesMsg::ProfilerFrameHovered(hovered)))
                        .and_capture(),
                )
            }
            _ if press => {
                state.focused = true;
                let row = hit?;
                let now = std::time::Instant::now();
                let twice = state
                    .pressed
                    .is_some_and(|(last, at)| last == row && now.duration_since(at) < DOUBLE_CLICK);
                state.pressed = (!twice).then_some((row, now));
                let message = if twice {
                    FilesMsg::ProfilerZoom(row)
                } else {
                    FilesMsg::ProfilerPickNode(row)
                };
                Some(canvas::Action::publish(Msg::Files(message)).and_capture())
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

/// The most of a frame's name and time that fits, or nothing.
fn fitting_label(name: &str, total: f64, room: f32) -> String {
    let fits = |text: &str| text.chars().count() as f32 * LETTER <= room;
    let timed = format!("{name}  {total:.1} ms");
    if fits(&timed) {
        return timed;
    }
    if fits(name) {
        return name.to_string();
    }
    let method = name.split('(').next().unwrap_or(name);
    let short = method.rsplit('.').next().unwrap_or(method);
    if fits(short) {
        short.to_string()
    } else {
        String::new()
    }
}

impl FlameChart {
    /// Arrows move between frames, Enter zooms to the picked one.
    fn key(&self, key: &keyboard::Key) -> Option<canvas::Action<Msg>> {
        let layout = FlameLayout::new(&self.data);
        let current = self.selected.unwrap_or(self.root);
        let next = match key.as_ref() {
            keyboard::Key::Named(Named::ArrowLeft) => layout.sibling(current, false),
            keyboard::Key::Named(Named::ArrowRight) => layout.sibling(current, true),
            keyboard::Key::Named(Named::ArrowUp) => {
                layout.parent(current).filter(|_| current != self.root)
            }
            keyboard::Key::Named(Named::ArrowDown) => layout.first_child(current),
            keyboard::Key::Named(Named::Enter) => {
                let zoom = Msg::Files(FilesMsg::ProfilerZoom(current));
                return Some(canvas::Action::publish(zoom).and_capture());
            }
            _ => return None,
        };
        Some(match next {
            Some(node) => {
                canvas::Action::publish(Msg::Files(FilesMsg::ProfilerPickNode(node))).and_capture()
            }
            None => canvas::Action::capture(),
        })
    }

    fn hit(&self, point: Point, width: f32) -> Option<usize> {
        FlameLayout::new(&self.data)
            .layout_from(self.root, width)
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
