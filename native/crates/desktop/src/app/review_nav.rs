//! Moving about an open review with the keyboard: which keys act and when, the line cursor and the threads.

use super::{App, Layout, Msg};
use crate::delivery_detail::{DetailPane, ThreadBlock};
use crate::delivery_review::{thread_id, ReviewMsg, Target, SCROLL_ID};
use crate::delivery_ui::DeliveryMsg;
use dawsha_devops::model::ReviewVote;
use iced::keyboard::{self, key::Named, Key};
use iced::widget::Id;
use iced::Task;

/// Whether something else is in front of the review, or the review cannot take an action now.
fn covered(app: &App, pane: &DetailPane) -> bool {
    let delivery = &app.delivery;
    let writing = pane.composer.is_some() || delivery.pr_tool.open;
    let asking = pane.confirm.is_some()
        || delivery.pr_choice.is_some()
        || delivery.item_choice.is_some()
        || super::dialog_keys::dismiss_message(app).is_some()
        || app.pr_watch.command_edit.is_some()
        || app.panel.accounts.confirm_add
        || app.panel.mcp.form.is_some()
        || app.panel.mcp.confirm_remove.is_some()
        || app.instructions.confirm_overwrite
        || app.instructions.confirm_discard
        || app.confirm_quit.is_some()
        || app.settings_import.is_some()
        || app.data_import.is_some()
        || app.catch_up.is_some()
        || app.update_offer_open;
    let open = app.show_settings
        || app.show_view_menu
        || app.show_folders
        || app.show_resume
        || app.show_new
        || app.show_more
        || app.clips.open
        || app.notes.open
        || app.font_menu.is_some()
        || app.sidebar.menu.is_some()
        || app.pr_watch.menu.is_some();
    pane.action_busy || writing || asking || open
}

/// A approves, C comments on the whole pull request, N and P go through the threads, the arrows walk the changed lines and
/// Enter comments on one.
pub(super) fn review_key(app: &App, event: &keyboard::Event) -> Option<Msg> {
    let pane = app.delivery.detail.as_ref()?;
    pane.view.as_ref()?;
    if app.layout != Layout::Delivery || covered(app, pane) {
        return None;
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    let message = match key {
        Key::Named(Named::ArrowUp) => ReviewMsg::MoveLine(-1),
        Key::Named(Named::ArrowDown) => ReviewMsg::MoveLine(1),
        Key::Named(Named::Enter) => ReviewMsg::CommentHere,
        Key::Character(letter) => match letter.as_str() {
            "a" => ReviewMsg::AskSubmit(ReviewVote::Approve),
            "c" => ReviewMsg::Compose(Target::Overall),
            "n" => ReviewMsg::StepThread(1),
            "p" => ReviewMsg::StepThread(-1),
            _ => return None,
        },
        Key::Named(_) | Key::Unidentified => return None,
    };
    Some(Msg::Delivery(DeliveryMsg::Review(message)))
}

/// Steps the cursor over the changed lines of the file shown, and keeps it roughly in view.
pub(super) fn move_line(app: &mut App, step: i32) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    let Some(file) = pane
        .view
        .as_ref()
        .and_then(|view| view.files.iter().find(|file| file.path == pane.selected))
    else {
        return Task::none();
    };
    let lines: Vec<_> = file.hunks.iter().flat_map(|hunk| &hunk.lines).collect();
    let changed: Vec<(usize, _)> = lines
        .iter()
        .enumerate()
        .filter_map(|(row, line)| Some((row, line.anchor(&file.path)?)))
        .collect();
    let Some(last) = changed.len().checked_sub(1) else {
        return Task::none();
    };
    let next = match changed
        .iter()
        .position(|(_, at)| Some(at) == pane.cursor.as_ref())
    {
        Some(at) if step < 0 => at.saturating_sub(1),
        Some(at) => (at + 1).min(last),
        None => 0,
    };
    let (row, at) = changed[next].clone();
    pane.cursor = Some(at);
    let y = row as f32 / lines.len().saturating_sub(1).max(1) as f32;
    iced::widget::operation::snap_to(
        Id::new(SCROLL_ID),
        iced::widget::scrollable::RelativeOffset { x: 0.0, y },
    )
}

/// Goes to the next or previous thread, in the order of the files and their lines, wrapping round.
pub(super) fn step_thread(app: &mut App, step: i32) -> Task<Msg> {
    let Some(pane) = app.delivery.detail.as_mut() else {
        return Task::none();
    };
    let Some(view) = pane.view.as_ref() else {
        return Task::none();
    };
    // A thread on no file comes first.
    let place = |thread: &ThreadBlock| {
        let anchor = thread.anchor.as_ref();
        let file = anchor.and_then(|at| view.files.iter().position(|file| file.path == at.path));
        (file.map_or(0, |at| at + 1), anchor.map_or(0, |at| at.line))
    };
    let mut threads: Vec<&ThreadBlock> = view.threads.iter().collect();
    threads.sort_by_key(|thread| place(thread));
    let count = threads.len();
    if count == 0 {
        return Task::none();
    }
    let current = threads
        .iter()
        .position(|thread| Some(&thread.id) == pane.thread.as_ref());
    let next = match current {
        Some(at) if step < 0 => (at + count - 1) % count,
        Some(at) => (at + 1) % count,
        None if step < 0 => count - 1,
        None => 0,
    };
    let thread = threads[next];
    if let Some(at) = thread.anchor.as_ref() {
        if view.files.iter().any(|file| file.path == at.path) {
            pane.selected = at.path.clone();
            pane.cursor = None;
        }
    }
    pane.thread = Some(thread.id.clone());
    pane.collapsed.remove(&thread.id);
    let reveal = crate::ui::reveal::Reveal::new(Id::new(SCROLL_ID), thread_id(&thread.id));
    iced::advanced::widget::operate(reveal).then(|y| {
        iced::widget::operation::scroll_to(
            Id::new(SCROLL_ID),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    })
}
