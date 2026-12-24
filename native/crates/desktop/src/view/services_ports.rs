//! Every listening port: the taken ones first, then Dawsha's own and the rest.

use super::services::{act, note, view_act};
use super::services_table::{cell, filled, owner};
use crate::app::services_view_ui::address;
use crate::app::{App, Msg};
use crate::services_ui::{self as service, Msg as ServicesMsg};
use crate::services_view::ViewMsg;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use dawsha_services::dev_port_actions::{can_offer_stop, format_uptime, visible_ports};
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::dev_ports::DevPort;
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Row};
use iced::{Element, Length};

/// Every listening port with its actions, taken ports first.
pub(super) fn ports<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let state = &app.services;
    let Some(snapshot) = &state.ports else {
        let mut body = column![];
        match &state.ports_error {
            Some(error) => {
                body = body
                    .push(note(&look, format!("Could not read ports. {error}")))
                    .push(
                        container(
                            ui::btn(&look, Kind::Default, "Try again")
                                .size(Size::Sm)
                                .on_press(act(ServicesMsg::Refresh)),
                        )
                        .padding([0.0, ui::tokens::SP5]),
                    );
            }
            None => body = body.push(note(&look, "Reading ports…")),
        }
        return filled(body.into());
    };
    let all = app.settings.show_all_ports;
    let shown = visible_ports(&snapshot.ports, all);
    let hidden = snapshot.ports.len().saturating_sub(shown.len());
    let mut body = Column::new().spacing(ui::tokens::SP2);
    for conflict in &snapshot.conflicts {
        if let Some(card) = conflict_card(app, look, snapshot, conflict) {
            body = body.push(card);
        }
    }
    if shown.is_empty() {
        body = body
            .push(ui::tc(&look, Role::Body, Ink::Text2, "No dev ports found."))
            .push(ui::tc(
                &look,
                Role::Secondary,
                Ink::Text3,
                "Start a local server to see its address.",
            ));
    }
    let now = service::now_millis();
    let (owned, outside): (Vec<&DevPort>, Vec<&DevPort>) = shown
        .into_iter()
        .partition(|port| port.tab_id.is_some() || port.run.is_some());
    let both = !owned.is_empty() && !outside.is_empty();
    for (title, group) in [("From Dawsha", owned), ("Outside Dawsha", outside)] {
        if group.is_empty() {
            continue;
        }
        if both {
            body = body.push(ui::tc(&look, Role::Caption, Ink::Text2, title));
        }
        let list = group
            .iter()
            .enumerate()
            .fold(Column::new(), |list, (at, port)| {
                let list = if at > 0 {
                    list.push(ui::seam(&look))
                } else {
                    list
                };
                list.push(port_row(app, look, port, now))
            });
        body = body.push(list);
    }
    if hidden > 0 || all {
        let words = if all {
            "Showing system and background ports ·".to_string()
        } else {
            format!(
                "{hidden} system and background port{} hidden ·",
                if hidden == 1 { "" } else { "s" }
            )
        };
        body = body.push(
            row![
                ui::tc(&look, Role::Secondary, Ink::Text3, words),
                ui::btn(&look, Kind::Ghost, if all { "Hide them" } else { "Show" })
                    .size(Size::Xs)
                    .on_press(view_act(ViewMsg::ShowAllPorts(!all))),
            ]
            .spacing(ui::tokens::SP1)
            .align_y(Vertical::Center),
        );
    }
    filled(ui::scroll(
        &look,
        container(body).padding(ui::tokens::SP4).width(Length::Fill),
    ))
}

fn conflict_card<'a>(
    app: &'a App,
    look: Look,
    snapshot: &'a PortsSnapshot,
    conflict: &dawsha_services::dev_ports::PortConflict,
) -> Option<Element<'a, Msg>> {
    let holder = snapshot
        .ports
        .iter()
        .find(|port| port.port == conflict.port && port.pid == conflict.holder_pid)?;
    let wanted = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session.0.to_string() == conflict.tab_id);
    let who = wanted.map_or("A session", |index| app.panes[index].name.as_str());
    let held = owner(app, holder).map_or_else(
        || format!("{}, which Dawsha did not start,", holder.name),
        |owner| format!("{} from {owner}", holder.name),
    );
    let words = format!(
        "Port {} is taken. {who} tried to use it, but {held} holds it (PID {}).",
        conflict.port, holder.pid
    );
    let mut actions = Row::new().spacing(ui::tokens::SP2);
    if can_offer_stop(holder.noise, holder.pid) {
        actions = actions.push(
            ui::btn(&look, Kind::Ghost, "Stop…")
                .size(Size::Sm)
                .on_press(act(ServicesMsg::FreePort(holder.clone()))),
        );
    }
    if let Some(index) = wanted {
        actions = actions.push(
            ui::btn(&look, Kind::Ghost, "Show terminal")
                .size(Size::Sm)
                .on_press(view_act(ViewMsg::OpenSession(index))),
        );
    }
    Some(ui::callout(
        &look,
        ui::Severity::Warning,
        words,
        Some(actions.into()),
    ))
}

fn port_row<'a>(app: &'a App, look: Look, port: &&'a DevPort, now: i64) -> Element<'a, Msg> {
    let port: &'a DevPort = port;
    let mut meta = vec![port.name.clone(), format!("PID {}", port.pid)];
    meta.push(owner(app, port).unwrap_or_else(|| "Outside Dawsha".to_string()));
    let mut words = column![
        ui::link(
            &look,
            format!("localhost:{}", port.port),
            Msg::OpenExternal(address(port))
        ),
        ui::fit_line(
            &look,
            Role::Secondary,
            Ink::Text2,
            format!("\u{200E}{}", meta.join(" · "))
        ),
    ];
    if !port.command.is_empty() {
        words = words.push(ui::fit_line(
            &look,
            Role::MonoSm,
            Ink::Text3,
            port.command.clone(),
        ));
    }
    let uptime = port
        .started_at
        .map_or_else(String::new, |at| format_uptime(now - at));
    let text = |label: &'static str, message| {
        ui::btn(&look, Kind::Ghost, label)
            .size(Size::Sm)
            .on_press(message)
    };
    let mut actions = row![
        text("Open", Msg::OpenExternal(address(port))),
        text("Browser", Msg::OpenInDawsha(address(port))),
        text("Copy", view_act(ViewMsg::CopyAddress(address(port)))),
    ]
    .spacing(2);
    if can_offer_stop(port.noise, port.pid) {
        actions = actions.push(text("Stop…", act(ServicesMsg::FreePort(port.clone()))));
    }
    row![
        cell(ui::t(&look, Role::Mono, port.port.to_string()), 56.0),
        container(words).width(Length::Fill).clip(true),
        ui::tc(&look, Role::Secondary, Ink::Text3, uptime),
        actions,
    ]
    .spacing(ui::tokens::SP2)
    .padding(ui::tokens::SP2)
    .align_y(Vertical::Center)
    .into()
}
