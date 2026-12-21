//! The Settings card: theme, font size, close confirmation, shell and the status bridge.

use crate::app::{App, Msg};
use crate::settings::{Accent, Theme};
use crate::theme::{palette, Palette};
use iced::widget::{button, column, row, text, text_editor};
use iced::{Element, Length, Padding};

use super::widgets::{bold, control, primary, segment};
use crate::recordings::{link_records, unavailable_note};
use crate::services::now_millis;
use crate::startup::StartupState;
use crate::updates::{status_line, UpdateMode, UpdateStatus};

use super::dialogs::modal;

/// The status bridge row: whether Claude Code reports session status to Dawsha, and a button to change it.
pub(super) fn bridge_row(app: &App, p: Palette) -> Element<'_, Msg> {
    use crate::bridge::BridgeAction;
    let (state, action) = match &app.bridge {
        Some(b) if b.error.is_some() => ("Settings file has a problem", None),
        Some(b) if b.installed => ("Installed", Some(("Remove", BridgeAction::Remove))),
        Some(_) => ("Not installed", Some(("Install", BridgeAction::Install))),
        None => ("Claude Code folder not found", None),
    };
    let mut line = row![column![
        text("Session status from Claude Code")
            .size(13)
            .color(p.text),
        text(state).size(11).color(p.text3),
    ]
    .width(Length::Fill),]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    if let Some((label, act)) = action {
        line = line.push(
            button(text(label).size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::AskBridge(act)),
        );
    }
    line.into()
}

/// The updates row: the status line, and a button that checks GitHub now (off while a check or download runs).
fn update_row(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.update;
    let busy = matches!(
        state.status,
        UpdateStatus::Checking | UpdateStatus::Downloading
    );
    let checkable = state.mode != UpdateMode::Dev && !busy;
    let now = u64::try_from(now_millis()).unwrap_or(0);
    column![
        row![
            text("Updates").size(13).color(p.text).width(Length::Fill),
            button(text("Check now").size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, false))
                .on_press_maybe(checkable.then_some(Msg::CheckUpdates)),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
        text(status_line(state, now)).size(11).color(p.text3),
    ]
    .spacing(4)
    .into()
}

/// The start-with-Windows row: On and Off once Windows has been read, a note for a development build.
fn startup_row(app: &App, p: Palette) -> Element<'_, Msg> {
    let choices: Element<'_, Msg> = match app.startup {
        Some(StartupState {
            supported: true,
            enabled,
        }) => row![
            segment("On", enabled, Msg::SetStartWithWindows(true), p),
            segment("Off", !enabled, Msg::SetStartWithWindows(false), p),
        ]
        .spacing(4)
        .into(),
        Some(_) => text("Installed build only").size(12).color(p.text2).into(),
        None => text("Checking…").size(12).color(p.text2).into(),
    };
    row![
        text("Start with Windows")
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        choices,
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// The notification row: whether a session that needs the user shows a Windows notification.
fn notify_row(app: &App, p: Palette) -> Element<'_, Msg> {
    let on = app.settings.notify_needs;
    row![
        text("Notify when a session needs you")
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        segment("On", on, Msg::SetNotifyNeeds(true), p),
        segment("Off", !on, Msg::SetNotifyNeeds(false), p),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .into()
}

/// The recording row: On and Off, or the restart note when the running supervisor is an older build.
fn record_row(app: &App, p: Palette) -> Element<'_, Msg> {
    let on = app.settings.record_sessions;
    let supported = link_records(app.link.as_ref());
    let choices: Element<'_, Msg> = if supported {
        row![
            segment("On", on, Msg::SetRecordSessions(true), p),
            segment("Off", !on, Msg::SetRecordSessions(false), p),
        ]
        .spacing(4)
        .into()
    } else {
        text(if on { "On" } else { "Off" })
            .size(12)
            .color(p.text2)
            .into()
    };
    let mut column_items = column![row![
        text("Record sessions")
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        choices,
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)]
    .spacing(4);
    if let Some(note) = unavailable_note(supported) {
        column_items = column_items.push(text(note).size(11).color(p.text3));
    }
    column_items.into()
}

pub(super) fn settings_panel(app: &App, p: Palette) -> Element<'_, Msg> {
    let s = &app.settings;
    let themes = Theme::ALL
        .into_iter()
        .fold(column![].spacing(3), |list, theme| {
            let selected = s.theme == theme;
            let swatch = palette(theme, Accent::Emerald).accent;
            list.push(
                button(
                    row![
                        text("●").size(13).color(swatch),
                        text(theme.name()).size(12).color(p.text)
                    ]
                    .spacing(7)
                    .align_y(iced::Alignment::Center),
                )
                .width(Length::Fill)
                .padding(Padding::from([3.0, 7.0]))
                .style(move |_, status| control(p, status, selected))
                .on_press(Msg::SetTheme(theme)),
            )
        });
    let theme_choices = column![text("Theme").size(13).color(p.text), themes].spacing(4);
    let accent_row = row![
        text("Accent").size(13).color(p.text).width(Length::Fill),
        segment(
            "Emerald",
            s.accent == Accent::Emerald,
            Msg::SetAccent(Accent::Emerald),
            p
        ),
        segment(
            "Ember",
            s.accent == Accent::Ember,
            Msg::SetAccent(Accent::Ember),
            p
        ),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);
    let font_row = row![
        text("Font size").size(13).color(p.text).width(Length::Fill),
        segment("−", false, Msg::FontSize(s.font_size - 1.0), p),
        text(format!("{}", s.font_size)).size(13).color(p.text2),
        segment("+", false, Msg::FontSize(s.font_size + 1.0), p),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    let confirm_row = row![
        text("Ask before closing a running session")
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        segment("On", s.confirm_close, Msg::SetConfirmClose(true), p),
        segment("Off", !s.confirm_close, Msg::SetConfirmClose(false), p),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);
    let pip_row = row![
        text("Pip, the companion")
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        segment("On", s.companion, Msg::SetCompanion(true), p),
        segment("Off", !s.companion, Msg::SetCompanion(false), p),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);
    let shell = s
        .shell
        .clone()
        .unwrap_or_else(|| "PowerShell (default)".into());
    let setup_folder = s.folder.as_deref();
    let setup = column![
        text("New worktrees get their own copies of your local files. Setup runs in the session terminal before the agent starts.")
            .size(11)
            .color(p.text3),
        text("Local files to copy").size(13).color(p.text),
        text_editor(&app.setup_patterns_editor)
            .placeholder("One .gitignore pattern per line")
            .on_action(Msg::SetupPatternsEdit)
            .height(Length::Fixed(84.0))
            .padding(Padding::from([6.0, 8.0])),
        text("Saved in .worktreeinclude in the main checkout. Use .gitignore patterns, # comments and ! exclusions. Only ignored files inside the repository are copied, up to 50 MB.")
            .size(11)
            .color(p.text3),
        button(text("Save local files").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| primary(p, status))
            .on_press_maybe(setup_folder.map(|_| Msg::SaveWorktreeInclude)),
        text("Setup command").size(13).color(p.text),
        text_editor(&app.setup_command_editor)
            .placeholder("Commands to run in each new worktree")
            .on_action(Msg::SetupCommandEdit)
            .height(Length::Fixed(84.0))
            .padding(Padding::from([6.0, 8.0])),
        row![]
            .spacing(4)
            .extend(app.setup_commands.iter().map(|choice| {
                button(text(choice.command.clone()).size(11))
                    .padding(Padding::from([3.0, 7.0]))
                    .style(move |_, status| control(p, status, false))
                    .on_press(Msg::SetupCommandSuggestion(choice.command.clone()))
                    .into()
            })),
        text(if setup_folder.is_some() {
            "Type your commands, one per line. Commands run in Command Prompt. Clear this field to skip setup. This choice stays in Dawsha for this project."
        } else {
            "Choose a project folder to set its setup command."
        })
        .size(11)
        .color(p.text3),
        text("Setup command must be 8,000 characters or fewer.")
            .size(11)
            .color(p.text3),
        button(text("Save setup").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| primary(p, status))
            .on_press_maybe(setup_folder.map(|_| Msg::SaveSetupCommand)),
    ]
    .spacing(5);
    let card = column![
        row![
            text("Settings")
                .size(16)
                .font(bold())
                .color(p.text)
                .width(Length::Fill),
            button(text("Done").size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| primary(p, status))
                .on_press(Msg::ToggleSettings),
        ]
        .align_y(iced::Alignment::Center),
        theme_choices,
        accent_row,
        font_row,
        confirm_row,
        notify_row(app, p),
        startup_row(app, p),
        record_row(app, p),
        update_row(app, p),
        setup,
        pip_row,
        row![
            text("Shell").size(13).color(p.text).width(Length::Fill),
            text(shell).size(13).color(p.text2)
        ],
        bridge_row(app, p),
        text("Saved to settings.json in the Dawsha Native data folder.")
            .size(11)
            .color(p.text3),
    ]
    .spacing(14)
    .width(Length::Fixed(440.0));
    modal(card, p)
}
