//! The branch picker of "In a new worktree": a search box over the folder's branches, the new name typed when it is not one,
//! and Cancel. The rules are in `worktree_picker`; this module only draws them and sends the person's choice.

use super::dialogs::modal;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Kind, Lead, Look, Role, Tone};
use crate::worktree_picker::{branch_name_problem, pick_rows, BranchMsg, PickRow};
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length};

const TITLE: &str = "Start in a new worktree";
const PLACEHOLDER: &str = "Pick a branch, or type a new name";
/// One branch's row, the most the list takes, and what the dialog and its margin need around it.
const ROW: f32 = 42.0;
const LIST_HEIGHT: f32 = 320.0;
const CHROME: f32 = 300.0;

fn act(message: BranchMsg) -> Msg {
    Msg::BranchPicker(message)
}

fn row_button(row: &PickRow, look: &Look) -> Element<'static, Msg> {
    let (label, hint) = match row {
        PickRow::Existing {
            name,
            current,
            remote,
        } => {
            let hint = if *current {
                "current"
            } else if *remote {
                "remote"
            } else {
                "branch"
            };
            (name.clone(), hint)
        }
        PickRow::New(name) => (format!("New branch {name}"), "new"),
    };
    let tone = if hint == "new" {
        Tone::Accent
    } else {
        Tone::Muted
    };
    ui::list_row(look, label)
        .lead(Lead::Icon(icons::BRANCH))
        .trailing(ui::chip(look, tone, hint).size(ui::ChipSize::Sm))
        .on_press(act(BranchMsg::Pick(row.clone())))
        .into()
}

fn rows_body(rows: &[PickRow], query: &str, look: &Look, room: f32) -> Element<'static, Msg> {
    if rows.is_empty() {
        let note = branch_name_problem(query.trim())
            .unwrap_or("No branch matches. Type a name to make a new one.");
        return ui::tc(look, Role::Secondary, Ink::Text2, note).into();
    }
    let list = ui::scroll(
        look,
        Column::with_children(rows.iter().map(|row| row_button(row, look))).spacing(2),
    );
    // A short window scrolls the branches, so the dialog's buttons and corners stay inside it.
    let height = (rows.len() as f32 * ROW).min(LIST_HEIGHT).min(room);
    container(list).height(Length::Fixed(height)).into()
}

/// The picker over the window, while it is open.
pub(super) fn branch_picker(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let picker = app.branch_picker.as_ref()?;
    let rows = pick_rows(&picker.list, &picker.query);
    let existing = rows
        .iter()
        .find(|item| matches!(item, PickRow::Existing { .. }))
        .cloned();
    let look = Look::new(p);
    let first = rows
        .first()
        .cloned()
        .map(|first| act(BranchMsg::Pick(first)));
    let mut search = ui::field(&look, PLACEHOLDER, &picker.query)
        .search()
        .on_input(|value| act(BranchMsg::Query(value)));
    if let Some(message) = first.clone() {
        search = search.on_submit(message);
    }
    // On one line, and cut at its start: a long path would run out of the dialog.
    let room = ui::tokens::DIALOG - 2.0 * ui::tokens::SP6;
    let folder = picker.folder.replace('\\', "/");
    let folder = ui::shorten_folder(&folder, room, Role::Secondary)
        .replace('/', std::path::MAIN_SEPARATOR_STR);
    let card = column![
        ui::tc(&look, Role::DialogTitle, Ink::Text, TITLE),
        ui::line(&look, Role::Secondary, Ink::Text3, folder),
        search,
        rows_body(&rows, &picker.query, &look, app.window.height - CHROME),
        row![
            Space::new().width(Length::Fill),
            ui::btn(&look, Kind::Ghost, "Cancel").on_press(act(BranchMsg::Cancel)),
            ui::btn(&look, Kind::Default, "Use existing branch")
                .on_press_maybe(existing.map(|item| act(BranchMsg::UseExisting(item)))),
            ui::btn(&look, Kind::Primary, "Make worktree").on_press_maybe(first),
        ]
        .spacing(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP3);
    Some(modal(card, p))
}
