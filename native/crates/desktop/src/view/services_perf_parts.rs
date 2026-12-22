//! The pieces of the Performance page: one resource graph and the request list.

use super::services::{act, view_act};
use crate::app::{App, Msg};
use crate::services_pages::{PerfItem, DB_PORTS};
use crate::services_ui::{Msg as ServicesMsg, Page};
use crate::services_view::ViewMsg;
use crate::ui::{self, icons, Chart, Choice, Ink, Kind, Look, Role, Size};
use dawsha_services::service_history::{graph_ceiling, series_stats, HistoryRange, ResourceSample};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, Row, Space};
use iced::{Element, Length};

const STATUSES: [&str; 4] = [
    "All statuses",
    "2xx success",
    "4xx client errors",
    "5xx server errors",
];
/// The most request rows listed.
const REQUESTS: usize = 50;

pub(super) fn graph<'a>(
    look: Look,
    samples: &[ResourceSample],
    range: HistoryRange,
    cpu: bool,
    narrow: bool,
) -> Element<'a, Msg> {
    let values: Vec<f64> = samples
        .iter()
        .filter_map(|sample| {
            if cpu {
                sample.cpu
            } else {
                Some(sample.memory_mb)
            }
        })
        .collect();
    let stats = series_stats(&values);
    let (name, icon, unit, step, line) = if cpu {
        ("CPU usage", icons::CPU, "%", 10.0, look.p.accent)
    } else {
        ("Memory", icons::MEMORY, " MB", 50.0, look.p.working)
    };
    let (latest, peak, average) = stats.map_or_else(
        || ("—".to_string(), String::new(), String::new()),
        |stats| {
            let latest = if cpu {
                format!("{:.1}", stats.latest)
            } else {
                format!("{:.0}", stats.latest)
            };
            (
                latest,
                format!("Peak {:.0}{unit}", stats.peak),
                format!("Avg {:.0}{unit}", stats.average),
            )
        },
    );
    let chart = ui::chart(
        Chart {
            values,
            ceiling: graph_ceiling(stats.map_or(0.0, |stats| stats.peak), step),
            slots: match range {
                HistoryRange::Minute => 30,
                HistoryRange::FiveMinutes | HistoryRange::FifteenMinutes => 150,
            },
            line,
            grid: look.line,
        },
        if narrow { 104.0 } else { 150.0 },
    );
    let ticks = match range {
        HistoryRange::Minute => ["60s", "45s", "30s", "15s", "Now"],
        HistoryRange::FiveMinutes => ["5m", "3m 45s", "2m 30s", "1m 15s", "Now"],
        HistoryRange::FifteenMinutes => ["15m", "11m 15s", "7m 30s", "3m 45s", "Now"],
    };
    let mut axis = Row::new();
    for (at, tick) in ticks.into_iter().enumerate() {
        if at > 0 {
            axis = axis.push(Space::new().width(Length::Fill));
        }
        axis = axis.push(ui::tc(&look, Role::Caption, Ink::Text2, tick));
    }
    let mut value = row![ui::tc(&look, Role::Display, Ink::Text, latest)]
        .spacing(2)
        .align_y(Vertical::Bottom);
    if stats.is_some() {
        value = value.push(ui::tc(&look, Role::DialogTitle, Ink::Text, unit.trim()));
    }
    let content = column![
        row![
            ui::icon_sized(icon, ui::tokens::ICON_MD, line),
            ui::t(&look, Role::Label, name),
            container(ui::tc(&look, Role::Secondary, Ink::Text2, peak))
                .width(Length::Fill)
                .align_x(Horizontal::Right),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center),
        row![
            value,
            container(ui::tc(&look, Role::Secondary, Ink::Text2, average))
                .width(Length::Fill)
                .align_x(Horizontal::Right),
        ]
        .align_y(Vertical::Center),
        chart,
        axis,
    ]
    .spacing(ui::tokens::SP2)
    .padding(if narrow {
        ui::tokens::SP3
    } else {
        ui::tokens::SP4
    });
    ui::sunk(&look, content, ui::tokens::R_CARD)
        .width(Length::Fill)
        .into()
}

/// The status of a request line "HH:MM:SS.mmm LEVEL METHOD /path 200", newest first.
fn request_rows(output: &str) -> Vec<(String, String, String, u16)> {
    output
        .lines()
        .rev()
        .filter_map(|line| {
            let time = line.trim().split_whitespace().next()?;
            let (method, path, status) =
                dawsha_services::agent_handoff::parse_http_row(line.trim())?;
            Some((time.split('.').next()?.to_string(), method, path, status))
        })
        .collect()
}

pub(super) fn requests<'a>(app: &'a App, look: Look, item: &PerfItem) -> Element<'a, Msg> {
    let state = &app.services;
    let database = item.port.is_some_and(|port| DB_PORTS.contains(&port));
    let mut head = row![container(ui::t(
        &look,
        Role::DialogTitle,
        if database {
            "Database"
        } else {
            "HTTP requests"
        }
    ))
    .width(Length::Fill)]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    if database {
        head = head.push(
            ui::btn(&look, Kind::Default, "Open database")
                .size(Size::Sm)
                .icon(icons::DATABASE)
                .on_press(act(ServicesMsg::Page(Page::Databases))),
        );
    } else if item.http {
        head = head.push(ui::select_field(
            &look,
            STATUSES
                .iter()
                .enumerate()
                .map(|(at, label)| Choice::new(at.to_string(), *label))
                .collect(),
            &state.view.status_filter.to_string(),
            190.0,
            |value| view_act(ViewMsg::PerfStatus(value.parse().unwrap_or(0))),
        ));
    }
    let snapshot = state
        .live_requests
        .as_ref()
        .filter(|(key, _)| key == &item.key)
        .map(|(_, data)| data);
    let rows = snapshot.map_or_else(Vec::new, |data| request_rows(&data.output));
    let family = [0, 2, 4, 5]
        .get(state.view.status_filter)
        .copied()
        .unwrap_or(0);
    let listed: Vec<_> = rows
        .iter()
        .filter(|row| item.http && (family == 0 || row.3 / 100 == family))
        .take(REQUESTS)
        .collect();
    let body: Element<'a, Msg> = if listed.is_empty() {
        let words = if database {
            "Open the database to browse its tables and run queries."
        } else if !item.http {
            "Live requests are available for local ASP.NET Core services."
        } else if !crate::live_requests::helper_available() {
            "Live requests are not available in this build."
        } else if snapshot.is_some_and(|data| data.closed) {
            "Live request feed unavailable. Refresh to retry."
        } else if !rows.is_empty() {
            "No requests match this filter."
        } else if snapshot.is_some_and(|data| data.active) {
            "Listening for requests. Send one to this port."
        } else {
            "Starting the live request feed…"
        };
        ui::tc(&look, Role::Body, Ink::Text2, words).into()
    } else {
        let line = |time: String, method: String, path: String, status: String, ink: Ink| {
            row![
                container(ui::tc(&look, Role::Body, Ink::Text, time)).width(90),
                container(ui::tc(&look, Role::Mono, Ink::Working, method)).width(80),
                container(ui::fit_line(&look, Role::Mono, Ink::Text, path))
                    .width(Length::Fill)
                    .clip(true),
                container(ui::tc(&look, Role::Body, ink, status)).width(60),
            ]
            .spacing(ui::tokens::SP4)
        };
        let headline = row![
            container(ui::tc(&look, Role::Label, Ink::Text2, "Time")).width(90),
            container(ui::tc(&look, Role::Label, Ink::Text2, "Method")).width(80),
            container(ui::tc(&look, Role::Label, Ink::Text2, "Path")).width(Length::Fill),
            container(ui::tc(&look, Role::Label, Ink::Text2, "Status")).width(60),
        ]
        .spacing(ui::tokens::SP4)
        .padding([10.0, ui::tokens::SP4]);
        let mut table = column![ui::sunk(&look, headline, 0.0).width(Length::Fill)];
        for (time, method, path, status) in listed {
            let ink = match status {
                500.. => Ink::Danger,
                400..=499 => Ink::Needs,
                _ => Ink::Accent,
            };
            table = table
                .push(
                    container(line(
                        time.clone(),
                        method.clone(),
                        path.clone(),
                        status.to_string(),
                        ink,
                    ))
                    .padding([10.0, ui::tokens::SP4]),
                )
                .push(ui::seam(&look));
        }
        table.into()
    };
    column![Space::new().height(ui::tokens::SP2), head, body]
        .spacing(ui::tokens::SP3)
        .into()
}
