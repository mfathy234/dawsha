//! Draws collection runner settings, results and mock server calls.

use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row, Space};
use iced::{Element, Length};
use serde_json::Value;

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
    let order = if state.runner_order.is_empty() {
        collection
            .get("order")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_else(|| {
                requests
                    .into_iter()
                    .flat_map(|items| items.keys().cloned())
                    .collect()
            })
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
                    format!("{method}  {name}"),
                    !state.runner_skipped.iter().any(|skip| skip == id),
                    {
                        let id = id.clone();
                        move |_| Msg::Http(HttpMsg::RunnerToggleRequest(id.clone()))
                    },
                ),
                Space::new().width(Length::Fill),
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
            .align_y(iced::Alignment::Center)
            .wrap(),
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
            ui::tc(look, Role::Label, Ink::Text, "Data file"),
            Space::new().width(Length::Fill),
            ui::btn(look, Kind::Default, data_label.to_owned())
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::PickRunnerData)),
            if state.runner_data_file.is_some() {
                ui::icon_btn(
                    look,
                    ui::icons::CLOSE_SMALL,
                    "Remove data file",
                    ui::IconSize::Sm,
                    false,
                    Some(Msg::Http(HttpMsg::RunnerDataPicked(Ok(None)))),
                )
            } else {
                ui::empty_line(look, "")
            }
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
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
    let results = state.progress.as_ref().map_or_else(
        || ui::empty_line(look, "Results appear here after a run."),
        |progress| {
            let mut lines = column![ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                format!("{} of {} requests", progress.completed, progress.total)
            )]
            .spacing(ui::tokens::SP1);
            for step in &progress.steps {
                lines = lines.push(ui::list_row(
                    look,
                    format!(
                        "{}  {}  {}  {}",
                        step.method,
                        step.name,
                        step.status
                            .map_or_else(|| "err".to_owned(), |status| status.to_string()),
                        step.error.as_deref().unwrap_or("")
                    ),
                ));
            }
            lines.into()
        },
    );
    let results = ui::section(look, "Run results", None, results);
    row![
        run_order,
        ui::card::seam_v(look),
        column![settings, results].spacing(ui::tokens::SP4),
    ]
    .spacing(ui::tokens::SP4)
    .wrap()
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
    let control: Option<Element<'static, Msg>> = if let Some(server) = &state.mock_server {
        Some(
            row![
                ui::chip(look, ui::Tone::Done, format!("127.0.0.1:{}", server.port)),
                ui::btn(look, Kind::Default, "Stop mock server")
                    .on_press(Msg::Http(HttpMsg::StopMock)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap()
            .into(),
        )
    } else if can_start {
        Some(
            row![ui::btn(look, Kind::Default, "Start mock server")
                .on_press(Msg::Http(HttpMsg::StartMock))]
            .wrap()
            .into(),
        )
    } else {
        None
    };
    let mut rows = column![].spacing(ui::tokens::SP2);
    if let Some(control) = control {
        rows = rows.push(control);
    }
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
    if hits.is_empty() {
        rows = rows.push(ui::empty_line(
            look,
            if state.mock_server.is_some() {
                "Waiting for the first call."
            } else if can_start {
                "Start the server to see calls."
            } else {
                "Select a collection to start its mock server."
            },
        ));
    } else {
        for hit in hits.into_iter().take(20) {
            rows = rows.push(ui::list_row(
                look,
                format!(
                    "{}  {}  {}  {}",
                    hit.method,
                    hit.path,
                    hit.status,
                    hit.example_name
                        .unwrap_or_else(|| "no example matches".to_owned())
                ),
            ));
        }
    }
    ui::section(look, "Mock server", None, rows)
}
