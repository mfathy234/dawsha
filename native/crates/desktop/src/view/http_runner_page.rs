//! The collection runner: the page head, the run order, the run settings and the results, placed as
//! Dawsha 1 places them.

use crate::app::http::results::ResultMsg;
use crate::app::http::{runs::runner_scope, HttpMsg, HttpPage, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Choice, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};
use serde_json::Value;

/// Width of the settings column, before and after a run.
const SIDE: f32 = 320.0;
const LABEL: f32 = 96.0;
const SECRETS_NOTE: &str =
    "Secret values of 6 characters or more show as dots in results and exports.";

/// Draws the Runner page.
pub(super) fn runner_panel(state: &HttpState, look: &Look) -> Element<'static, Msg> {
    let Some((collection, folder)) = runner_scope(state) else {
        return ui::empty(
            look,
            "Nothing to run",
            "Make a collection and save requests into it, then run them in order here.",
            vec![ui::btn(look, Kind::Default, "Open collections")
                .on_press(Msg::Http(HttpMsg::Navigate(HttpPage::Collections)))
                .into()],
        );
    };
    // Requests inside folders run too, in the order the tree shows them.
    let order = if state.runner_order.is_empty() {
        dawsha_http::ordered_requests(collection, folder).unwrap_or_default()
    } else {
        state.runner_order.clone()
    };
    let head = head(state, look, collection, folder);
    let settings = settings(state, look, &order);
    let results = column![
        ui::line(look, Role::SectionTitle, Ink::Text, "Run results"),
        super::http_run_results::results(state, look),
    ]
    .spacing(ui::tokens::SP2);
    let list = column![
        ui::line(look, Role::SectionTitle, Ink::Text, "Run order"),
        run_order(state, look, collection, &order),
    ]
    .spacing(ui::tokens::SP2);
    let pane = |content: Element<'static, Msg>, width: Length| {
        container(ui::scroll_sized(
            look,
            container(content).padding(ui::tokens::SP4),
            Length::Fill,
            Length::Fill,
        ))
        .width(width)
    };
    // Before a run the order has the room; after it the results do.
    let (left, right) = if state.progress.is_some() {
        (
            pane(
                column![list, settings].spacing(ui::tokens::SP4).into(),
                Length::Fixed(SIDE),
            ),
            pane(results.into(), Length::Fill),
        )
    } else {
        (
            pane(list.into(), Length::Fill),
            pane(
                column![settings, results].spacing(ui::tokens::SP4).into(),
                Length::Fixed(SIDE),
            ),
        )
    };
    column![
        head,
        row![left, ui::card::seam_v(look), right].height(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}

fn head(
    state: &HttpState,
    look: &Look,
    collection: &Value,
    folder: Option<&str>,
) -> Element<'static, Msg> {
    let mut scopes = Vec::new();
    let all = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace["collections"].as_array());
    for item in all.into_iter().flatten() {
        let (id, name) = (
            item["id"].as_str().unwrap_or(""),
            ui::fit_text(item["name"].as_str().unwrap_or("Collection"), 28),
        );
        scopes.push(Choice::new(format!("{id}\n"), name.clone()));
        for (folder_id, inner) in item["folders"].as_object().into_iter().flatten() {
            let inner = ui::fit_text(inner["name"].as_str().unwrap_or("Folder"), 20);
            scopes.push(Choice::new(
                format!("{id}\n{folder_id}"),
                format!("{name} / {inner}"),
            ));
        }
    }
    let selected = format!(
        "{}\n{}",
        collection["id"].as_str().unwrap_or(""),
        folder.unwrap_or("")
    );
    let picker = ui::compact_picker(look, scopes, &selected, |value| {
        let (collection, folder) = value.split_once('\n').unwrap_or((&value, ""));
        Msg::Http(HttpMsg::RunnerScope(
            collection.to_owned(),
            (!folder.is_empty()).then(|| folder.to_owned()),
        ))
    });
    let name = collection["name"].as_str().unwrap_or("Collection");
    let inner = folder
        .and_then(|id| collection["folders"][id]["name"].as_str())
        .map_or_else(String::new, |folder| format!("/{folder}"));
    let environment = active_environment(state)
        .and_then(|environment| environment["name"].as_str())
        .map_or_else(String::new, |name| format!(" --env {name}"));
    let command = format!("dawsha http runner \"{name}{inner}\"{environment}");
    let line = row![
        ui::line(look, Role::SectionTitle, Ink::Text, "Runner"),
        picker,
        super::http_run_results::past_runs(state, look),
        container(http_kit::elided(
            look,
            Role::Secondary,
            Ink::Text3,
            None,
            command.clone()
        ))
        .width(Length::Fill),
        ui::icon_btn(
            look,
            ui::icons::COPY,
            "Copy runner command",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::CopyCode(command))),
        ),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    column![
        container(line).padding([ui::tokens::SP3, ui::tokens::SP4]),
        ui::card::seam(look),
    ]
    .into()
}

fn active_environment(state: &HttpState) -> Option<&Value> {
    let workspace = state.workspace.as_ref()?;
    let active = workspace["activeEnvironmentId"].as_str()?;
    workspace["environments"]
        .as_array()?
        .iter()
        .find(|item| item["id"].as_str() == Some(active))
}

fn run_order(
    state: &HttpState,
    look: &Look,
    collection: &Value,
    order: &[String],
) -> Element<'static, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    for (index, id) in order.iter().enumerate() {
        let Some(request) = collection["requests"].get(id) else {
            continue;
        };
        let name = request["name"].as_str().unwrap_or("Request").to_owned();
        let method = request["method"].as_str().unwrap_or("GET");
        let step = |up: bool| Msg::Http(HttpMsg::RunnerMoveRequest(id.clone(), up));
        let toggled = id.clone();
        rows = rows.push(
            row![
                ui::check(
                    look,
                    "",
                    !state.runner_skipped.iter().any(|skip| skip == id),
                    move |_| Msg::Http(HttpMsg::RunnerToggleRequest(toggled.clone())),
                ),
                container(http_kit::method_word(look, method)).width(Length::Fixed(36.0)),
                http_kit::elided(look, Role::Body, Ink::Text, None, name),
                ui::icon_btn(
                    look,
                    ui::icons::CHEVRON_UP,
                    "Move request up",
                    ui::IconSize::Sm,
                    false,
                    (index > 0).then(|| step(true)),
                ),
                ui::icon_btn(
                    look,
                    ui::icons::CHEVRON_DOWN,
                    "Move request down",
                    ui::IconSize::Sm,
                    false,
                    (index + 1 < order.len()).then(|| step(false)),
                ),
            ]
            .spacing(ui::tokens::SP1)
            .align_y(Vertical::Center),
        );
    }
    if order.is_empty() {
        rows = rows.push(ui::empty_line(
            look,
            "This collection has no requests to run.",
        ));
    }
    rows.into()
}

fn form_row<'a>(
    look: &Look,
    label: &'static str,
    control: impl Into<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    row![
        container(ui::line(look, Role::Label, Ink::Text2, label)).width(Length::Fixed(LABEL)),
        control.into(),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center)
    .into()
}

fn settings(state: &HttpState, look: &Look, order: &[String]) -> Element<'static, Msg> {
    let mut environments = vec![Choice::new("", "No environment")];
    let all = state
        .workspace
        .as_ref()
        .and_then(|workspace| workspace["environments"].as_array());
    for item in all.into_iter().flatten() {
        environments.push(Choice::new(
            item["id"].as_str().unwrap_or(""),
            ui::fit_text(item["name"].as_str().unwrap_or("Environment"), 24),
        ));
    }
    let chosen = active_environment(state)
        .and_then(|item| item["id"].as_str())
        .unwrap_or("");
    let environment = ui::compact_picker(look, environments, chosen, |id| {
        Msg::Http(HttpMsg::SetEnvironment((!id.is_empty()).then_some(id)))
    });
    let failure = ui::compact_picker(
        look,
        vec![
            Choice::new("continue", "Keep going"),
            Choice::new("stop", "Stop the run"),
        ],
        if state.runner_stop_on_failure {
            "stop"
        } else {
            "continue"
        },
        |value| Msg::Http(HttpMsg::RunnerStopOnFailure(value == "stop")),
    );
    let file = state
        .runner_data_file
        .as_deref()
        .and_then(|path| std::path::Path::new(path).file_name())
        .and_then(std::ffi::OsStr::to_str)
        .unwrap_or("Choose file…");
    let data = row![ui::btn(look, Kind::Default, ui::fit_text(file, 22))
        .size(Size::Sm)
        .on_press(Msg::Http(HttpMsg::PickRunnerData))]
    .push(state.runner_data_file.is_some().then(|| {
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Remove the data file",
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::RunnerDataPicked(Ok(None)))),
        )
    }))
    .spacing(ui::tokens::SP1)
    .align_y(Vertical::Center);
    let count = order
        .iter()
        .filter(|id| !state.runner_skipped.contains(id))
        .count();
    let run = if state.running {
        ui::btn(look, Kind::Ghost, "Stop the run").on_press(Msg::Http(HttpMsg::CancelRun))
    } else {
        ui::btn(
            look,
            Kind::Primary,
            format!("Run {count} request{}", if count == 1 { "" } else { "s" }),
        )
        .on_press(Msg::Http(HttpMsg::RunCollection))
    };
    column![
        ui::line(look, Role::SectionTitle, Ink::Text, "Run settings"),
        form_row(look, "Environment", environment),
        form_row(
            look,
            "Iterations",
            ui::field(
                look,
                "Iterations",
                state
                    .results
                    .iterations
                    .clone()
                    .unwrap_or_else(|| state.runner_iterations.unwrap_or(1).to_string())
            )
            .compact()
            .on_input(|value| Msg::Http(HttpMsg::RunnerIterations(value)))
            .on_submit(Msg::Http(HttpMsg::Results(ResultMsg::RunnerCommit))),
        ),
        form_row(
            look,
            "Delay (ms)",
            ui::field(
                look,
                "Delay (ms)",
                state
                    .results
                    .delay
                    .clone()
                    .unwrap_or_else(|| state.runner_delay_ms.to_string())
            )
            .compact()
            .on_input(|value| Msg::Http(HttpMsg::RunnerDelay(value)))
            .on_submit(Msg::Http(HttpMsg::Results(ResultMsg::RunnerCommit))),
        ),
        form_row(look, "Data file", data),
        form_row(look, "On failure", failure),
        row![
            ui::check(look, "Save responses", !state.runner_skip_responses, |on| {
                Msg::Http(HttpMsg::RunnerSaveResponses(on))
            },),
            ui::check(
                look,
                "Keep variable values",
                state.runner_keep_variables,
                |on| Msg::Http(HttpMsg::RunnerKeepVariables(on)),
            ),
        ]
        .spacing(ui::tokens::SP3)
        .wrap(),
        row![run, Space::new().width(Length::Fill)],
        ui::tc(look, Role::Caption, Ink::Text3, SECRETS_NOTE).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}
