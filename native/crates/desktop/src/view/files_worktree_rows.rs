//! The branch menu's Worktrees group: the project's checkouts, switched between with one click.

use super::{act, pick, ROW};
use crate::app::{App, Msg};
use crate::files_ui::{CheckoutEntry, FilesMsg};
use crate::ui::{self, Ink, Look, Role};
use crate::view::files_explorer;
use iced::alignment::Vertical;
use iced::widget::{container, row, Space};
use iced::{Element, Length};

/// The group's heading and rows that hold `needle`; nothing for a project with one checkout.
pub(super) fn group<'a>(app: &App, look: &Look, needle: &str) -> Vec<Element<'a, Msg>> {
    let trees = &app.files.workspaces.entries;
    let listed: Vec<&CheckoutEntry> = trees
        .iter()
        .filter(|entry| {
            entry.branch.to_lowercase().contains(needle)
                || entry.folder.to_lowercase().contains(needle)
        })
        .collect();
    if trees.len() < 2 || listed.is_empty() {
        return Vec::new();
    }
    let main = trees
        .iter()
        .find(|entry| entry.main)
        .map(|entry| files_explorer::folder_name(&entry.folder))
        .unwrap_or_default();
    let mut rows = vec![ui::menu_group(look, "Worktrees")];
    rows.extend(
        listed
            .into_iter()
            .map(|entry| worktree_row(app, look, entry, &main)),
    );
    rows
}

/// One worktree: its branch, its folder, a dot when it has changes and a tick on the open one.
fn worktree_row<'a>(app: &App, look: &Look, entry: &CheckoutEntry, main: &str) -> Element<'a, Msg> {
    let open = app.files.is_folder(&entry.folder);
    let branch = if entry.detached {
        format!(
            "detached {}",
            entry.head.chars().take(7).collect::<String>()
        )
    } else {
        entry.branch.clone()
    };
    let folder = if entry.unavailable {
        "unavailable".to_string()
    } else if entry.main {
        "main checkout".to_string()
    } else {
        // Sibling folders repeat the project's name; what follows it tells them apart.
        let name = files_explorer::folder_name(&entry.folder);
        name.strip_prefix(main)
            .map(|rest| rest.trim_start_matches(['-', '_', '.']))
            .filter(|rest| !rest.is_empty() && !main.is_empty())
            .map_or_else(|| name.clone(), str::to_string)
    };
    let changed = app.files.workspaces.changed.contains(&entry.folder);
    let ink = if entry.unavailable {
        Ink::Text3
    } else {
        Ink::Text
    };
    let mut content = row![
        container(ui::fit_line(
            look,
            Role::Body,
            ink,
            format!("\u{200E}{branch}")
        ))
        .width(Length::FillPortion(3))
        .clip(true),
        container(ui::fit_line(look, Role::Secondary, Ink::Text3, folder))
            .width(Length::FillPortion(2))
            .align_x(iced::alignment::Horizontal::Right)
            .clip(true),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    content = content.push(
        container(if changed {
            ui::inventory::status_dot(look, Ink::Needs, false)
        } else {
            Space::new().into()
        })
        .width(Length::Fixed(8.0)),
    );
    content = content.push(if open {
        ui::icon_sized(ui::icons::CHECK, ui::tokens::ICON_SM, look.p.text2)
    } else {
        Space::new()
            .width(Length::Fixed(ui::tokens::ICON_SM))
            .into()
    });
    let message = if open || entry.unavailable {
        act(FilesMsg::MenusClose)
    } else {
        pick(FilesMsg::WorkspaceSelect(entry.folder.clone()))
    };
    ui::menu::menu_face(look, content, ROW, open, message)
}
