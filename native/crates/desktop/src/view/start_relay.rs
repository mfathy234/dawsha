//! The "New relay chat" dialog.

use super::home_marks::agent_mark;
use crate::app::start_flow::StartMsg;
use crate::app::start_new::AGENTS;
use crate::app::start_relay::{installed, RelayDialog, RelayMsg};
use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::start_kit::choice_card;
use crate::ui::tokens::{ICON_MD, SP1, SP2, SP3, SP6};
use crate::ui::{self, icons, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 560.0;
const PROMPT_HEIGHT: f32 = 96.0;
const PLACEHOLDER: &str = "The login page redirects twice after sign-in, can you fix it?";

fn act(message: RelayMsg) -> Msg {
    Msg::StartUi(StartMsg::Relay(message))
}

fn agent<'a>(app: &App, look: &Look, dialog: &RelayDialog, kind: Kind) -> Element<'a, Msg> {
    let here = installed(app, kind);
    let chosen = dialog.agent == kind;
    let content = row![
        agent_mark(look, kind, app.settings.theme),
        column![
            ui::line(look, Role::Label, Ink::Text, kind.label()),
            ui::line(
                look,
                Role::Secondary,
                Ink::Text3,
                if here { "Installed" } else { "Not installed" }
            ),
        ],
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    choice_card(
        look,
        content,
        chosen,
        false,
        here.then(|| act(RelayMsg::Agent(kind))),
    )
    .into()
}

fn note(dialog: &RelayDialog) -> String {
    let Some(probe) = &dialog.probe else {
        return "Checking the folder...".into();
    };
    if !probe.is_repo {
        return "This folder is not a git repository, so every agent works in the project folder."
            .into();
    }
    if !probe.has_commits {
        return "This repository has no commits yet, so a worktree cannot start from HEAD.".into();
    }
    let from = probe
        .branch
        .as_ref()
        .map_or(String::new(), |branch| format!(" made from {branch}"));
    format!("Every agent that joins works in one new worktree{from}.")
}

fn full_access<'a>(app: &App, look: &Look, dialog: &RelayDialog) -> Element<'a, Msg> {
    let name = dialog.agent.label();
    if app.settings.full_access.on(dialog.agent) {
        return column![
            ui::check_maybe::<Msg>(look, format!("Start {name} with full access"), true, None),
            ui::t(
                look,
                Role::Secondary,
                format!("Full access is on in Settings: {name} starts without approval prompts.")
            ),
        ]
        .spacing(SP1)
        .into();
    }
    ui::check(
        look,
        format!("Start {name} with full access (no approval prompts)"),
        dialog.full_access,
        |on| act(RelayMsg::FullAccess(on)),
    )
}

fn dialog_view<'a>(app: &App, look: &Look, dialog: &'a RelayDialog) -> Element<'a, Msg> {
    let choices = crate::app::sidebar::projects(app)
        .into_iter()
        .map(|p| ui::picker::Choice::new(p.id, p.name))
        .collect();
    let mut agents = row![].spacing(SP2);
    for kind in AGENTS {
        agents = agents.push(agent(app, look, dialog, kind));
    }
    let usable = dialog
        .probe
        .as_ref()
        .is_some_and(|probe| probe.is_repo && probe.has_commits);
    let toggle = (usable && !dialog.busy)
        .then(|| Box::new(|on| act(RelayMsg::Worktree(on))) as Box<dyn Fn(bool) -> Msg>);
    let mut body = column![
        row![
            ui::icon_ink(look, icons::RELAY, ICON_MD, Ink::Accent),
            ui::t(look, Role::DialogTitle, "New relay chat"),
        ]
        .spacing(SP2)
        .align_y(Vertical::Center),
        ui::t(
            look,
            Role::Secondary,
            "One chat, one active agent at a time. Switch between the open agents and the chat comes with it."
        ),
        column![
            ui::t(look, Role::Label, "Project"),
            ui::picker::select_field(
                look,
                choices,
                &dialog.project,
                WIDTH - 2.0 * SP6,
                |id| act(RelayMsg::Project(id))
            ),
        ]
        .spacing(SP1),
        column![ui::t(look, Role::Label, "Start with"), agents].spacing(SP1),
        column![
            ui::t(look, Role::Label, "First message"),
            ui::text_box_hinted(
                look,
                &dialog.prompt,
                PLACEHOLDER,
                |action| act(RelayMsg::Prompt(action)),
                PROMPT_HEIGHT
            ),
        ]
        .spacing(SP1),
        column![
            ui::check_maybe(look, "Start in a new git worktree", dialog.worktree, toggle),
            ui::t(look, Role::Secondary, note(dialog)),
        ]
        .spacing(SP1),
        full_access(app, look, dialog),
    ]
    .spacing(SP3);
    if let Some(error) = &dialog.error {
        body = body.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    let cancel = ui::btn(look, ui::Kind::Ghost, "Cancel")
        .on_press_maybe((!dialog.busy).then(|| act(RelayMsg::Cancel)));
    let label = if dialog.busy {
        "Starting..."
    } else {
        "Start relay"
    };
    let start = ui::btn(look, ui::Kind::Primary, label)
        .on_press_maybe((!dialog.busy && dialog.probe.is_some()).then(|| act(RelayMsg::Start)));
    let actions = row![Space::new().width(Length::Fill), cancel, start].spacing(SP2);
    ui::dialog_card(look, WIDTH, body.push(actions))
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let dialog = app.start.relay.as_ref()?;
    let look = Look::new(p);
    Some(ui::dialog_layer(&look, dialog_view(app, &look, dialog)))
}
