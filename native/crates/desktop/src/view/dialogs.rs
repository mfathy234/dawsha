//! Dialogs over the window: closing a session, and confirming a change to Claude Code's settings.

use crate::app::Msg;
use crate::theme::{Palette, RADIUS_POP};
use iced::widget::{button, center, column, container, opaque, row, text, Column, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

use super::widgets::{bold, control, danger, primary, surface};
use crate::panel::{Confirm, RecordingDelete};
use crate::services::AccountOp;

pub(super) fn confirm_dialog<'a>(name: String, p: Palette) -> Element<'a, Msg> {
    let card = column![
        text(format!("Close {name}?")).size(16).font(bold()).color(p.text),
        text(format!(
            "{name} is still running. Closing it ends the program and everything it started. This cannot be undone."
        ))
        .size(13)
        .color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelClose),
            button(text(format!("Close {name}")).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| danger(p, status))
                .on_press(Msg::ConfirmClose),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(420.0));
    modal(card, p)
}

/// Confirms an edit of Claude Code's settings.json, naming the file on the message and the button.
pub(super) fn bridge_dialog<'a>(
    action: crate::bridge::BridgeAction,
    p: Palette,
) -> Element<'a, Msg> {
    let path = crate::bridge::claude_settings_path().map_or_else(
        || "settings.json".to_string(),
        |path| path.display().to_string(),
    );
    let (title, body, confirm) = match action {
        crate::bridge::BridgeAction::Install => (
            "Edit Claude Code's settings.json?".to_string(),
            format!(
                "Dawsha will set the status line in {path} so Claude Code reports each session's status. \
                 Your current status line keeps working: Dawsha passes its input on. \
                 A copy of the file is saved next to it as settings.json.dawsha-backup."
            ),
            "Edit settings.json",
        ),
        crate::bridge::BridgeAction::Remove => (
            "Remove the status bridge from settings.json?".to_string(),
            format!("Dawsha will put back the status line {path} had before. Session status will stop updating."),
            "Remove from settings.json",
        ),
    };
    let card = column![
        text(title).size(16).font(bold()).color(p.text),
        text(body).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelBridge),
            button(text(confirm).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| primary(p, status))
                .on_press(Msg::ConfirmBridge),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(460.0));
    modal(card, p)
}

/// A centred card over a dimmed window; clicks outside the card do nothing.
pub(super) fn modal<'a>(card: Column<'a, Msg>, p: Palette) -> Element<'a, Msg> {
    let card = container(card)
        .padding(20)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.pop)),
            text_color: Some(p.text),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_POP.into(),
            },
            shadow: iced::Shadow {
                color: Color {
                    a: 0.4,
                    ..Color::BLACK
                },
                offset: iced::Vector::new(0.0, 10.0),
                blur_radius: 28.0,
            },
            ..container::Style::default()
        });
    opaque(center(card).style(move |_| surface(p.scrim, None)))
}

/// Confirms the deletion of one recording, naming it in the message and on the button.
pub(super) fn recording_dialog<'a>(delete: &RecordingDelete, p: Palette) -> Element<'a, Msg> {
    let title = delete.title.clone();
    let card = column![
        text(format!("Delete the recording “{title}”?"))
            .size(16)
            .font(bold())
            .color(p.text),
        text("The recording file is removed from the recordings folder. This cannot be undone.")
            .size(13)
            .color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelDeleteRecording),
            button(text(format!("Delete “{title}”")).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| danger(p, status))
                .on_press(Msg::ConfirmDeleteRecording),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(420.0));
    modal(card, p)
}

/// Confirms a switch or a removal of a saved account, naming it in the message and on the button.
pub(super) fn account_dialog<'a>(confirm: &Confirm, p: Palette) -> Element<'a, Msg> {
    let label = confirm.label.clone();
    let (title, body, button_label, danger_action) = match confirm.op {
        AccountOp::Switch(_) => (
            format!("Switch to {label}?"),
            format!(
                "Claude Code will use the saved login for {label} from now on. Dawsha saves the login it uses now first."
            ),
            format!("Switch to {label}"),
            false,
        ),
        AccountOp::Remove(_) => (
            format!("Remove {label}?"),
            format!(
                "Dawsha forgets the saved login for {label}. Claude Code keeps the login it uses now. This cannot be undone."
            ),
            format!("Remove {label}"),
            true,
        ),
        AccountOp::Save => (
            "Save the current login?".to_string(),
            "Dawsha saves the login Claude Code uses now as a new account.".to_string(),
            "Save current".to_string(),
            false,
        ),
    };
    let action = if danger_action {
        button(text(button_label).size(13).font(bold()))
            .padding(Padding::from([5.0, 12.0]))
            .style(move |_, status| danger(p, status))
            .on_press(Msg::ConfirmAccount)
    } else {
        button(text(button_label).size(13).font(bold()))
            .padding(Padding::from([5.0, 12.0]))
            .style(move |_, status| primary(p, status))
            .on_press(Msg::ConfirmAccount)
    };
    let card = column![
        text(title).size(16).font(bold()).color(p.text),
        text(body).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelAccount),
            action,
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(440.0));
    modal(card, p)
}

/// Confirms restarting into a ready update, naming its version on the message and on the button.
pub(super) fn update_dialog<'a>(version: &str, p: Palette) -> Element<'a, Msg> {
    let title = format!("Restart to update to {version}?");
    let body = format!(
        "Dawsha Native closes and installs {version}, then opens again. The installer stops the background service, so running sessions end; save any work in them first."
    );
    let action = format!("Install {version} and restart");
    let card = column![
        text(title).size(16).font(bold()).color(p.text),
        text(body).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelRestartUpdate),
            button(text(action).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| primary(p, status))
                .on_press(Msg::ConfirmRestartUpdate),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(440.0));
    modal(card, p)
}
