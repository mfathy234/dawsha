//! Git checkout choices in the Files explorer.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::theme::Palette;
use crate::ui::{self, Look};
use iced::widget::column;
use iced::Element;

const FOLDER: usize = 28;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// Draws checkout rows and their refresh action.
pub(super) fn view(state: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![ui::group_header(
        &look,
        "Checkouts",
        vec![ui::icon_btn(
            &look,
            ui::icons::REFRESH,
            "Refresh checkouts",
            ui::IconSize::Sm,
            false,
            Some(act(FilesMsg::WorkspacesRefresh)),
        )]
    )]
    .spacing(ui::tokens::SP2);
    if let Some(error) = &state.workspaces.error {
        body = body.push(ui::error_block(
            &look,
            "Checkouts could not be loaded",
            error.clone(),
            None,
            Vec::new(),
        ));
    }
    if !state.workspaces.git && state.workspaces.error.is_none() {
        body = body.push(ui::empty_line(&look, "This folder is not a Git checkout."));
    }
    for entry in &state.workspaces.entries {
        let label = if entry.detached {
            format!(
                "Detached · {}",
                entry.head.chars().take(8).collect::<String>()
            )
        } else if entry.branch.is_empty() {
            "Folder · No Git branch".to_string()
        } else {
            entry.branch.clone()
        };
        let status = [
            entry.main.then_some("main checkout"),
            entry.unavailable.then_some("unavailable"),
            entry.locked.then_some("locked"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let folder = ui::dialog::shorten(&entry.folder, FOLDER);
        let where_it_is = if status.is_empty() {
            folder
        } else {
            format!("{status} · {folder}")
        };
        let item = ui::list_row(&look, label)
            .selected(state.folder.as_deref() == Some(entry.folder.as_str()))
            .secondary(where_it_is);
        body = body.push(if entry.unavailable {
            item
        } else {
            item.on_press(act(FilesMsg::WorkspaceSelect(entry.folder.clone())))
        });
    }
    ui::scroll(&look, body)
}
