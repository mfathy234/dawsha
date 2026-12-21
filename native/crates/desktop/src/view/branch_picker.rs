//! The branch picker of "In a new worktree": a search box over the folder's branches, the new name typed when it is not one,
//! and Cancel. The rules are in `worktree_picker`; this module only draws them and sends the person's choice.

use super::dialogs::modal;
use super::widgets::{bold, control, primary};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::worktree_picker::{branch_name_problem, pick_rows, BranchMsg, PickRow};
use iced::widget::{button, column, row, scrollable, text, text_input, Column, Space};
use iced::{Element, Length, Padding};

const TITLE: &str = "Start in a new worktree";
const PLACEHOLDER: &str = "Pick a branch, or type a new name";

fn act(message: BranchMsg) -> Msg {
    Msg::BranchPicker(message)
}

fn row_button(row: &PickRow, p: Palette) -> Element<'static, Msg> {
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
    button(
        row![
            text(label).size(13).color(p.text).width(Length::Fill),
            text(hint).size(11).color(p.text3),
        ]
        .spacing(10),
    )
    .padding(Padding::from([5.0, 10.0]))
    .width(Length::Fill)
    .style(move |_, status| control(p, status, false))
    .on_press(act(BranchMsg::Pick(row.clone())))
    .into()
}

fn rows_body(rows: &[PickRow], query: &str, p: Palette) -> Element<'static, Msg> {
    if rows.is_empty() {
        let note = branch_name_problem(query.trim())
            .unwrap_or("No branch matches. Type a name to make a new one.");
        return text(note).size(12).color(p.text2).into();
    }
    scrollable(Column::with_children(rows.iter().map(|row| row_button(row, p))).spacing(4))
        .height(Length::Shrink)
        .into()
}

/// The picker over the window, while it is open.
pub(super) fn branch_picker(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let picker = app.branch_picker.as_ref()?;
    let rows = pick_rows(&picker.list, &picker.query);
    let existing = rows
        .iter()
        .find(|item| matches!(item, PickRow::Existing { .. }))
        .cloned();
    let search = text_input(PLACEHOLDER, &picker.query)
        .on_input(|value| act(BranchMsg::Query(value)))
        .on_submit_maybe(
            rows.first()
                .cloned()
                .map(|first| act(BranchMsg::Pick(first))),
        )
        .size(13)
        .padding(Padding::from([6.0, 10.0]));
    let card = column![
        text(TITLE).size(16).font(bold()).color(p.text),
        text(picker.folder.clone()).size(11).color(p.text3),
        search,
        rows_body(&rows, &picker.query, p),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(act(BranchMsg::Cancel)),
            button(text("Make worktree").size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| primary(p, status))
                .on_press_maybe(
                    rows.first()
                        .cloned()
                        .map(|first| act(BranchMsg::Pick(first)))
                ),
            button(text("Use existing branch").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press_maybe(existing.map(|item| act(BranchMsg::UseExisting(item)))),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(460.0));
    Some(modal(card, p))
}
