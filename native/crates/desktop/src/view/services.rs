//! The Services page header, tabs, overview and confirmation dialog, built with the design system.

use super::services_lists::{deps_section, note, ports_section, section, service_section};
use super::services_local::local_section;
use super::services_pages::{containers_page, environments_page, performance_page};
use crate::app::Msg;
use crate::recent;
use crate::services_ui::{self as service, Ask, Msg as ServicesMsg, Page, ServicesState, PAGES};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role, SegStyle, Tone};
use dawsha_services::run_commands::RunCommand;
use dawsha_services::run_processes::RunSnapshot;
use iced::widget::{column, row, stack, Column, Space};
use iced::{Element, Length};

fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// The Services layout's page, with the confirmation layered over its content when needed.
pub(super) fn services_view(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let content = column![
        header(state, &look),
        notice(state, &look),
        page_tabs(state, &look),
        page_body(state, p)
    ]
    .spacing(ui::tokens::SP5);
    let mut layers = stack![ui::page(&look, content)];
    if let Some(ask) = &state.ask {
        layers = layers.push(ask_dialog(ask, &look));
    }
    layers.into()
}

fn page_tabs(state: &ServicesState, look: &Look) -> Element<'static, Msg> {
    ui::segmented(
        look,
        SegStyle::Quiet,
        false,
        PAGES
            .iter()
            .map(|(page, label)| {
                ui::segment(*label, state.page == *page, act(ServicesMsg::Page(*page)))
            })
            .collect(),
    )
}

fn page_body(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    match state.page {
        Page::Overview => column![
            section(
                "Run commands",
                column![
                    row![ui::btn(&Look::new(p), Kind::Default, "Choose config")
                        .on_press(act(ServicesMsg::ChooseConfig))]
                    .wrap(),
                    commands_body(state, p),
                ]
                .spacing(ui::tokens::SP2),
                p,
            ),
            local_section(state, p),
            service_section(state, p),
            section("Logs", logs_body(state, p), p),
            ports_section(state, p),
            deps_section(state, p),
        ]
        .spacing(ui::tokens::SP6)
        .into(),
        Page::Containers => section("Containers", containers_page(state, p), p),
        Page::Environments => section("Environment keys", environments_page(state, p), p),
        Page::Performance => section("Performance", performance_page(state, p), p),
    }
}

fn header(state: &ServicesState, look: &Look) -> Element<'static, Msg> {
    let folder = state
        .folder
        .as_deref()
        .map_or("No folder".to_string(), recent::label);
    ui::page_header(
        look,
        "Services",
        Some(folder),
        vec![ui::btn(look, Kind::Default, "Refresh")
            .on_press(act(ServicesMsg::Refresh))
            .into()],
    )
}

fn notice(state: &ServicesState, look: &Look) -> Element<'static, Msg> {
    state.notice.as_ref().map_or_else(
        || Space::new().height(Length::Fixed(0.0)).into(),
        |(message, failed)| {
            ui::tc(
                look,
                Role::Secondary,
                if *failed { Ink::Danger } else { Ink::Text2 },
                message.clone(),
            )
            .into()
        },
    )
}

fn commands_body(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let Some(found) = state.discovered.as_ref() else {
        return match &state.error {
            Some(error) => note(error.clone(), p),
            None if state.discovering => note("Looking for run commands…", p),
            None => note(service::NO_COMMANDS, p),
        };
    };
    if found.commands.is_empty() {
        return found
            .warnings
            .iter()
            .fold(note(service::NO_COMMANDS, p), |body, warning| {
                body.push(ui::t(&Look::new(p), Role::Caption, warning.clone()))
            });
    }
    found
        .commands
        .iter()
        .fold(Column::new().spacing(ui::tokens::SP2), |list, command| {
            list.push(command_row(state, &found.folder, command, &state.runs, p))
        })
}

fn command_row<'a>(
    state: &ServicesState,
    folder: &str,
    command: &'a RunCommand,
    runs: &[RunSnapshot],
    p: Palette,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let selected = state.selected.as_deref() == Some(command.id.as_str());
    let latest = service::latest_run(runs, folder, &command.id);
    let active = service::latest_active_run(runs, folder, &command.id);
    let status = latest.map_or("not running", |run| service::status_word(run.status));
    let busy = state.busy;
    let row = ui::list_row(&look, command.name.clone())
        .secondary(command.display.clone())
        .selected(selected)
        .on_press(act(ServicesMsg::Select(command.id.clone())))
        .trailing(ui::chip(
            &look,
            command_tone(latest.map(|run| run.status)),
            status,
        ))
        .trailing(action(
            ui::icons::PLAY,
            "Start",
            (!busy && active.is_none()).then(|| act(ServicesMsg::Start(command.id.clone()))),
            &look,
        ))
        .trailing(action(
            ui::icons::REPLAY,
            "Restart",
            (!busy && latest.is_some()).then(|| act(ServicesMsg::Restart(command.id.clone()))),
            &look,
        ))
        .trailing(action(
            ui::icons::CLOSE,
            "Stop",
            (!busy)
                .then(|| active.map(|run| act(ServicesMsg::Stop(run.id.clone()))))
                .flatten(),
            &look,
        ));
    row.into()
}

fn command_tone(status: Option<dawsha_services::run_processes::RunStatus>) -> Tone {
    match status {
        Some(dawsha_services::run_processes::RunStatus::Running) => Tone::Done,
        Some(dawsha_services::run_processes::RunStatus::Failed)
        | Some(dawsha_services::run_processes::RunStatus::Exited) => Tone::Error,
        Some(dawsha_services::run_processes::RunStatus::Stopping)
        | Some(dawsha_services::run_processes::RunStatus::Stopped)
        | None => Tone::Muted,
    }
}

fn action(
    icon: ui::icons::Icon,
    label: &'static str,
    message: Option<Msg>,
    look: &Look,
) -> Element<'static, Msg> {
    ui::icon_btn(look, icon, label, IconSize::Sm, false, message)
}

fn logs_body(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if let Some(log) = &state.service_log {
        let mut feed = column![
            row![
                ui::tc(
                    &look,
                    Role::CardTitle,
                    Ink::Text,
                    format!("{} Â· :{}", log.name, log.port),
                ),
                Space::new().width(Length::Fill),
                ui::btn(&look, Kind::Default, "Release log")
                    .on_press(act(ServicesMsg::ReleaseServiceLog)),
            ]
            .align_y(iced::Alignment::Center)
            .spacing(ui::tokens::SP2)
            .wrap(),
            ui::tc(&look, Role::MonoSm, Ink::Text2, log.output.clone()),
        ]
        .spacing(ui::tokens::SP2);
        if let Some(error) = &log.error {
            feed = feed.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
        }
        body = body.push(ui::card(&look, feed));
    }
    let search = ui::field(&look, "Search logs", &state.log_query)
        .search()
        .compact()
        .on_input(|value| act(ServicesMsg::LogQuery(value)));
    let levels = ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        [
            ("All levels", ""),
            ("Info", "info"),
            ("Warnings", "warn"),
            ("Errors", "error"),
        ]
        .into_iter()
        .map(|(label, value)| {
            ui::segment(
                label,
                state.log_level == value,
                act(ServicesMsg::LogLevel(value.to_string())),
            )
        })
        .collect(),
    );
    let selected = service::latest_run(
        &state.runs,
        state.discovered.as_ref().map_or("", |f| f.folder.as_str()),
        state.selected.as_deref().unwrap_or(""),
    )
    .map(|run| run.id.clone());
    let rows = service::log_rows(
        &state.runs,
        selected.as_deref(),
        &state.log_query,
        &state.log_level,
    );
    let lines = if rows.is_empty() {
        let message = if !state.log_query.is_empty() || !state.log_level.is_empty() {
            "No output matches these filters."
        } else if state.selected.is_some() {
            "Waiting for log output…"
        } else {
            "Select a service or start a project command to see its output here."
        };
        note(message, p)
    } else {
        rows.into_iter()
            .fold(Column::new().spacing(ui::tokens::SP1), |list, line| {
                list.push(
                    row![
                        ui::t(&look, Role::Caption, line.level).width(Length::Fixed(48.0)),
                        ui::t(&look, Role::MonoSm, line.name).width(Length::Fixed(120.0)),
                        ui::t(&look, Role::Secondary, line.message)
                    ]
                    .spacing(ui::tokens::SP2),
                )
            })
    };
    body.push(search)
        .push(levels)
        .push(ui::card(&look, ui::scroll(&look, lines)))
}

/// The confirmation dialog for freeing a port, removing a command, or updating packages.
pub(super) fn ask_dialog<'a>(ask: &Ask, look: &Look) -> Element<'a, Msg> {
    let (title, body, confirm, destructive) = match ask {
        Ask::StopPort {
            title,
            body,
            confirm,
            ..
        }
        | Ask::RemoveLocal {
            title,
            body,
            confirm,
            ..
        } => (title.clone(), body.clone(), confirm.clone(), true),
        Ask::UpdatePackages {
            title,
            body,
            confirm,
            ..
        } => (title.clone(), body.clone(), confirm.clone(), false),
    };
    let confirm_kind = if destructive {
        Kind::Danger
    } else {
        Kind::Primary
    };
    let content = ui::dialog_frame(
        look,
        title,
        ui::t(look, Role::Body, body).into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(act(ServicesMsg::Cancel))
                .into(),
            ui::btn(look, confirm_kind, confirm)
                .on_press(act(ServicesMsg::Confirm))
                .into(),
        ],
    );
    ui::modal(
        look,
        Space::new().width(Length::Fill).height(Length::Fill),
        content,
        act(ServicesMsg::Cancel),
    )
}
