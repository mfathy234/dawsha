//! Draws collection runner settings, results and mock server calls.

use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};
use serde_json::Value;

use super::http_response::status_hue;

/// Draws collection runner progress and its run control.
pub(super) fn runner_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    let collection = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace.get("collections"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|collection| {
            collection.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
        });
    let Some(collection) = collection else {
        return ui::empty(
            look,
            "Nothing to run",
            "Make a collection and save requests into it, then run them in order here.",
            vec![ui::btn(look, Kind::Default, "Open collections")
                .on_press(Msg::Http(HttpMsg::Navigate(
                    crate::app::http::HttpPage::Collections,
                )))
                .into()],
        );
    };
    let requests = collection.get("requests").and_then(Value::as_object);
    // Requests inside folders run too, in the order the tree shows them.
    let order = if state.runner_order.is_empty() {
        dawsha_http::ordered_requests(collection, None).unwrap_or_default()
    } else {
        state.runner_order.clone()
    };
    let mut rows = column![].spacing(ui::tokens::SP1);
    for (index, id) in order.iter().enumerate() {
        let Some(request) = requests.and_then(|items| items.get(id)) else {
            continue;
        };
        let name = request
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Request");
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET");
        rows = rows.push(
            row![
                ui::check(
                    look,
                    "",
                    !state.runner_skipped.iter().any(|skip| skip == id),
                    {
                        let id = id.clone();
                        move |_| Msg::Http(HttpMsg::RunnerToggleRequest(id.clone()))
                    },
                ),
                container(http_kit::method_word(look, method)).width(Length::Fixed(36.0)),
                http_kit::elided(look, Role::Body, Ink::Text, None, name),
                ui::icon_btn(
                    look,
                    ui::icons::PREV,
                    "Move request up",
                    ui::IconSize::Sm,
                    false,
                    (index > 0).then(|| Msg::Http(HttpMsg::RunnerMoveRequest(id.clone(), true))),
                ),
                ui::icon_btn(
                    look,
                    ui::icons::NEXT,
                    "Move request down",
                    ui::IconSize::Sm,
                    false,
                    (index + 1 < order.len())
                        .then(|| Msg::Http(HttpMsg::RunnerMoveRequest(id.clone(), false))),
                ),
            ]
            .spacing(ui::tokens::SP1)
            .align_y(iced::Alignment::Center),
        );
    }
    if order.is_empty() {
        rows = rows.push(ui::empty_line(
            look,
            "This collection has no requests to run.",
        ));
    }
    let run_order = ui::section(look, "Run order", None, rows);
    let iterations = state.runner_iterations.unwrap_or(1).to_string();
    let data_label = state
        .runner_data_file
        .as_deref()
        .and_then(|path| std::path::Path::new(path).file_name())
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("Choose file…");
    let settings = column![
        ui::field(look, "Iterations", iterations)
            .label("Iterations")
            .compact()
            .on_input(|value| Msg::Http(HttpMsg::RunnerIterations(value))),
        ui::field(look, "Delay (ms)", state.runner_delay_ms.to_string())
            .label("Delay (ms)")
            .compact()
            .on_input(|value| Msg::Http(HttpMsg::RunnerDelay(value))),
        row![
            ui::line(look, Role::Label, Ink::Text, "Data file"),
            Space::new().width(Length::Fill),
            ui::btn(look, Kind::Default, ui::fit_text(data_label, 18))
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::PickRunnerData)),
        ]
        .push(state.runner_data_file.is_some().then(|| {
            ui::icon_btn(
                look,
                ui::icons::CLOSE_SMALL,
                "Remove data file",
                ui::IconSize::Sm,
                false,
                Some(Msg::Http(HttpMsg::RunnerDataPicked(Ok(None)))),
            )
        }))
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center),
        ui::check(
            look,
            "Stop on failure",
            state.runner_stop_on_failure,
            |value| Msg::Http(HttpMsg::RunnerStopOnFailure(value)),
        ),
        if state.running {
            ui::btn(look, Kind::Default, "Stop the run").on_press(Msg::Http(HttpMsg::CancelRun))
        } else {
            ui::btn(look, Kind::Primary, format!("Run {} requests", order.len()))
                .on_press(Msg::Http(HttpMsg::RunCollection))
        },
    ]
    .spacing(ui::tokens::SP2);
    let settings = ui::section(look, "Run settings", None, settings);
    let results: Element<'static, Msg> = match &state.progress {
        None => ui::empty_line(look, "Results appear here after a run."),
        Some(progress) => {
            let failed = progress
                .steps
                .iter()
                .filter(|step| step.status.is_none_or(|status| status >= 400))
                .count();
            let summary = format!(
                "{} of {} requests · {failed} failed",
                progress.completed, progress.total
            );
            let share = if progress.total == 0 {
                0.0
            } else {
                progress.completed as f64 / progress.total as f64
            };
            let mut lines = column![
                ui::line(look, Role::Secondary, Ink::Text2, summary),
                http_kit::span_bar(look, 0, http_kit::parts_of_thousand(share)),
            ]
            .spacing(ui::tokens::SP2);
            let mut iteration = 0;
            for step in &progress.steps {
                if step.iteration != iteration {
                    iteration = step.iteration;
                    lines = lines.push(ui::line(
                        look,
                        Role::Caption,
                        Ink::Text3,
                        format!("Iteration {iteration}"),
                    ));
                }
                let status = step.status.map(u64::from);
                let mut line = column![row![
                    container(http_kit::method_word(look, &step.method)).width(Length::Fixed(36.0)),
                    http_kit::elided(look, Role::Body, Ink::Text, None, step.name.clone()),
                    http_kit::hued(
                        look,
                        status.map_or(http_kit::Hue::Red, status_hue),
                        status.map_or_else(|| "err".to_owned(), |code| code.to_string()),
                    ),
                ]
                .spacing(ui::tokens::SP2)
                .align_y(iced::Alignment::Center)];
                if let Some(error) = &step.error {
                    line = line.push(ui::t(look, Role::Caption, error.clone()));
                }
                lines = lines.push(line);
            }
            lines.into()
        }
    };
    let results = ui::section(look, "Run results", None, results);
    let name = collection["name"].as_str().unwrap_or("Collection");
    let head = page_head(look, "Runner", name.to_owned(), None);
    column![
        head,
        row![
            container(ui::scroll_sized(
                look,
                container(column![settings, run_order].spacing(ui::tokens::SP4))
                    .padding(ui::tokens::SP4),
                Length::Fill,
                Length::Fill,
            ))
            .width(Length::Fixed(320.0)),
            ui::card::seam_v(look),
            ui::scroll_sized(
                look,
                container(results).padding(ui::tokens::SP4),
                Length::Fill,
                Length::Fill,
            ),
        ]
        .height(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}

/// A page's title line: its name, what it is about and its one action.
fn page_head(
    look: &Look,
    title: &'static str,
    note: String,
    action: Option<Element<'static, Msg>>,
) -> Element<'static, Msg> {
    let line = row![
        ui::line(look, Role::SectionTitle, Ink::Text, title),
        http_kit::elided(look, Role::Secondary, Ink::Text3, None, note),
    ]
    .push(action)
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    column![
        container(line).padding([ui::tokens::SP3, ui::tokens::SP4]),
        ui::card::seam(look),
    ]
    .into()
}

/// Draws the active mock server and recent calls.
pub(super) fn mock_panel(
    state: &crate::app::http::HttpState,
    look: &Look,
) -> Element<'static, Msg> {
    let can_start = state.workspace.as_ref().is_some_and(|workspace| {
        workspace
            .get("collections")
            .and_then(Value::as_array)
            .is_some_and(|collections| {
                collections.iter().any(|collection| {
                    collection.get("id").and_then(Value::as_str) == state.collection_id.as_deref()
                })
            })
    });
    let control: Option<Element<'static, Msg>> = if state.mock_server.is_some() {
        Some(
            ui::btn(look, Kind::Default, "Stop mock server")
                .on_press(Msg::Http(HttpMsg::StopMock))
                .into(),
        )
    } else if can_start {
        Some(
            ui::btn(look, Kind::Primary, "Start mock server")
                .on_press(Msg::Http(HttpMsg::StartMock))
                .into(),
        )
    } else {
        None
    };
    let note = state.mock_server.as_ref().map_or_else(
        || "serves saved examples on a local port".to_owned(),
        |server| format!("http://127.0.0.1:{}", server.port),
    );
    let hits = state
        .mock_server
        .as_ref()
        .and_then(|server| {
            state
                .mock_manager
                .as_ref()
                .map(|manager| manager.log(&server.id))
        })
        .unwrap_or_default();
    let cells = |time: &'static str| ui::line(look, Role::Caption, Ink::Text3, time);
    let mut rows = column![http_kit::ruled(
        look,
        row![
            container(cells("Method")).width(Length::Fixed(64.0)),
            container(cells("Path")).width(Length::FillPortion(3)),
            container(cells("Status")).width(Length::Fixed(56.0)),
            container(cells("Served")).width(Length::FillPortion(2)),
        ]
        .spacing(ui::tokens::SP2)
        .height(Length::Fixed(24.0))
        .align_y(iced::Alignment::Center),
    )];
    if hits.is_empty() {
        rows = rows.push(
            container(ui::empty_line(
                look,
                if state.mock_server.is_some() {
                    "Waiting for the first call."
                } else if can_start {
                    "Start the server to see calls."
                } else {
                    "Select a collection to start its mock server."
                },
            ))
            .padding([ui::tokens::SP2, 0.0]),
        );
    }
    for hit in hits.into_iter().take(100) {
        let status = u64::from(hit.status);
        rows = rows.push(http_kit::ruled(
            look,
            row![
                container(http_kit::method_word(look, &hit.method)).width(Length::Fixed(64.0)),
                container(http_kit::elided(
                    look,
                    Role::MonoSm,
                    Ink::Text,
                    None,
                    hit.path
                ))
                .width(Length::FillPortion(3)),
                container(http_kit::hued(look, status_hue(status), status.to_string()))
                    .width(Length::Fixed(56.0)),
                container(http_kit::elided(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    None,
                    hit.example_name
                        .unwrap_or_else(|| "no example matches".to_owned()),
                ))
                .width(Length::FillPortion(2)),
            ]
            .spacing(ui::tokens::SP2)
            .height(Length::Fixed(28.0))
            .align_y(iced::Alignment::Center),
        ));
    }
    column![
        page_head(look, "Mock servers", note, control),
        ui::scroll_sized(
            look,
            container(rows).padding(ui::tokens::SP4),
            Length::Fill,
            Length::Fill,
        ),
    ]
    .height(Length::Fill)
    .into()
}
