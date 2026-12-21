//! The Services layout: its tabs, and the Overview page with the folder's run commands (Start, Stop, Restart and local commands), the
//! selected service, its log, the dev ports and the outdated packages. Its rules are in `services_ui` and `services_pages`; its lists
//! are in `services_lists`, the other pages in `services_pages` and `services_local`.

use super::dialogs::modal;
use super::services_lists::{deps_section, note, ports_section, section, service_section};
use super::services_local::local_section;
use super::services_pages::{containers_page, environments_page, performance_page};
use super::widgets::{bold, control, danger, primary, row_style, segment};
use crate::app::Msg;
use crate::recent;
use crate::services_ui::{self as ui, Ask, Msg as ServicesMsg, Page, ServicesState, PAGES};
use crate::theme::Palette;
use dawsha_services::run_commands::RunCommand;
use dawsha_services::run_processes::RunSnapshot;
use iced::widget::{
    button, column, container, row, scrollable, stack, text, text_input, Column, Space,
};
use iced::{Background, Element, Length, Padding};

/// The level filters the log view offers, with their labels.
const LEVELS: [(&str, &str); 4] = [
    ("", "All levels"),
    ("info", "Info"),
    ("warn", "Warnings"),
    ("error", "Errors"),
];
/// The height of the log view in pixels.
const LOG_HEIGHT: f32 = 220.0;

fn act(message: ServicesMsg) -> Msg {
    Msg::Services(message)
}

/// The Services layout's page, with the confirmation on top when one waits.
pub(super) fn services_view(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let page = column![
        header(state, p),
        page_tabs(state, p),
        notice(state, p),
        page_body(state, p),
    ]
    .spacing(18);
    let content = container(scrollable(page).height(Length::Fill))
        .padding(Padding::from([14.0, 18.0]))
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![content];
    if let Some(ask) = &state.ask {
        layers = layers.push(ask_dialog(ask, p));
    }
    layers.into()
}

/// The tabs that switch the page: Overview, Containers, Environments and Performance.
fn page_tabs(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    PAGES
        .iter()
        .fold(row![].spacing(4), |bar, (page, label)| {
            bar.push(segment(
                label,
                state.page == *page,
                act(ServicesMsg::Page(*page)),
                p,
            ))
        })
        .into()
}

/// The page on screen. Overview holds the run commands, the selected service, the logs, the ports and the packages.
fn page_body(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    match state.page {
        Page::Overview => column![
            section("Run commands", commands_body(state, p), p),
            local_section(state, p),
            service_section(state, p),
            section("Logs", logs_body(state, p), p),
            ports_section(state, p),
            deps_section(state, p),
        ]
        .spacing(18)
        .into(),
        Page::Containers => section("Containers", containers_page(state, p), p),
        Page::Environments => section("Environment keys", environments_page(state, p), p),
        Page::Performance => section("Performance", performance_page(state, p), p),
    }
}

fn header(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    let folder = state
        .folder
        .as_deref()
        .map_or("No folder".to_string(), recent::label);
    row![
        text("Services").size(16).font(bold()).color(p.text),
        text(folder).size(12).color(p.text3).width(Length::Fill),
        button(text("Refresh").size(12))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(act(ServicesMsg::Refresh)),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .into()
}

fn notice(state: &ServicesState, p: Palette) -> Element<'_, Msg> {
    match &state.notice {
        Some((message, failed)) => text(message.clone())
            .size(12)
            .color(if *failed { p.err } else { p.text2 })
            .into(),
        None => Space::new().height(Length::Fixed(0.0)).into(),
    }
}

fn commands_body(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let Some(found) = state.discovered.as_ref() else {
        return match &state.error {
            Some(error) => note(error.clone(), p),
            None if state.discovering => note("Looking for run commands…", p),
            None => note(ui::NO_COMMANDS, p),
        };
    };
    if found.commands.is_empty() {
        return found
            .warnings
            .iter()
            .fold(note(ui::NO_COMMANDS, p), |body, warning| {
                body.push(text(warning.clone()).size(11).color(p.text3))
            });
    }
    found.commands.iter().fold(Column::new(), |list, command| {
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
    let selected = state.selected.as_deref() == Some(command.id.as_str());
    let latest = ui::latest_run(runs, folder, &command.id);
    let active = ui::latest_active_run(runs, folder, &command.id);
    let status = latest.map_or("not running", |run| ui::status_word(run.status));
    let busy = state.busy;
    let select = button(
        column![
            text(command.name.clone())
                .size(13)
                .font(bold())
                .color(p.text),
            text(command.display.clone()).size(11).color(p.text3),
        ]
        .spacing(2),
    )
    .padding(Padding::from([6.0, 10.0]))
    .width(Length::Fill)
    .style(move |_, status| row_style(p, status, selected))
    .on_press(act(ServicesMsg::Select(command.id.clone())));
    let start = (!busy && active.is_none()).then(|| act(ServicesMsg::Start(command.id.clone())));
    let restart =
        (!busy && latest.is_some()).then(|| act(ServicesMsg::Restart(command.id.clone())));
    let stop = (!busy)
        .then(|| active.map(|run| act(ServicesMsg::Stop(run.id.clone()))))
        .flatten();
    let action_row = row![
        text(status)
            .size(12)
            .color(p.text2)
            .width(Length::Fixed(90.0)),
        action("Start", start, p),
        action("Restart", restart, p),
        action("Stop", stop, p),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    row![
        select.width(Length::FillPortion(3)),
        container(action_row).width(Length::FillPortion(2))
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .into()
}

fn action<'a>(label: &'a str, message: Option<Msg>, p: Palette) -> Element<'a, Msg> {
    button(text(label).size(12))
        .padding(Padding::from([3.0, 9.0]))
        .style(move |_, status| control(p, status, false))
        .on_press_maybe(message)
        .into()
}

fn logs_body(state: &ServicesState, p: Palette) -> Column<'_, Msg> {
    let search = text_input("Search logs", &state.log_query)
        .on_input(|value| act(ServicesMsg::LogQuery(value)))
        .size(12)
        .padding(Padding::from([5.0, 8.0]));
    let levels = LEVELS
        .iter()
        .fold(row![].spacing(4), |bar, (value, label)| {
            bar.push(segment(
                label,
                state.log_level == *value,
                act(ServicesMsg::LogLevel(value.to_string())),
                p,
            ))
        });
    let selected = ui::latest_run(
        &state.runs,
        state.discovered.as_ref().map_or("", |f| f.folder.as_str()),
        state.selected.as_deref().unwrap_or(""),
    )
    .map(|run| run.id.clone());
    let rows = ui::log_rows(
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
            .fold(Column::new().spacing(2), |list, line| {
                list.push(
                    row![
                        text(line.level)
                            .size(11)
                            .color(p.text3)
                            .width(Length::Fixed(48.0)),
                        text(line.name)
                            .size(11)
                            .color(p.text2)
                            .width(Length::Fixed(120.0)),
                        text(line.message).size(12).color(p.text),
                    ]
                    .spacing(8),
                )
            })
    };
    let log = container(scrollable(lines).height(Length::Fixed(LOG_HEIGHT)))
        .padding(Padding::from([6.0, 8.0]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.well)),
            ..container::Style::default()
        });
    column![
        row![search, levels]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        log
    ]
    .spacing(6)
}

/// The confirmation for freeing a port or updating packages: its words, and the button that does it.
pub(super) fn ask_dialog<'a>(ask: &Ask, p: Palette) -> Element<'a, Msg> {
    let (title, body, confirm, is_stop) = match ask {
        Ask::StopPort {
            title,
            body,
            confirm,
            ..
        } => (title.clone(), body.clone(), confirm.clone(), true),
        Ask::RemoveLocal {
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
    let confirm_style = move |_: &iced::Theme, status: button::Status| {
        if is_stop {
            danger(p, status)
        } else {
            primary(p, status)
        }
    };
    let card = column![
        text(title).size(16).font(bold()).color(p.text),
        text(body).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(act(ServicesMsg::Cancel)),
            button(text(confirm).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(confirm_style)
                .on_press(act(ServicesMsg::Confirm)),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(420.0));
    modal(card, p)
}
