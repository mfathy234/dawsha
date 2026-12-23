//! The phone's rights and alerts on the Remote access page, and the questions asked over it.

use super::{button, card, muted};
use crate::app::{App, Msg, RemoteUiMsg};
use crate::remote_service::RemotePermission;
use crate::ui::{self, Kind, Look};
use iced::widget::{column, row};
use iced::{alignment::Vertical, Element};

struct Choice {
    permission: RemotePermission,
    label: &'static str,
    hint: &'static str,
    /// Title, body and button of the question asked before it is turned on.
    ask: Option<(&'static str, &'static str, &'static str)>,
}

const CHOICES: [Choice; 5] = [
    Choice {
        permission: RemotePermission::Commands,
        label: "Allow or deny commands",
        hint: "Edits to CI and config files can only be denied from the phone.",
        ask: Some((
            "Let phones allow or deny commands?",
            "A paired phone will be able to allow or deny the command or edit an agent is waiting on, from anywhere the phone can reach Dawsha. Allowing a prompt lets the agent run it on this computer.",
            "Allow commands from phones",
        )),
    },
    Choice {
        permission: RemotePermission::Answers,
        label: "Answer questions and plan approvals",
        hint: "",
        ask: None,
    },
    Choice {
        permission: RemotePermission::Messages,
        label: "Send a message to a session",
        hint: "",
        ask: Some((
            "Send a message to a session",
            "This can send text and keys to the agent running in that session.",
            "Allow messages from phones",
        )),
    },
    Choice {
        permission: RemotePermission::Sessions,
        label: "Start or resume sessions",
        hint: "New and resumed agents inherit their Dawsha full-access setting.",
        ask: Some((
            "Allow phones to start sessions?",
            "New and resumed agents inherit their existing Dawsha full-access setting. With full access enabled, an agent can read and change files and run commands in the project.",
            "Allow starting sessions",
        )),
    },
    Choice {
        permission: RemotePermission::FullOutput,
        label: "Read full terminal output",
        hint: "Off: the phone sees status lines and questions only.",
        ask: None,
    },
];

fn option<'a>(
    look: &Look,
    label: &'static str,
    hint: &'static str,
    on: bool,
    change: impl Fn(bool) -> Msg + 'a,
) -> Element<'a, Msg> {
    let mut parts = column![ui::check(look, label, on, change)].spacing(ui::tokens::SP1);
    if !hint.is_empty() {
        parts = parts.push(muted(look, hint));
    }
    parts.into()
}

pub(super) fn allowed<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let may = app.remote_capabilities;
    let rows = CHOICES
        .iter()
        .map(|choice| {
            let permission = choice.permission;
            let on = match permission {
                RemotePermission::Commands => may.commands,
                RemotePermission::Answers => may.answers,
                RemotePermission::Messages => may.messages,
                RemotePermission::Sessions => may.sessions,
                RemotePermission::FullOutput => may.full_output,
            };
            let asks = choice.ask.is_some();
            option(look, choice.label, choice.hint, on, move |next| {
                if next && asks {
                    Msg::Remote(RemoteUiMsg::Ask(permission))
                } else {
                    Msg::SetRemotePermission(permission, next)
                }
            })
        })
        .collect();
    card(look, "What a phone can do", rows)
}

pub(super) fn alerts<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let remote = app.settings.remote;
    let minutes = remote.approvals_away_minutes;
    let step = |label: &'static str, next: u8| {
        button(
            look,
            Kind::Ghost,
            label,
            Msg::Remote(RemoteUiMsg::AwayMinutes(next)),
        )
    };
    let mut rows = vec![option(
        look,
        "Notify the phone when a session needs you",
        "Uses browser notifications while the phone page is open in the background.",
        remote.approvals_notify,
        |on| Msg::Remote(RemoteUiMsg::Alerts(on)),
    )];
    rows.push(option(
        look,
        "Only when this PC has been idle for",
        "",
        remote.approvals_only_when_away,
        |on| Msg::Remote(RemoteUiMsg::OnlyAway(on)),
    ));
    rows.push(
        row![
            muted(look, format!("{minutes} minutes")),
            step("Less", minutes.saturating_sub(1)),
            step("More", minutes.saturating_add(1)),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center)
        .into(),
    );
    rows.push(option(
        look,
        "Phone can allow edits to CI and config files",
        "Off by default. Detection reads the prompt text, so it is best effort.",
        remote.approvals_allow_config_edits,
        |on| Msg::Remote(RemoteUiMsg::ConfigEdits(on)),
    ));
    card(look, "Phone alerts and limits", rows)
}

/// The question waiting over the page, if any.
pub(in crate::view) fn dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    if let Some(device) = app.remote_remove_device.as_ref() {
        let confirm = ui::confirm(
            look,
            ui::Verb::Remove,
            "paired device",
            &device.name,
            "is signed out at once and needs a new code to come back.",
            Msg::ConfirmRemoveRemoteDevice,
            Msg::CancelRemoveRemoteDevice,
        );
        return Some(ui::dialog_layer(look, confirm));
    }
    let wanted = app.remote_confirm_permission?;
    let (title, body, label) = CHOICES
        .iter()
        .find(|choice| choice.permission == wanted)?
        .ask?;
    let frame = ui::dialog_frame(
        look,
        title.to_owned(),
        muted(look, body),
        vec![
            button(
                look,
                Kind::Default,
                "Cancel",
                Msg::Remote(RemoteUiMsg::CancelAsk),
            ),
            button(
                look,
                Kind::Primary,
                label,
                Msg::SetRemotePermission(wanted, true),
            ),
        ],
    );
    Some(ui::dialog_layer(look, frame))
}
