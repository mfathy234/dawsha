//! The log pane: what is followed, the filters, and the lines.

use super::services::{act, note, view_act};
use crate::app::services_view_ui::{
    agent_sessions, attached, can_pause, container_name, followed_port,
};
use crate::app::{App, Msg, LAUNCHERS};
use crate::services_ui::{Msg as ServicesMsg, Page};
use crate::services_view::{ViewMsg, LOG_SCROLL};
use crate::ui::{self, icons, Choice, Ink, Kind, Look, Role, Size};
use dawsha_services::agent_handoff::row_can_ask;
use dawsha_services::service_logs::LogRow;
use iced::alignment::Vertical;
use iced::widget::{column, container, mouse_area, responsive, row, stack, text, Column, Space};
use iced::{Element, Length};

const LEVEL_WIDTH: f32 = 160.0;
const RUN_WIDTH: f32 = 210.0;
const LINE_LEVEL: f32 = 58.0;
const LINE_NAME: f32 = 155.0;

/// The whole pane, with its own seam above it.
pub(super) fn logs<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let tools = responsive(move |size| tools(app, look, size.width)).height(Length::Shrink);
    let bar = ui::card::region(
        look.p.chrome,
        column![
            head(app, look),
            container(tools).padding(iced::Padding {
                top: 2.0,
                right: ui::tokens::SP4,
                bottom: 9.0,
                left: ui::tokens::SP4,
            })
        ],
    )
    .width(Length::Fill);
    column![ui::seam(&look), bar, ui::seam(&look), lines(app, look)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The feed's name, what it is, and the actions on it.
fn head<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let port = followed_port(app);
    let container_followed = container_name(app);
    let attached_here = port.is_some_and(|port| attached(app, port));
    let (label, detail) = match (container_followed, port) {
        (Some(name), _) => (name.to_string(), "Docker · Latest 250 lines".to_string()),
        (None, Some(port)) => {
            let detail = if attached_here {
                app.services
                    .service_log
                    .as_ref()
                    .map(|log| log.name.clone())
                    .unwrap_or_default()
            } else if let Some(run) = &port.run {
                run.name.clone()
            } else if port.tab_id.is_some() {
                "Terminal output".to_string()
            } else if app
                .services
                .live_requests
                .as_ref()
                .is_some_and(|(_, data)| data.active)
            {
                "Live HTTP · ASP.NET".to_string()
            } else {
                "External process".to_string()
            };
            (format!("{} :{}", port.name, port.port), detail)
        }
        (None, None) => ("Project output".to_string(), String::new()),
    };
    let ghost = |label: &'static str, icon, message| {
        ui::btn(&look, Kind::Ghost, label)
            .size(Size::Sm)
            .icon(icon)
            .on_press(message)
    };
    let divider = container(ui::seam_v(&look)).height(18);
    let mut line = row![
        ui::icon_ink(&look, icons::READING, ui::tokens::ICON_MD, Ink::Text2),
        ui::t(&look, Role::CardTitle, "Logs"),
        divider,
        ui::tc(
            &look,
            Role::Body,
            Ink::Accent,
            ui::fit_width(&label, 260.0, Role::Body, None)
        ),
        container(ui::fit_line(&look, Role::Secondary, Ink::Text2, detail)).width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Vertical::Center);
    if port.is_some() || container_followed.is_some() {
        line = line.push(ghost(
            "Project output",
            icons::HISTORY,
            view_act(ViewMsg::ProjectOutput),
        ));
    }
    if can_pause(app) {
        let (label, icon) = if app.services.view.paused {
            ("Resume", icons::PLAY)
        } else {
            ("Pause", icons::PAUSE)
        };
        line = line.push(ghost(label, icon, view_act(ViewMsg::PauseFeed)));
    }
    if let Some(port) = port {
        line = line.push(ghost(
            if attached_here {
                "Change file"
            } else {
                "Attach log file"
            },
            icons::FOLDER,
            act(ServicesMsg::ChooseServiceLog {
                pid: port.pid,
                port: port.port,
            }),
        ));
        if attached_here {
            line = line.push(
                ui::btn(&look, Kind::Ghost, "Detach")
                    .size(Size::Sm)
                    .on_press(act(ServicesMsg::ReleaseServiceLog)),
            );
        }
    }
    container(line)
        .height(Length::Fixed(42.0))
        .padding([0.0, ui::tokens::SP4])
        .align_y(Vertical::Center)
        .into()
}

fn tools<'a>(app: &'a App, look: Look, width: f32) -> Element<'a, Msg> {
    let state = &app.services;
    let search = ui::field(&look, "Search logs", &state.log_query)
        .search()
        .compact()
        .on_input(|value| act(ServicesMsg::LogQuery(value)));
    let levels = [
        ("", "All levels"),
        ("info", "Info"),
        ("warn", "Warnings"),
        ("error", "Errors"),
    ];
    let level = ui::select_field(
        &look,
        levels
            .iter()
            .map(|(value, label)| Choice::new(*value, *label))
            .collect(),
        &state.log_level,
        LEVEL_WIDTH,
        |value| act(ServicesMsg::LogLevel(value)),
    );
    let mut rest = row![level]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
    let custom = state.container_id.is_some()
        || followed_port(app).is_some_and(|port| port.run.is_none() || attached(app, port));
    if !custom && state.page != Page::Containers {
        rest = rest.push(run_picker(app, look));
    }
    rest = rest
        .push(
            ui::btn(&look, Kind::Default, "Clear filters")
                .size(Size::Sm)
                .on_press(view_act(ViewMsg::ClearFilters)),
        )
        .push(ask_button(app, look));
    // Search gives way first, down to the released app's minimum; then it takes a line of its own.
    if width < LEVEL_WIDTH + RUN_WIDTH + 111.0 + 118.0 + 140.0 + 4.0 * ui::tokens::SP2 {
        return column![search, rest].spacing(ui::tokens::SP2).into();
    }
    row![container(search).max_width(440).width(Length::Fill), rest]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center)
        .into()
}

fn run_picker<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let folder = app
        .services
        .discovered
        .as_ref()
        .map_or("", |found| found.folder.as_str());
    let mut choices = vec![Choice::new("", "All project runs")];
    choices.extend(
        app.services
            .runs
            .iter()
            .filter(|run| run.folder == folder)
            .map(|run| {
                let at = i64::try_from(run.started_at)
                    .ok()
                    .and_then(chrono::DateTime::from_timestamp_millis)
                    .map_or_else(String::new, |at| {
                        at.with_timezone(&chrono::Local)
                            .format("%H:%M:%S")
                            .to_string()
                    });
                let name = ui::fit_width(&run.name, 90.0, Role::Body, None);
                Choice::new(run.id.clone(), format!("{name} · {at}"))
            }),
    );
    let selected = followed_port(app)
        .and_then(|port| port.run.as_ref())
        .map_or(app.services.view.run_filter.as_str(), |run| run.id.as_str());
    ui::select_field(&look, choices, selected, RUN_WIDTH, |value| {
        view_act(ViewMsg::RunFilter(value))
    })
}

fn ask_button<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let ready = !app.services.view.rows.is_empty();
    let button = ui::tip_on(
        &look,
        ui::btn(&look, Kind::Default, "Send to agent")
            .size(Size::Sm)
            .on_press_maybe(ready.then(|| view_act(ViewMsg::AskAgent(None)))),
        "Add the errors and warnings shown here to a session prompt".to_owned(),
    );
    let menu = app.services.view.agent_menu.map(|_| {
        let open = agent_sessions(app);
        let mut items = vec![ui::menu_group(
            &look,
            if open.is_empty() {
                "No session is open"
            } else {
                "Send to session"
            },
        )];
        for index in open {
            items.push(ui::menu_item(
                &look,
                ui::Lead::None,
                app.panes[index].name.clone(),
                None,
                false,
                Some(view_act(ViewMsg::AskSession(index))),
            ));
        }
        items.push(ui::menu_separator(&look));
        for (index, (kind, _, _)) in LAUNCHERS.iter().enumerate() {
            if kind.agent().is_some() {
                items.push(ui::menu_item(
                    &look,
                    ui::Lead::None,
                    format!("New {} session", kind.label()),
                    None,
                    false,
                    Some(view_act(ViewMsg::AskNew(index))),
                ));
            }
        }
        ui::menu(&look, 240.0, items)
    });
    ui::popover::anchored(button, menu, view_act(ViewMsg::CloseAgentMenu))
}

fn lines<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let view = &app.services.view;
    let body: Element<'a, Msg> = if view.rows.is_empty() {
        let words = if view.empty.is_empty() {
            "Select a service or start a project command to see its output here."
        } else {
            view.empty.as_str()
        };
        note(&look, words)
    } else {
        let list = view
            .rows
            .iter()
            .enumerate()
            .fold(Column::new(), |list, (index, row)| {
                list.push(line(look, index, row, view.hover == Some(index)))
            });
        container(list).padding(ui::tokens::SP2).into()
    };
    let scroll =
        ui::layout::scroll_listed(&look, iced::widget::Id::new(LOG_SCROLL), body, |viewport| {
            let left = viewport.content_bounds().height
                - viewport.bounds().height
                - viewport.absolute_offset().y;
            view_act(ViewMsg::LogScrolled(left < 30.0))
        });
    ui::card::region(look.p.well, scroll)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn line<'a>(look: Look, index: usize, row_data: &'a LogRow, hovered: bool) -> Element<'a, Msg> {
    let error = row_data.level == "error";
    let level_ink = match row_data.level.as_str() {
        "error" => Ink::Danger,
        "warn" => Ink::Needs,
        _ => Ink::Accent,
    };
    let message_ink = if error { Ink::Danger } else { Ink::Text };
    let content = row![
        ui::tc(
            &look,
            Role::MonoSm,
            level_ink,
            row_data.level.to_uppercase()
        )
        .width(Length::Fixed(LINE_LEVEL)),
        container(ui::fit_line(
            &look,
            Role::MonoSm,
            Ink::Working,
            row_data.name.clone()
        ))
        .width(Length::Fixed(LINE_NAME)),
        ui::tc(&look, Role::MonoSm, message_ink, row_data.message.as_str())
            .wrapping(text::Wrapping::WordOrGlyph)
            .width(Length::Fill),
    ]
    .spacing(10);
    let band = ui::line_band(&look, content, error);
    let shown: Element<'a, Msg> = if hovered && row_can_ask(row_data) {
        let ask = ui::btn(&look, Kind::Default, "Ask agent")
            .size(Size::Xs)
            .on_press(view_act(ViewMsg::AskAgent(Some(index))));
        stack![
            band,
            row![Space::new().width(Length::Fill), ask]
                .width(Length::Fill)
                .padding([0.0, ui::tokens::SP2])
        ]
        .into()
    } else {
        band
    };
    mouse_area(shown)
        .on_enter(view_act(ViewMsg::HoverRow(Some(index))))
        .on_exit(view_act(ViewMsg::HoverRow(None)))
        .into()
}
