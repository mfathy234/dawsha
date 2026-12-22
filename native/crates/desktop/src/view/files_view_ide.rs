//! The language server notice, the stale callers dialog and the workspace TypeScript prompt.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::ui::{self, Kind, Look, Role, Size};
use iced::widget::column;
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
    Some(ui::callout(
        look,
        ui::Severity::Warning,
        format!("The language server needs attention: {status}"),
        Some(action.into()),
    ))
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

fn hits(state: &FilesState, look: &Look) -> Element<'static, Msg> {
    let query = state.stale_callers_query.to_lowercase();
    let mut rows = Vec::new();
    for symbol in state
        .stale_callers
        .iter()
        .flat_map(|report| &report.symbols)
    {
        for hit in symbol
            .references
            .iter()
            .chain(symbol.implementations.iter())
        {
            if !query.is_empty()
                && !symbol.symbol.preview.to_lowercase().contains(&query)
                && !hit.path.to_lowercase().contains(&query)
                && !hit.preview.to_lowercase().contains(&query)
            {
                continue;
            }
            rows.push(
                ui::list_row(look, format!("{} · {}", symbol.symbol.preview, hit.path))
                    .secondary(format!("Line {} · {}", hit.line, hit.preview))
                    .on_press(Msg::Files(FilesMsg::StaleCallersOpen(
                        hit.path.clone(),
                        hit.line,
                    )))
                    .into(),
            );
        }
    }
    if rows.is_empty() {
        return ui::empty_line(
            look,
            if query.is_empty() {
                "No stale callers found."
            } else {
                "No stale callers match this search."
            },
        );
    }
    ui::scroll_fit(look, column(rows).spacing(ui::tokens::SP2), HITS_HEIGHT)
}
