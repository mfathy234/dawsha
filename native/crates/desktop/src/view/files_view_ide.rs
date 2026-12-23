//! The language server notice, the stale callers dialog and the workspace TypeScript prompt.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::ui::{self, Kind, Look, Role, Size};
use dawsha_lsp::stale_callers::{StaleCaller, StaleReason, StaleReport};
use iced::widget::{column, container};
use iced::Element;

const HITS_HEIGHT: f32 = 420.0;

/// The notice over the editor when the language server stopped or is missing.
pub(super) fn server_notice(state: &FilesState, look: &Look) -> Option<Element<'static, Msg>> {
    let folder = state.folder.as_ref()?;
    let path = state.active_path()?;
    let status = state.language_status.as_deref()?;
    if status != "Stopped" && status != "No language server" {
        return None;
    }
    let action = if state.language_can_install {
        ui::btn(look, Kind::Primary, "Install")
            .on_press(Msg::Files(FilesMsg::NavigationInstall(folder.clone())))
    } else {
        ui::btn(look, Kind::Default, "Restart").on_press(Msg::Files(FilesMsg::NavigationRestart(
            folder.clone(),
            path.to_string(),
        )))
    };
    let notice = ui::callout(
        look,
        ui::Severity::Warning,
        format!("The language server needs attention: {status}"),
        Some(action.into()),
    );
    // Clear of the editor's edges, so its round corners do not touch them.
    Some(container(notice).padding(ui::tokens::SP2).into())
}

/// The status bar's switch between the project's TypeScript and the bundled one. A narrow window
/// names only the server the press would switch to.
pub(in crate::view) fn typescript_switch(
    state: &FilesState,
    look: &Look,
    narrow: bool,
) -> Option<Element<'static, Msg>> {
    let status = state.workspace_typescript.as_ref()?;
    let folder = state.folder.clone()?;
    let (label, press) = if state.workspace_typescript_action.is_some() {
        ("Switching TypeScript server", None)
    } else if status.approved {
        let off = FilesMsg::NavigationWorkspaceTypescriptChoose(folder, false);
        let words = if narrow {
            "Bundled TypeScript"
        } else {
            "Use the bundled TypeScript"
        };
        (words, Some(Msg::Files(off)))
    } else {
        let ask = FilesMsg::NavigationWorkspaceTypescriptPrompt(true);
        let words = if narrow {
            "Workspace TypeScript"
        } else {
            "Use this workspace's TypeScript"
        };
        (words, Some(Msg::Files(ask)))
    };
    let button = ui::btn(look, Kind::Ghost, label)
        .size(Size::Xs)
        .on_press_maybe(press);
    Some(ui::tip_on(look, button, status.path.clone()))
}

/// Puts whichever of the two dialogs is open over the whole screen.
/// Whether [`with_dialogs`] draws one.
pub(super) fn has_dialog(state: &FilesState) -> bool {
    state.stale_callers_request.is_some()
        || state.stale_callers.is_some()
        || (state.workspace_typescript_prompt.is_some() && state.workspace_typescript.is_some())
}

pub(super) fn with_dialogs<'a>(
    state: &FilesState,
    look: &Look,
    screen: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let screen = if state.stale_callers_request.is_some() || state.stale_callers.is_some() {
        ui::modal(
            look,
            screen,
            stale_callers_dialog(state, look),
            Msg::Files(FilesMsg::StaleCallersCancel),
        )
    } else {
        screen
    };
    match (
        state.workspace_typescript_prompt.as_ref(),
        state.workspace_typescript.as_ref(),
    ) {
        (Some(folder), Some(status)) => {
            let cancel = Msg::Files(FilesMsg::NavigationWorkspaceTypescriptPrompt(false));
            let dialog = typescript_prompt(look, folder, &status.path, cancel.clone());
            ui::modal(look, screen, dialog, cancel)
        }
        _ => screen,
    }
}

fn typescript_prompt(look: &Look, folder: &str, path: &str, cancel: Msg) -> Element<'static, Msg> {
    let body = column![
        ui::t(
            look,
            Role::Body,
            "The language server will run code from this project. Continue only if you trust it."
        ),
        ui::t(look, Role::MonoSm, path.to_string()),
    ]
    .spacing(ui::tokens::SP2);
    let run = FilesMsg::NavigationWorkspaceTypescriptChoose(folder.to_string(), true);
    ui::dialog_frame(
        look,
        "Use this workspace's TypeScript?",
        body.into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(cancel)
                .into(),
            ui::btn(look, Kind::Primary, "Run it")
                .on_press(Msg::Files(run))
                .into(),
        ],
    )
}

fn stale_callers_dialog(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let search = ui::field(
        look,
        "Search stale callers",
        state.stale_callers_query.clone(),
    )
    .on_input(|query| Msg::Files(FilesMsg::StaleCallersSearch(query)));
    let mut body = column![search].spacing(ui::tokens::SP2);
    if state.stale_callers_request.is_some() {
        body = body.push(ui::loading(look, "Finding stale callers..."));
    } else if state.stale_callers.is_some() {
        body = body.push(hits(state, look));
    }
    ui::dialog_frame(
        look,
        "Stale callers",
        body.into(),
        vec![ui::btn(look, Kind::Default, "Close")
            .on_press(Msg::Files(FilesMsg::StaleCallersCancel))
            .into()],
    )
}

/// The changed function a group of callers belongs to, short and on one line.
fn group_name(entry: &StaleCaller) -> String {
    let words: Vec<&str> = entry.symbol.preview.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(60).collect();
    let name = if name.is_empty() {
        "changed symbol".to_string()
    } else {
        name
    };
    if entry.engine == "name" {
        format!("{name} (best guesses by name)")
    } else {
        name
    }
}

/// Why the list may be short, or None when the scan finished.
fn early_note(report: &StaleReport) -> Option<String> {
    if !report.stopped_early {
        return None;
    }
    let scanned = report.scanned;
    Some(if report.reason == Some(StaleReason::Timeout) {
        format!(
            "Stopped after {scanned} changed symbols because it took too long. There may be more."
        )
    } else {
        format!("Looked at the first {scanned} changed symbols. There may be more.")
    })
}

fn hits(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let query = state.stale_callers_query.to_lowercase();
    let Some(report) = state.stale_callers.as_ref() else {
        return column![].into();
    };
    let mut rows: Vec<Element<'static, Msg>> = Vec::new();
    for entry in &report.symbols {
        let group = group_name(entry);
        let has = |text: &str| text.to_lowercase().contains(&query);
        let mut found = entry
            .references
            .iter()
            .chain(entry.implementations.iter())
            .filter(|hit| has(&group) || has(&hit.path) || has(&hit.preview))
            .peekable();
        if found.peek().is_some() {
            rows.push(ui::group_header(look, group.clone(), Vec::new()));
        }
        for hit in found {
            rows.push(
                ui::list_row(look, hit.preview.trim().to_string())
                    .light()
                    .secondary(format!("{}:{}", hit.path, hit.line))
                    .on_press(Msg::Files(FilesMsg::StaleCallersOpen(
                        hit.path.clone(),
                        hit.line,
                    )))
                    .into(),
            );
        }
    }
    let list = if rows.is_empty() {
        ui::empty_line(
            look,
            if query.is_empty() {
                "No stale callers found."
            } else {
                "No stale callers match this search."
            },
        )
    } else {
        ui::scroll_fit(look, column(rows), HITS_HEIGHT)
    };
    let mut body = column![list].spacing(ui::tokens::SP2);
    if let Some(note) = early_note(report) {
        body = body.push(ui::empty_line(look, note));
    }
    body.into()
}
