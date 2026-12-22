//! Agent control on screen: its Settings card, the question before it is turned on, the request an agent waits on, and the
//! notice after an agent opened a pane.

use crate::agent_control::approvals::Decision;
use crate::app::{AgentMsg, App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Severity, Size, Tone};
use dawsha_core::ids::SessionId;
use iced::widget::{column, row};
use iced::Element;

const POWERS: [&str; 4] = [
    "open and close panes",
    "send prompts to other agents",
    "wait for another agent to finish",
    "read the screen of agent sessions (other projects ask you first)",
];

fn msg(message: AgentMsg) -> Msg {
    Msg::Agent(message)
}

fn options(app: &App, look: &Look) -> Element<'static, Msg> {
    let agents = &app.settings.agent_status;
    let allowed = row![
        ui::check(look, "Claude", agents.claude, |on| msg(AgentMsg::Allow(
            "claude", on
        ))),
        ui::check(look, "Codex", agents.codex, |on| msg(AgentMsg::Allow(
            "codex", on
        ))),
        ui::check(look, "Antigravity", agents.agy, |on| msg(AgentMsg::Allow(
            "agy", on
        ))),
    ]
    .spacing(ui::tokens::SP4);
    column![
        ui::setting_row(
            look,
            "Allowed agents",
            Some("Only these agents can use the dawsha agent command from their panes.".into()),
            allowed,
        ),
        ui::setting_row(
            look,
            "Ask me before an agent opens a pane",
            Some("Shows the agent, folder and command first.".into()),
            ui::toggle(look, agents.ask_open, |on| msg(AgentMsg::AskOpen(on))),
        ),
        ui::setting_row(
            look,
            "Ask me before an agent types into another agent",
            Some("Shows both sessions and the exact text. Allow once, Always or Deny.".into()),
            ui::toggle(look, agents.ask_prompt, |on| msg(AgentMsg::AskPrompt(on))),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

/// The "Agent status" part of Settings.
pub(super) fn settings_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let on = app.settings.agent_status.control;
    let badge = ui::chip::<Msg>(
        look,
        if on { Tone::Needs } else { Tone::Muted },
        if on { "On" } else { "Off" },
    );
    let mut body = column![ui::tc(
        look,
        Role::Secondary,
        Ink::Text2,
        "Agents running in Dawsha panes can open panes, send prompts to other agents and wait for them, through the dawsha agent command. Off unless you turn it on."
    )]
    .spacing(ui::tokens::SP3);
    body = if on {
        body.push(options(app, look)).push(
            ui::btn(look, Kind::Default, "Turn off agent control").on_press(msg(AgentMsg::TurnOff)),
        )
    } else {
        body.push(ui::btn(look, Kind::Default, "Turn on…").on_press(msg(AgentMsg::AskTurnOn)))
    };
    column![
        ui::t(look, Role::SectionTitle, "Agent status"),
        ui::card_headed(look, "Agents controlling Dawsha", vec![badge.into()], body),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

/// The question before agent control is turned on.
pub(super) fn turn_on_dialog(p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = column![ui::t(
        &look,
        Role::Body,
        "An agent running in a Dawsha pane will be able to:"
    )]
    .spacing(ui::tokens::SP2);
    for power in POWERS {
        body = body.push(ui::t(&look, Role::Body, format!("• {power}")));
    }
    body = body.push(ui::tc(
        &look,
        Role::Secondary,
        Ink::Text2,
        "You choose next which agents may, and whether each of these asks you first. Both questions are on by default.",
    ));
    let dialog = ui::dialog_frame(
        &look,
        "Let agents control Dawsha?",
        body.into(),
        vec![
            ui::btn(&look, Kind::Ghost, "Cancel")
                .on_press(msg(AgentMsg::CancelTurnOn))
                .into(),
            ui::btn(&look, Kind::Primary, "Turn on agent control")
                .on_press(msg(AgentMsg::TurnOn))
                .into(),
        ],
    );
    ui::dialog_layer(&look, dialog)
}

/// The oldest question the pane's agent waits on, or None.
pub(super) fn request_for(app: &App, pane: SessionId, p: Palette) -> Option<Element<'static, Msg>> {
    let id = pane.0.to_string();
    let pending = app.control.broker.pending();
    let mut mine = pending.iter().filter(|(_, ask)| ask.caller == id);
    let (request, ask) = mine.next()?;
    let (request, more) = (*request, mine.count());
    let look = Look::new(p);
    let mut body = column![ui::t(&look, Role::CardTitle, ask.title())].spacing(ui::tokens::SP2);
    if let Some(folder) = &ask.folder {
        body = body.push(ui::t(&look, Role::Secondary, format!("Folder: {folder}")));
    }
    if let Some(text) = &ask.text {
        let shown: String = text.chars().take(600).collect();
        let cut = if shown.len() < text.len() { "…" } else { "" };
        body = body.push(ui::tile(
            &look,
            ui::Tile::Well,
            ui::t(&look, Role::MonoSm, format!("{shown}{cut}")),
        ));
    }
    if more > 0 {
        body = body.push(ui::t(&look, Role::Caption, format!("{more} more waiting")));
    }
    let answer = |kind, label: String, decision| {
        ui::btn(&look, kind, label)
            .size(Size::Sm)
            .on_press(msg(AgentMsg::Decide(request, decision)))
    };
    let buttons = row![
        answer(Kind::Default, "Deny".into(), Decision::Deny),
        answer(Kind::Primary, "Allow once".into(), Decision::Once),
    ]
    .spacing(ui::tokens::SP2);
    body = body
        .push(buttons)
        .push(ui::tc(&look, Role::Caption, Ink::Text2, ask.always_label()))
        .push(answer(Kind::Ghost, "Always allow".into(), Decision::Always));
    Some(ui::card(&look, body).into())
}

/// The notice that an agent opened a pane.
pub(super) fn opened_toast(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let notice = app.control.notice.as_ref()?;
    let look = Look::new(p);
    let action = |label: &'static str, message| {
        ui::btn(&look, Kind::Ghost, label)
            .size(Size::Sm)
            .on_press(msg(message))
            .into()
    };
    Some(ui::toast(
        &look,
        Severity::Info,
        notice.message.clone(),
        vec![
            action("Show", AgentMsg::ShowOpened(notice.pane)),
            action("Close pane", AgentMsg::CloseOpened(notice.pane)),
        ],
        msg(AgentMsg::DismissOpened),
    ))
}
