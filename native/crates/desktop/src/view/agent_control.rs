//! Agent control on screen: its Settings rows, the question before it is turned on, the request an agent waits on, and the
//! notice after an agent opened a pane.

use super::settings::{action, line, subhead, toggle, Item, Keys};
use crate::agent_control::approvals::Decision;
use crate::app::escape_request;
use crate::app::{AgentMsg, App, Msg};
use crate::skills_service::SkillOp;
use crate::skills_view;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size, Tone};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, row};
use iced::{Element, Length};

const POWERS: [&str; 4] = [
    "open and close panes",
    "send prompts to other agents",
    "wait for another agent to finish",
    "read the screen of agent sessions (other projects ask you first)",
];

fn msg(message: AgentMsg) -> Msg {
    Msg::Agent(message)
}

/// The "Agents controlling Dawsha" rows of Settings > Agent status.
pub(super) fn settings_rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let agents = &app.settings.agent_status;
    let on = agents.control;
    let badge = ui::chip::<Msg>(
        look,
        if on { Tone::Needs } else { Tone::Muted },
        if on { "On" } else { "Off" },
    );
    let about = "Agents running in Dawsha panes can open panes, send prompts to other agents and wait for them, through the dawsha agent command. Off unless you turn it on.";
    let mut rows = vec![
        subhead(look, "Agents controlling Dawsha", Some(badge.into())),
        Item::new(
            about,
            container(ui::tc(look, Role::Secondary, Ink::Text2, about))
                .padding([ui::tokens::SP3, ui::tokens::SP4]),
            Keys::default(),
        ),
    ];
    if !on {
        rows.push(action(
            look,
            "Let agents control Dawsha",
            None,
            "Turn on…",
            Some(msg(AgentMsg::AskTurnOn)),
        ));
        return rows;
    }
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
    rows.push(line(
        look,
        "Allowed agents",
        Some("Only these agents can use the dawsha agent command from their panes.".into()),
        allowed,
        Keys::default(),
    ));
    rows.push(toggle(
        look,
        "Ask me before an agent opens a pane",
        Some("Shows the agent, folder and command first.".into()),
        agents.ask_open,
        Some(msg(AgentMsg::AskOpen(!agents.ask_open))),
    ));
    rows.push(toggle(
        look,
        "Ask me before an agent types into another agent",
        Some("Shows both sessions and the exact text. Allow once, Always or Deny.".into()),
        agents.ask_prompt,
        Some(msg(AgentMsg::AskPrompt(!agents.ask_prompt))),
    ));
    rows.extend(skill_rows(app, look));
    rows.push(action(
        look,
        "Agent control",
        None,
        "Turn off agent control",
        Some(msg(AgentMsg::TurnOff)),
    ));
    rows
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
            ui::btn(&look, Kind::Default, "Cancel")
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
            .consent(request)
            .size(Size::Sm)
            .on_press(msg(AgentMsg::Decide(request, decision)))
    };
    let buttons = row![
        ui::focus_ring(
            &look,
            escape_request(app) == Some(request),
            ui::tokens::R_PILL,
            answer(Kind::Default, "Deny".into(), Decision::Deny),
        ),
        answer(Kind::Primary, "Allow once".into(), Decision::Once),
        answer(Kind::Ghost, "Always allow".into(), Decision::Always),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    body = body
        .push(buttons)
        .push(ui::tc(&look, Role::Caption, Ink::Text2, ask.always_label()));
    Some(ui::card(&look, body).width(Length::Fill).into())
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
    Some(ui::notice(
        &look,
        &notice.message,
        vec![
            action("Show", AgentMsg::ShowOpened(notice.pane)),
            action("Close pane", AgentMsg::CloseOpened(notice.pane)),
        ],
        msg(AgentMsg::DismissOpened),
    ))
}

/// The Dawsha skill's line: what is installed, and putting it in or taking it out.
fn skill_rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let state = &app.panel.skills;
    let status = state.status.as_ref();
    let installed = status.is_some_and(skills_view::skill_installed);
    let current = status.is_some_and(skills_view::skill_current);
    let label = match (installed, current) {
        (false, _) => "Install skill",
        (true, true) => "Installed",
        (true, false) => "Update skill",
    };
    let add = (!state.busy && !(installed && current))
        .then_some(Msg::ChangeDawshaSkill(SkillOp::Install));
    let install = ui::btn(look, Kind::Default, label)
        .size(Size::Sm)
        .on_press_maybe(add.clone());
    let mut actions = row![install].spacing(ui::tokens::SP2);
    let remove = (installed && !state.busy).then_some(Msg::AskRemoveSkill);
    if installed {
        actions = actions.push(
            ui::btn(look, Kind::DangerQuiet, "Remove…")
                .size(Size::Sm)
                .on_press_maybe(remove.clone()),
        );
    }
    let summary = status.map_or_else(
        || "Checking what is installed…".to_string(),
        skills_view::install_summary,
    );
    let mut rows = vec![line(
        look,
        "The Dawsha skill teaches an agent the commands.",
        Some(summary),
        actions,
        Keys {
            activate: add,
            back: None,
            next: remove,
        },
    )];
    if let Some(error) = &state.error {
        rows.push(Item::new(
            error.clone(),
            container(ui::tc(look, Role::Secondary, Ink::Needs, error.clone()))
                .padding([ui::tokens::SP3, ui::tokens::SP4]),
            Keys::default(),
        ));
    }
    rows
}
