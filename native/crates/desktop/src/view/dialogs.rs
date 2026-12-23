//! Dialogs over the window: closing a session, confirming a change to Claude Code's settings,
//! deleting a recording, switching or removing an account, and restarting into an update.
//! Each one names what it acts on in the message and on the button.

use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::{MoreMsg, STARTERS};
use crate::app::tabs::TabsMsg;
use crate::app::{App, Msg};
use crate::panel::{Confirm, RecordingDelete};
use crate::services::AccountOp;
use crate::settings_transfer::ImportPreview;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Verb};
use iced::widget::{column, row, Column};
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

pub(super) fn confirm_dialog<'a>(name: String, p: Palette) -> Element<'a, Msg> {
    ask(
        p,
        format!("Close {name}?"),
        format!("{name} is still running. Closing it ends the program and everything it started. This cannot be undone."),
        format!("Close {}", ui::fit_text(&name, 32)),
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
    let others = tabs.len() - 1;
    let noun = if others == 1 { "tab" } else { "tabs" };
    let names: Vec<&str> = tabs.iter().map(|&i| app.panes[i].name.as_str()).collect();
    Some(ask(
        p,
        format!("Close {name} and {others} other {noun}?"),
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

/// The available release's Download, release-page and Dismiss actions.
pub(super) fn update_offer_dialog(version: &str, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let release = format!("https://github.com/mfathy234/dawsha/releases/tag/native-v{version}");
    let body = ui::tc(
        &look,
        Role::Body,
        Ink::Text2,
        format!("Dawsha Native {version} is available."),
    );
    let card = ui::dialog_frame(
        &look,
        "Update available",
        body.into(),
        vec![
            ui::btn(&look, Kind::Ghost, "Dismiss")
                .on_press(Msg::DismissUpdate)
                .into(),
            ui::btn(&look, Kind::Default, "Open release page")
                .on_press(Msg::OpenExternal(release))
                .into(),
            ui::btn(&look, Kind::Primary, "Download")
                .on_press(Msg::DownloadUpdate)
                .into(),
        ],
    );
    ui::dialog_layer(&look, card)
}

/// Shows the selected export path and plain language setting changes.
pub(super) fn settings_import_dialog(preview: &ImportPreview, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut lines = Column::new().spacing(crate::ui::tokens::SP1);
    lines = lines.push(ui::t(
        &look,
        Role::Secondary,
        format!("File: {}", preview.path.display()),
    ));
    let heading = if preview.changed.is_empty() {
        "These settings already match."
    } else {
        "Settings that will change:"
    };
    lines = lines.push(ui::t(&look, Role::Body, heading));
    for line in &preview.lines {
        lines = lines.push(ui::t(&look, Role::Body, line.clone()));
    }
    let card = ui::dialog_frame(
        &look,
        "Preview settings import",
        lines.into(),
        vec![
            ui::btn(&look, Kind::Ghost, "Cancel")
                .on_press(Msg::CancelSettingsImport)
                .into(),
            ui::btn(&look, Kind::Primary, "Apply settings")
                .on_press(Msg::ApplySettingsImport)
                .into(),
        ],
    );
    ui::dialog_layer(&look, card)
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

/// The setup guide: a project folder, the agents, and a first session.
pub(super) fn setup_guide(app: &App, starter: Option<usize>, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let send = |message| Msg::SettingsScreen(SettingsMsg::More(message));
    let folder = app.settings.folder.as_deref();
    let present = |name: &str| {
        app.agent_versions
            .rows
            .iter()
            .find(|row| row.name == name)
            .and_then(|row| row.installed.clone())
    };
    let step = |title: &'static str, hint: String| {
        column![
            ui::t(&look, Role::Label, title),
            ui::t(&look, Role::Secondary, hint)
        ]
        .spacing(ui::tokens::SP1)
    };
    let project = step(
        "1. Add a project",
        folder.map_or_else(
            || "Pick a folder. Sessions you start open inside it.".to_string(),
            str::to_string,
        ),
    )
    .push(
        ui::btn(
            &look,
            if folder.is_some() {
                Kind::Default
            } else {
                Kind::Primary
            },
            if folder.is_some() {
                "Add another"
            } else {
                "Add project"
            },
        )
        .on_press(Msg::PickFolder),
    );
    let mut agents = step(
        "2. Your agents",
        if app.agent_versions.checking {
            "Checking installed agents…".to_string()
        } else {
            "Dawsha runs the agent CLIs you already use.".to_string()
        },
    );
    for (_, name) in FIRST_AGENTS {
        let trailing: Element<'_, Msg> = match present(name) {
            Some(version) => ui::t(&look, Role::Secondary, format!("Ready {version}")).into(),
            None if app.agent_versions.checking => ui::t(&look, Role::Secondary, "…").into(),
            None => ui::t(&look, Role::Secondary, "Not installed").into(),
        };
        agents = agents.push(ui::setting_row_flush(&look, name, None, trailing));
    }
    let (launcher, agent) = FIRST_AGENTS
        .into_iter()
        .find(|(_, name)| present(name).is_some())
        .unwrap_or(FIRST_AGENTS[0]);
    let mut chips = row![].spacing(ui::tokens::SP2);
    for (at, (label, _)) in STARTERS.iter().enumerate() {
        let picked = starter == Some(at);
        let chip = ui::btn(&look, Kind::Default, *label).size(ui::Size::Sm);
        let chip = if picked {
            chip.icon(ui::icons::CHECK)
        } else {
            chip
        };
        chips =
            chips.push(chip.on_press_maybe(
                folder.map(|_| send(MoreMsg::Guide(Some((!picked).then_some(at))))),
            ));
    }
    let start = step(
        "3. Start your first session",
        if folder.is_some() {
            "Pick a prompt to type for you, or start empty.".to_string()
        } else {
            "Add a project first.".to_string()
        },
    )
    .push(chips.wrap());
    let body = column![
        project,
        agents,
        start,
        ui::t(
            &look,
            Role::Secondary,
            "Tip: run dawsha . in any folder to open it here. Everything stays on this computer."
        ),
    ]
    .spacing(ui::tokens::SP4);
    let close = ui::btn(
        &look,
        Kind::Default,
        if folder.is_some() { "Done" } else { "Skip" },
    )
    .on_press(send(MoreMsg::Guide(None)));
    let go = ui::btn(&look, Kind::Primary, format!("Start {agent}")).on_press_maybe(
        (folder.is_some() && app.link.is_some()).then(|| send(MoreMsg::StartFirst(launcher))),
    );
    ui::dialog_layer(
        &look,
        ui::dialog_frame(
            &look,
            "Set up Dawsha",
            body.into(),
            vec![close.into(), go.into()],
        ),
    )
}

/// The agents the guide lists, each with its launcher.
const FIRST_AGENTS: [(usize, &str); 3] =
    [(1, "Claude Code"), (2, "Codex CLI"), (3, "Antigravity CLI")];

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
            format!("Switch to {}?", confirm.label),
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
    let (title, body, action, kind) = match confirm.op {
        AccountOp::Switch(_) => (
            format!("Switch to {label}?"),
            format!("Claude Code will use the saved login for {label} from now on. Dawsha saves the login it uses now first."),
            format!("Switch to {label}"),
            Kind::Primary,
        ),
        AccountOp::Remove(_) => (
            format!("Remove {label}?"),
            format!("Dawsha forgets the saved login for {label}. Claude Code keeps the login it uses now. This cannot be undone."),
            format!("Remove {label}"),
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
            format!("Sign in again as {name}?"),
            format!("Dawsha keeps your current login, then opens a new Claude tab to renew {name}'s saved login. Nothing is revoked. You can cancel to restore the current login."),
            format!("Sign in again as {name}"),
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

/// Confirms restarting into a ready update, naming its version on the message and on the button.
pub(super) fn update_dialog<'a>(version: &str, p: Palette) -> Element<'a, Msg> {
    ask(
        p,
        format!("Restart to update to {version}?"),
        format!(
            "Dawsha Native closes and installs {version}, then opens again. The installer stops the background service, so running sessions end; save any work in them first."
        ),
        format!("Install {version} and restart"),
        Kind::Primary,
        Msg::ConfirmRestartUpdate,
        Msg::CancelRestartUpdate,
    )
}
