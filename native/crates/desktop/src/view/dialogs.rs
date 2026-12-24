//! Dialogs over the window: closing a session, confirming a change to Claude Code's settings,
//! deleting a recording, switching or removing an account, and restarting into an update.
//! Each one names what it acts on in the message and on the button.

use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::MoreMsg;
use crate::app::tabs::TabsMsg;
use crate::app::{App, Msg};
use crate::panel::{Confirm, RecordingDelete};
use crate::services::AccountOp;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Verb};
use iced::widget::Column;
use iced::Element;

/// A confirmation: title, one paragraph, Cancel and the named action.
fn ask<'a>(
    p: Palette,
    title: String,
    body: String,
    action: String,
    kind: Kind,
    on_confirm: Msg,
    on_cancel: Msg,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let dialog = ui::dialog_frame(
        &look,
        title,
        ui::tc(&look, Role::Body, Ink::Text2, body).into(),
        vec![
            ui::btn(&look, Kind::Ghost, "Cancel")
                .on_press(on_cancel)
                .into(),
            ui::btn(&look, kind, action).on_press(on_confirm).into(),
        ],
    );
    ui::dialog_layer(&look, dialog)
}

/// `agents` is how many agents the chat of this name has; one for any other pane.
pub(super) fn confirm_dialog<'a>(name: String, agents: usize, p: Palette) -> Element<'a, Msg> {
    let words = if agents > 1 {
        format!("Closing “{name}” ends the chat's {agents} agents and everything they started. This cannot be undone.")
    } else {
        format!("“{name}” is still running. Closing it ends the program and everything it started. This cannot be undone.")
    };
    ask(
        p,
        format!("Close “{name}”?"),
        words,
        format!("Close {}", ui::fit_text(&name, 28)),
        Kind::Danger,
        Msg::ConfirmClose,
        Msg::CancelClose,
    )
}

/// The question before closing a pane with several tabs.
pub(super) fn close_tabs_dialog<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    let group = app.tabs.closing?;
    let tabs = crate::app::tabs::members(app, group);
    let front = tabs.iter().copied().find(|&i| !app.panes[i].behind)?;
    let name = ui::fit_text(&app.panes[front].name, 24);
    let tabs = crate::app::tabs::listed(app, group);
    let others = tabs.len().saturating_sub(1);
    let noun = if others == 1 { "tab" } else { "tabs" };
    let names: Vec<String> = tabs
        .iter()
        .map(|&i| format!("“{}”", app.panes[i].name))
        .collect();
    Some(ask(
        p,
        format!("Close “{name}” and {others} other {noun}?"),
        format!(
            "This ends {} and everything they started. This cannot be undone.",
            names.join(", ")
        ),
        format!("Close {name} and {others} {noun}"),
        Kind::Danger,
        Msg::Tabs(TabsMsg::ClosePane),
        Msg::Tabs(TabsMsg::KeepPane),
    ))
}

/// The question before quitting: what is not saved, and what will stop.
pub(super) fn quit_dialog<'a>(
    files: &[String],
    rows: String,
    stops: &[String],
    only_files: bool,
    p: Palette,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    if !rows.is_empty() || !stops.is_empty() || !only_files {
        return ui::dialog_layer(&look, unsaved_rows(&look, files, &rows, stops, only_files));
    }
    ui::dialog_layer(
        &look,
        ui::confirm_many(
            &look,
            Verb::Discard,
            "unsaved files and quit",
            files,
            Msg::ConfirmQuit,
            Msg::CancelQuit,
        ),
    )
}

/// The quit question when more than files is at stake: each thing that would be lost or stopped.
fn unsaved_rows<'a>(
    look: &Look,
    files: &[String],
    rows: &str,
    stops: &[String],
    only_files: bool,
) -> Element<'a, Msg> {
    let count = files.len();
    let noun = match (only_files, count) {
        (true, 1) => "file",
        (true, _) => "files",
        (false, 1) => "item",
        (false, _) => "items",
    };
    // What the title and the button name as lost.
    let lost = match (rows.is_empty(), files) {
        (false, []) => rows.to_string(),
        (false, _) => format!("{rows} and {count} unsaved {noun}"),
        (true, []) => String::new(),
        (true, [only]) => only.clone(),
        (true, _) => format!("{count} unsaved {noun}"),
    };
    let line = |text: String| ui::tc(look, Role::Body, Ink::Text2, text);
    let mut body = iced::widget::column![].spacing(ui::tokens::SP2);
    if !rows.is_empty() {
        body = body.push(line(format!("Not saved: {rows}.")));
    } else if !files.is_empty() {
        body = body.push(line("Not saved:".into()));
    }
    for file in files.iter().take(5) {
        body = body.push(ui::tc(look, Role::Mono, Ink::Text, ui::fit_text(file, 60)));
    }
    if count > 5 {
        body = body.push(line(format!("and {} more", count - 5)));
    }
    if !stops.is_empty() {
        body = body.push(line(format!("Will stop: {}.", stops.join(", "))));
    }
    let (title, confirm) = if lost.is_empty() {
        (
            "Quit and stop what is running?".to_string(),
            "Stop and quit".to_string(),
        )
    } else {
        (
            format!("Quit and discard {}?", ui::fit_text(&lost, 80)),
            ui::fit_text(&format!("Discard {lost} and quit"), 60),
        )
    };
    ui::dialog_frame(
        look,
        title,
        body.into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(Msg::CancelQuit)
                .into(),
            ui::btn(look, Kind::Danger, confirm)
                .on_press(Msg::ConfirmQuit)
                .into(),
        ],
    )
}

/// Lists sessions needing review after a long absence and focuses one when selected.
pub(super) fn catch_up_dialog(catch_up: &crate::app::CatchUp, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = Column::new().spacing(crate::ui::tokens::SP2);
    body = body.push(ui::t(&look, Role::Body, catch_up.headline.clone()));
    for row in &catch_up.rows {
        body = body.push(
            ui::list_row(&look, row.name.clone())
                .secondary(if row.what.is_empty() {
                    row.label.clone()
                } else {
                    format!("{} · {}", row.label, row.what)
                })
                .on_press(Msg::FocusCatchUp(row.session)),
        );
    }
    ui::dialog_layer(
        &look,
        ui::dialog_frame(
            &look,
            "Catch up",
            body.into(),
            vec![
                ui::btn(&look, Kind::Ghost, "Open inbox")
                    .on_press(Msg::Page(crate::app::pages::PageMsg::InboxFromCatchUp))
                    .into(),
                ui::btn(&look, Kind::Default, "Done")
                    .on_press(Msg::DismissCatchUp)
                    .into(),
            ],
        ),
    )
}

/// Confirms an edit of Claude Code's settings.json, naming the file on the message and the button.
pub(super) fn bridge_dialog<'a>(
    action: crate::bridge::BridgeAction,
    previous: Option<&str>,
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
                 {} \
                 A copy of the file is saved next to it as settings.json.dawsha-backup.",
                previous.map_or_else(
                    || "You have no status line set today.".to_string(),
                    |command| format!(
                        "Your current status line ({command}) is backed up and keeps running."
                    ),
                )
            ),
            "Edit settings.json",
        ),
        crate::bridge::BridgeAction::Remove => (
            "Remove the status bridge from settings.json?".to_string(),
            format!("Dawsha will put back the status line {path} had before. Session status will stop updating."),
            "Remove from settings.json",
        ),
    };
    ask(
        p,
        title,
        body,
        confirm.to_string(),
        Kind::Primary,
        Msg::ConfirmBridge,
        Msg::CancelBridge,
    )
}

/// A centred card over a dimmed window; clicks outside the card do nothing.
pub(super) fn modal<'a>(card: Column<'a, Msg>, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    ui::dialog_layer(&look, ui::dialog_card(&look, ui::tokens::DIALOG, card))
}

/// Confirms the deletion of one recording, naming it in the message and on the button.
pub(super) fn recording_dialog<'a>(delete: &RecordingDelete, p: Palette) -> Element<'a, Msg> {
    let title = delete.title.clone();
    ask(
        p,
        format!("Delete the recording “{title}”?"),
        "The recording file is removed from the recordings folder. This cannot be undone."
            .to_string(),
        format!("Delete “{title}”"),
        Kind::Danger,
        Msg::ConfirmDeleteRecording,
        Msg::CancelDeleteRecording,
    )
}

/// Asks before a new recording limit deletes what it no longer keeps.
pub(super) fn recording_limit_dialog(
    plan: &dawsha_recordings::limits::Plan,
    p: Palette,
) -> Element<'static, Msg> {
    let count = plan.ids.len();
    let noun = if count == 1 {
        "recording"
    } else {
        "recordings"
    };
    let size = crate::recordings::size_text(plan.bytes);
    let answer = |message| Msg::SettingsScreen(SettingsMsg::More(message));
    ask(
        p,
        format!("Delete {count} {noun} ({size})?"),
        format!("This limit deletes {count} {noun} ({size}) now. Recordings of sessions that are running are kept. This cannot be undone."),
        format!("Delete {count} {noun} ({size})"),
        Kind::Danger,
        answer(MoreMsg::ConfirmLimit),
        answer(MoreMsg::CancelLimit),
    )
}

/// Confirms bulk deletion with the number of stopped recordings named in both places.
pub(super) fn recordings_all_dialog(count: usize, p: Palette) -> Element<'static, Msg> {
    let noun = if count == 1 {
        "recording"
    } else {
        "recordings"
    };
    ask(
        p,
        format!("Delete all {count} stopped {noun}?"),
        format!("Dawsha will remove {count} stopped {noun}. Recordings in progress stay open. This cannot be undone."),
        format!("Delete {count} {noun}"),
        Kind::Danger,
        Msg::ConfirmDeleteAllRecordings,
        Msg::CancelDeleteAllRecordings,
    )
}

/// Confirms a switch or a removal of a saved account, naming it in the message and on the button.
pub(super) fn account_dialog<'a>(
    confirm: &Confirm,
    open_claude_tabs: Option<usize>,
    p: Palette,
) -> Element<'a, Msg> {
    if let (AccountOp::Switch(_), Some(count)) = (&confirm.op, open_claude_tabs) {
        let look = Look::new(p);
        let tabs = if count == 1 {
            "1 Claude tab is open.".to_string()
        } else {
            format!("{count} Claude tabs are open.")
        };
        let body = format!(
            "{tabs} Resuming restarts them on {}'s account and continues each conversation. Left running, they use the new account with their next message.",
            confirm.label
        );
        let dialog = ui::dialog_frame(
            &look,
            format!("Switch to {}?", ui::dialog::shorten(&confirm.label, 28)),
            ui::tc(&look, Role::Body, Ink::Text2, body).into(),
            vec![
                ui::btn(&look, Kind::Ghost, "Cancel")
                    .on_press(Msg::CancelAccount)
                    .into(),
                ui::btn(&look, Kind::Default, "Switch only")
                    .on_press(Msg::ConfirmAccountTabs(false))
                    .into(),
                ui::btn(&look, Kind::Primary, "Switch and resume tabs")
                    .on_press(Msg::ConfirmAccountTabs(true))
                    .into(),
            ],
        );
        return ui::dialog_layer(&look, dialog);
    }
    let label = confirm.label.clone();
    let short = ui::dialog::shorten(&label, 28);
    let (title, body, action, kind) = match confirm.op {
        AccountOp::Switch(_) => (
            format!("Switch to {short}?"),
            format!("Claude Code will use the saved login for {label} from now on. Dawsha saves the login it uses now first."),
            format!("Switch to {short}"),
            Kind::Primary,
        ),
        AccountOp::Remove(_) => (
            format!("Remove {short}?"),
            format!("Dawsha forgets the saved login for {label}. Claude Code keeps the login it uses now. This cannot be undone."),
            format!("Remove {short}"),
            Kind::Danger,
        ),
        AccountOp::Save => (
            "Save the current login?".to_string(),
            "Dawsha saves the login Claude Code uses now as a new account.".to_string(),
            "Save current".to_string(),
            Kind::Primary,
        ),
        AccountOp::BeginAdd(_)
        | AccountOp::CancelAdd
        | AccountOp::Update { .. }
        | AccountOp::Reorder(_) => {
            return ui::empty_line(&Look::new(p), "")
        }
    };
    ask(
        p,
        title,
        body,
        action,
        kind,
        Msg::ConfirmAccount,
        Msg::CancelAccount,
    )
}

/// Confirms opening Claude to add another account, explaining that the current login is kept for rollback.
pub(super) fn add_account_dialog(p: Palette, replacing: Option<String>) -> Element<'static, Msg> {
    let (title, body, button) = match replacing {
        Some(name) => (
            format!("Sign in again as {}?", ui::dialog::shorten(&name, 28)),
            format!("Dawsha keeps your current login, then opens a new Claude tab to renew {name}'s saved login. Nothing is revoked. You can cancel to restore the current login."),
            format!("Sign in again as {}", ui::dialog::shorten(&name, 28)),
        ),
        None => (
            "Add a Claude account?".to_string(),
            "Dawsha keeps the current login, then opens a new Claude tab so you can sign in with another account. Nothing is revoked. You can cancel to restore the current login.".to_string(),
            "Open Claude to sign in".to_string(),
        ),
    };
    ask(
        p,
        title,
        body,
        button,
        Kind::Primary,
        Msg::ConfirmAddAccount,
        Msg::CancelAccount,
    )
}

/// Confirms restarting into a ready update, naming its version on the message and on the button, with how
/// many sessions the installer ends.
pub(super) fn update_dialog<'a>(version: &str, running: usize, p: Palette) -> Element<'a, Msg> {
    let sessions = match running {
        0 => "The installer stops the background service.".to_string(),
        1 => "1 running session ends; save any work in it first.".to_string(),
        count => format!("{count} running sessions end; save any work in them first."),
    };
    ask(
        p,
        format!("Restart to install {version}?"),
        format!("Dawsha closes and installs {version}, then opens again. {sessions}"),
        format!("Install {version} and restart"),
        Kind::Primary,
        Msg::ConfirmRestartUpdate,
        Msg::CancelRestartUpdate,
    )
}

/// Asks before an older version replaces this one, naming both.
pub(super) fn go_back_dialog<'a>(current: &str, older: &str, p: Palette) -> Element<'a, Msg> {
    ask(
        p,
        format!("Go back from {current} to {older}?"),
        format!(
            "{older} is the newest stable version and is older than {current}. It is downloaded now and installed when you restart or quit Dawsha."
        ),
        format!("Go back to {older}"),
        Kind::Primary,
        Msg::ConfirmGoBack,
        Msg::CancelGoBack,
    )
}
