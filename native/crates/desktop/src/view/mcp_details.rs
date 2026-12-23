//! The details under one MCP server: its status, file, command, values and actions.

use super::stops::Stops;
use crate::app::Msg;
use crate::mcp_details::{McpDetail, SecretRef};
use crate::mcp_service::{McpRow, MASK};
use crate::panel::McpState;
use crate::ui::{self, Ink, Kind, Look, Role, Severity, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length};

/// The width of the labels in front of the values.
const LABEL: f32 = 112.0;

pub(super) fn details(
    state: &McpState,
    item: &McpRow,
    writable: bool,
    look: &Look,
    stops: &Stops,
) -> Element<'static, Msg> {
    let server = &item.server;
    let small = |label: &'static str, kind: Kind, press: Option<Msg>| {
        stops.stop(
            look,
            ui::btn(look, kind, label)
                .size(Size::Sm)
                .on_press_maybe(press.clone()),
            press,
        )
    };
    let mut body = Column::new().spacing(ui::tokens::SP2);

    let (tone, words) =
        super::mcp::status_view(server, state.status.as_ref(), state.status_loading);
    let mut status = row![ui::chip(look, tone, words)]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
    let claude = server.agent == "claude";
    let report = state.status.as_ref().filter(|_| claude);
    let reason = report
        .filter(|_| server.enabled)
        .and_then(|report| report.by_id.get(&server.id))
        .and_then(|found| found.reason.clone());
    let checked = match report.and_then(|report| report.checked_at) {
        Some(at) => format!("checked {}", age(at)),
        None if claude => String::new(),
        None => "Codex has no health check".to_string(),
    };
    let notes: Vec<String> = reason
        .into_iter()
        .chain([checked])
        .filter(|words| !words.is_empty())
        .collect();
    status = status.push(Space::new().width(Length::Fill));
    if claude {
        let again = (!state.status_loading).then_some(Msg::McpDetail(McpDetail::Recheck));
        status = status.push(small("Check again", Kind::Ghost, again));
    }
    let mut status = column![status].spacing(ui::tokens::SP1);
    if !notes.is_empty() {
        status = status.push(ui::tc(look, Role::Secondary, Ink::Text3, notes.join(" · ")));
    }
    body = body.push(line(look, "Status".into(), status.into()));

    let free = !state.busy;
    let file = row![
        container(ui::fit_line(
            look,
            Role::MonoSm,
            Ink::Text2,
            server.file.display().to_string()
        ))
        .width(Length::Fill),
        small(
            "Open file",
            Kind::Ghost,
            free.then_some(Msg::OpenMcpConfig(server.id.clone()))
        ),
        small(
            "Reveal",
            Kind::Ghost,
            free.then_some(Msg::RevealMcp(server.id.clone()))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    body = body.push(line(look, "File".into(), file.into()));
    let what = if item.transport == "stdio" {
        "Command"
    } else {
        "URL"
    };
    body = body.push(line(
        look,
        what.into(),
        ui::fit_line(look, Role::MonoSm, Ink::Text2, item.line.clone()),
    ));

    for (header, key) in &item.entries {
        let target = SecretRef {
            id: server.id.clone(),
            header: *header,
            key: key.clone(),
        };
        let shown = state
            .details
            .shown
            .as_ref()
            .filter(|(of, _)| *of == target)
            .map(|(_, value)| value.reveal().to_string());
        let (label, press) = if shown.is_some() {
            ("Hide", McpDetail::Hide)
        } else {
            ("Show", McpDetail::Show(target.clone()))
        };
        let copied = state.details.copied.as_ref() == Some(&target);
        let mut value = row![
            container(ui::fit_line(
                look,
                Role::MonoSm,
                Ink::Text2,
                shown.unwrap_or_else(|| MASK.to_string())
            ))
            .width(Length::Fill),
            small(label, Kind::Ghost, Some(Msg::McpDetail(press))),
            small(
                if copied { "Copied" } else { "Copy" },
                Kind::Ghost,
                Some(Msg::McpDetail(McpDetail::Copy(target)))
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
        if label == "Hide" {
            value = value.push(ui::t(look, Role::Secondary, "hides in 10 s"));
        }
        let name = if *header {
            format!("header {key}")
        } else {
            key.clone()
        };
        body = body.push(line(look, name, value.into()));
    }

    if server.id.starts_with("claude:mcpjson:") {
        body = body.push(ui::callout(
            look,
            Severity::Info,
            "This server lives in the project's shared .mcp.json, so a change is a change for everyone who uses the repo.".to_string(),
            None,
        ));
    }
    if !server.toggle {
        body = body.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Claude Code has no off switch for this kind of server. Edit or remove it instead."
                .to_string(),
        ));
    }
    let edit = (writable && free).then_some(Msg::EditMcp(server.id.clone()));
    let remove = (writable && free).then_some(Msg::AskRemoveMcp(server.id.clone()));
    let actions = row![
        small("Edit", Kind::Default, edit),
        Space::new().width(Length::Fill),
        small("Remove", Kind::DangerQuiet, remove),
    ];
    column![body.push(actions)]
        .padding([ui::tokens::SP2, ui::tokens::SP4])
        .into()
}

fn line<'a>(look: &Look, label: String, value: Element<'a, Msg>) -> Element<'a, Msg> {
    row![
        container(ui::fit_line(look, Role::Secondary, Ink::Text3, label)).width(LABEL),
        container(value).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center)
    .into()
}

/// How long ago `at`, in milliseconds, was.
fn age(at: u64) -> String {
    let now = crate::services::now_millis().max(0) as u64;
    match now.saturating_sub(at) / 60_000 {
        0 => "just now".into(),
        minutes => format!("{minutes} min ago"),
    }
}
