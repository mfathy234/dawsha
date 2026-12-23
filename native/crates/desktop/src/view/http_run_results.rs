//! The runner's results and the list of past runs.

use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};
use serde_json::Value;

use super::http_response::{format_ms, status_hue};

fn when(at: &Value) -> String {
    at.as_i64()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map_or_else(String::new, |time| {
            time.with_timezone(&chrono::Local)
                .format("%-d %b %H:%M")
                .to_string()
        })
}

fn scope(run: &Value) -> String {
    let collection = run["collectionName"].as_str().unwrap_or("Collection");
    run["folderName"].as_str().map_or_else(
        || collection.to_owned(),
        |folder| format!("{collection} / {folder}"),
    )
}

/// The "Past runs" button and the menu of the kept runs.
pub(super) fn past_runs<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let open = state.menu == Some(HttpMenu::PastRuns);
    let popup = open.then(|| {
        let shown = state.viewing.as_ref().map(|run| &run["runId"]);
        let items = state
            .runs
            .iter()
            .filter_map(|run| {
                let id = run["runId"].as_str()?;
                Some(ui::menu_item(
                    look,
                    ui::Lead::None,
                    format!(
                        "{} · {}",
                        when(&run["at"]),
                        ui::dialog::shorten(&scope(run), 16)
                    ),
                    Some(format!(
                        "{} passed, {} failed",
                        run["progress"]["passed"].as_u64().unwrap_or(0),
                        run["progress"]["failed"].as_u64().unwrap_or(0)
                    )),
                    shown == Some(&run["runId"]),
                    Some(Msg::Http(HttpMsg::OpenRun(id.to_owned()))),
                ))
            })
            .collect();
        ui::menu(look, 380.0, items)
    });
    let anchor = ui::btn(look, Kind::Ghost, "Past runs")
        .size(Size::Sm)
        .on_press(Msg::Http(if open {
            HttpMsg::ToggleMenu(None)
        } else {
            HttpMsg::ListRuns
        }));
    ui::hung_menu(anchor, popup, Msg::Http(HttpMsg::ToggleMenu(None)))
}

fn stat<'a>(look: &Look, value: String, label: &'static str, ink: Ink) -> Element<'a, Msg> {
    column![
        ui::line(look, Role::SectionTitle, ink, value),
        ui::line(look, Role::Caption, Ink::Text3, label),
    ]
    .into()
}

/// Totals, progress and one row per finished request.
pub(super) fn results<'a>(state: &HttpState, look: &Look) -> Element<'a, Msg> {
    let Some(progress) = &state.progress else {
        return ui::empty_line(look, "Results appear here after a run.");
    };
    let mut lines = column![].spacing(ui::tokens::SP2);
    if let Some(run) = &state.viewing {
        let mut parts = vec![format!(
            "Past run from {}: {}",
            when(&run["at"]),
            scope(run)
        )];
        if let Some(environment) = run["environmentName"].as_str() {
            parts.push(environment.to_owned());
        }
        let count = run["iterations"].as_u64().unwrap_or(1);
        parts.push(format!(
            "{count} iteration{}",
            if count == 1 { "" } else { "s" }
        ));
        lines = lines.push(
            row![
                ui::tc(look, Role::Secondary, Ink::Text2, parts.join(", ")),
                Space::new().width(Length::Fill),
                ui::btn(look, Kind::Ghost, "Close")
                    .size(Size::Sm)
                    .on_press(Msg::Http(HttpMsg::CloseRun)),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center),
        );
    }
    let times: Vec<f64> = progress
        .steps
        .iter()
        .filter_map(|step| step.total_ms)
        .collect();
    let total: f64 = times.iter().sum();
    let time = |value: f64| {
        if times.is_empty() {
            "—".to_owned()
        } else {
            format_ms(value)
        }
    };
    let average = total / times.len().max(1) as f64;
    lines = lines.push(
        row![
            stat(look, progress.completed.to_string(), "requests", Ink::Text),
            stat(look, progress.passed.to_string(), "tests passed", Ink::Done),
            stat(
                look,
                progress.failed.to_string(),
                "failed",
                if progress.failed > 0 {
                    Ink::Danger
                } else {
                    Ink::Text
                }
            ),
            stat(look, time(total), "total", Ink::Text),
            stat(look, time(average), "average", Ink::Text),
        ]
        .spacing(ui::tokens::SP4),
    );
    let again = (progress.done && state.viewing.is_none() && !state.running).then(|| {
        ui::btn(look, Kind::Default, "Run again")
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::RunCollection))
    });
    lines = lines.push(
        row![ui::btn(look, Kind::Default, "Export results")
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::ExportRun))]
        .push(again)
        .spacing(ui::tokens::SP2),
    );
    let share = if progress.total == 0 {
        0.0
    } else {
        progress.completed as f64 / progress.total as f64
    };
    lines = lines.push(http_kit::span_bar(
        look,
        0,
        http_kit::parts_of_thousand(share),
    ));
    if progress.completed > progress.steps.len() {
        lines = lines.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!(
                "Showing the first {} of {} requests. The totals above count them all.",
                progress.steps.len(),
                progress.completed
            ),
        ));
    }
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
        let ok = step
            .tests
            .iter()
            .filter(|test| test["passed"].as_bool() == Some(true))
            .count();
        let tests = (step.error.is_none()).then(|| {
            ui::line(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("{ok}/{} tests", step.tests.len()),
            )
        });
        let mut line = column![row![
            container(http_kit::method_word(look, &step.method)).width(Length::Fixed(36.0)),
            http_kit::elided(look, Role::Body, Ink::Text, None, step.name.clone()),
            http_kit::hued(
                look,
                status.map_or(http_kit::Hue::Red, status_hue),
                status.map_or_else(|| "err".to_owned(), |code| code.to_string()),
            ),
            ui::line(
                look,
                Role::MonoSm,
                Ink::Text3,
                step.total_ms.map_or_else(|| "—".to_owned(), format_ms)
            ),
        ]
        .push(tests)
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center)];
        if let Some(error) = &step.error {
            line = line.push(ui::t(look, Role::Caption, error.clone()));
        }
        lines = lines.push(line);
    }
    lines.into()
}
