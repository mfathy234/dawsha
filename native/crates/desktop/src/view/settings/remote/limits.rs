//! The phone's rights and alerts on the Remote access page, and the questions asked over it.

use super::{act, card, muted};

const AWAY_MINUTES: [u8; 7] = [1, 3, 5, 10, 15, 30, 60];
use crate::app::{App, Msg, RemoteUiMsg};
use crate::remote_service::RemotePermission;
use crate::ui::{self, Ink, Kind, Look, Role};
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
    let choices = AWAY_MINUTES
        .iter()
        .map(|minutes| {
            let unit = if *minutes == 1 { "minute" } else { "minutes" };
            ui::Choice::new(minutes.to_string(), format!("{minutes} {unit}"))
        })
        .collect();
    let minutes = remote.approvals_away_minutes;
    let picker = ui::picker(look, choices, &minutes.to_string(), move |value| {
        Msg::Remote(RemoteUiMsg::AwayMinutes(value.parse().unwrap_or(minutes)))
    });
    let away = row![
        ui::check(
            look,
            crate::system_words::on(
                "Only when this PC has been idle for",
                "Only when this Mac has been idle for"
            ),
            remote.approvals_only_when_away,
            |on| Msg::Remote(RemoteUiMsg::OnlyAway(on)),
        ),
        picker
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    let rows = vec![
        option(
            look,
            "Notify the phone when a session needs you",
            "Uses browser notifications while the phone page is open in the background.",
            remote.approvals_notify,
            |on| Msg::Remote(RemoteUiMsg::Alerts(on)),
        ),
        away.into(),
        option(
            look,
            "Phone can allow edits to CI and config files",
            "Off by default. Detection reads the prompt text, so it is best effort.",
            remote.approvals_allow_config_edits,
            |on| {
                Msg::Remote(if on {
                    RemoteUiMsg::AskConfigEdits
                } else {
                    RemoteUiMsg::ConfigEdits(false)
                })
            },
        ),
    ];
    card(look, "Phone alerts and limits", rows)
}

pub(super) fn pin_email<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let saved = app.settings.remote_pin_email.clone();
    let locked = app.remote_access_enabled;
    let state = &app.remote_email;
    let press = |kind, label, message: RemoteUiMsg| -> Element<'a, Msg> {
        ui::btn(look, kind, label)
            .size(ui::Size::Sm)
            .on_press_maybe((!locked).then_some(Msg::Remote(message)))
            .into()
    };
    let control = if state.draft.is_some() || saved.is_empty() {
        let typed = state.draft.clone().unwrap_or_default();
        let mut field = ui::field(look, "you@example.com", &typed);
        if !locked {
            field = field
                .on_input(|text| Msg::Remote(RemoteUiMsg::EmailDraft(text)))
                .on_submit(Msg::Remote(RemoteUiMsg::SaveEmail));
        }
        let mut control = row![field, press(Kind::Primary, "Save", RemoteUiMsg::SaveEmail)];
        if !saved.is_empty() {
            control = control.push(press(Kind::Ghost, "Cancel", RemoteUiMsg::CancelEmail));
        }
        control
    } else {
        row![
            iced::widget::container(ui::line(
                look,
                Role::Body,
                Ink::Text,
                ui::shorten(&saved, 36)
            ))
            .width(iced::Length::Fill)
            .clip(true),
            press(Kind::Ghost, "Change", RemoteUiMsg::ChangeEmail),
            press(Kind::Ghost, "Remove", RemoteUiMsg::AskRemoveEmail),
        ]
    };
    let mut rows = vec![
        muted(
            look,
            "Cloudflare emails a one-time PIN to this address before anyone can open the link.",
        ),
        control
            .spacing(ui::tokens::SP2)
            .align_y(Vertical::Center)
            .into(),
    ];
    if locked {
        rows.push(muted(look, "Turn Remote Access off to change it."));
    }
    if state.error {
        rows.push(
            ui::tc(
                look,
                Role::Secondary,
                Ink::Danger,
                "Enter a full address such as you@example.com.",
            )
            .into(),
        );
    }
    card(look, "Cloudflare PIN email (optional)", rows)
}

/// The question before a phone may allow edits to CI and config files, or before installing.
fn question<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let saved = &app.settings.remote_pin_email;
    let (title, body, label, yes) = if app.remote_email.removing {
        (
            "Remove the PIN email?",
            column![muted(
                look,
                format!("Cloudflare will stop emailing a PIN to {saved}. Anyone with the link will only need a pairing code.")
            )],
            format!("Remove {}", ui::shorten(saved, 28)),
            Msg::Remote(RemoteUiMsg::RemoveEmail),
        )
    } else if app.remote_confirm_config {
        (
            "Let phones allow edits to CI and config files?",
            column![muted(
                look,
                "A paired phone will be able to allow changes to build pipelines and configuration files. Such a change can run commands later, on this computer or on a build server."
            )],
            "Allow config edits from phones".to_owned(),
            Msg::Remote(RemoteUiMsg::ConfigEdits(true)),
        )
    } else if app.remote_install.asking {
        (
            "Install Cloudflare Tunnel?",
            column![
                muted(
                    look,
                    crate::system_words::on(
                        "Windows Package Manager (winget) will download cloudflared, published by Cloudflare, from the winget source; the installer comes from github.com/cloudflare/cloudflared. Windows may ask for permission. The command, run from your home folder, is:",
                        "Homebrew will download and install cloudflared, Cloudflare's tunnel program. It may update Homebrew first. The command, run from your home folder, is:",
                    )
                ),
                ui::tc(look, Role::Mono, Ink::Text, crate::remote_install::command_line())
            ],
            "Install cloudflared".to_owned(),
            Msg::Remote(RemoteUiMsg::Install),
        )
    } else {
        return None;
    };
    let cancel = act(
        look,
        Kind::Default,
        "Cancel",
        Msg::Remote(RemoteUiMsg::CancelAsk),
    );
    let frame = ui::dialog_frame(
        look,
        title,
        body.spacing(ui::tokens::SP2).into(),
        vec![
            cancel,
            ui::btn(look, Kind::Primary, label).on_press(yes).into(),
        ],
    );
    Some(ui::dialog_layer(look, frame))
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
    let Some(wanted) = app.remote_confirm_permission else {
        return question(app, look);
    };
    let (title, body, label) = CHOICES
        .iter()
        .find(|choice| choice.permission == wanted)?
        .ask?;
    let frame = ui::dialog_frame(
        look,
        title.to_owned(),
        muted(look, body),
        vec![
            act(
                look,
                Kind::Default,
                "Cancel",
                Msg::Remote(RemoteUiMsg::CancelAsk),
            ),
            act(
                look,
                Kind::Primary,
                label,
                Msg::SetRemotePermission(wanted, true),
            ),
        ],
    );
    Some(ui::dialog_layer(look, frame))
}
