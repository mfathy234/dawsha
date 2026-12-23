//! The Side panel's HTTP tab: the calls this session made, by the person or its agent.

use crate::app::{App, Layout, Msg};
use crate::pane::Pane;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, row, Column, Space};
use iced::{Alignment, Element, Length};
use serde_json::Value;

/// The newest calls listed.
const SHOWN: usize = 100;

/// Requests of this session's agent that wait for Allow or Deny.
pub(super) fn waiting(app: &App, session: SessionId) -> usize {
    let id = session.0.to_string();
    app.http_agents
        .hub
        .waiting()
        .iter()
        .filter(|pending| pending.approval.pane_id == id)
        .count()
}

fn call<'a>(look: &Look, entry: &Value) -> Element<'a, Msg> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let status = entry["status"].as_u64();
    let ink = match status {
        Some(code) if code < 400 => Ink::Done,
        _ => Ink::Danger,
    };
    let who = if entry["caller"]["kind"] == "agent" {
        text(&entry["caller"]["title"])
    } else {
        "You".to_owned()
    };
    let at = entry["at"]
        .as_i64()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|at| at.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default();
    let took = entry["totalMs"]
        .as_f64()
        .map_or_else(String::new, |ms| format!("{ms:.0} ms"));
    column![
        row![
            ui::chip::<Msg>(look, ui::Tone::Muted, text(&entry["method"])).size(ui::ChipSize::Sm),
            iced::widget::container(ui::fit_line(
                look,
                Role::MonoSm,
                Ink::Text,
                text(&entry["url"])
            ))
            .width(Length::Fill)
            .clip(true),
            ui::line(
                look,
                Role::Caption,
                ink,
                status.map_or_else(|| "err".to_owned(), |code| code.to_string())
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center),
        row![
            ui::line(look, Role::Caption, Ink::Text3, format!("{who} · {at}")),
            Space::new().width(Length::Fill),
            ui::line(look, Role::Caption, Ink::Text3, took),
        ],
    ]
    .spacing(2)
    .into()
}

pub(super) fn calls<'a>(app: &'a App, pane: &Pane, look: &Look) -> Element<'a, Msg> {
    let id = pane.snapshot.session.0.to_string();
    let mut list = Column::new().spacing(ui::tokens::SP3).push(
        ui::btn(look, Kind::Default, "Open in HTTP")
            .size(ui::Size::Sm)
            .on_press(Msg::SetLayout(Layout::Http)),
    );
    if waiting(app, pane.snapshot.session) > 0 {
        list = list.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Needs,
            "A request of this session waits for your answer.",
        ));
    }
    if let Some(error) = &app.http.error {
        list = list.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    let mine: Vec<&Value> = app
        .http
        .history
        .iter()
        .filter(|entry| {
            entry["paneId"].as_str() == Some(id.as_str())
                || entry["caller"]["paneId"].as_str() == Some(id.as_str())
        })
        .take(SHOWN)
        .collect();
    if mine.is_empty() {
        list = list.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Calls this session makes, by you or the agent, show up here.",
        ));
    }
    for entry in mine {
        list = list.push(call(look, entry));
    }
    list.into()
}
