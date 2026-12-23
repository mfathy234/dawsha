//! The Board's keys: an open filter menu takes letters and arrows; "/" jumps to the search, the arrows walk the rows, Tab reaches "Start a session" and Enter
//! presses what the keyboard stands on. A key a field used never gets here.

use iced::keyboard::{self, key::Named, Key};
use iced::widget::{operation, Id};
use iced::Task;

use super::{dialog_keys, update, App, Layout, Msg};
use crate::team_board_saved::{menu_step, MenuKey};
use crate::team_board_ui::{
    row_order, view_model, BoardTab, RowKey, TeamBoardMsg as Bm, SCROLL_ID, SEARCH_ID,
};

/// Whether something in front of a page has the keyboard.
pub(super) fn covered(app: &App) -> bool {
    dialog_keys::dismiss_message(app).is_some()
        || app.keyboard.wants_all_keys()
        || app.delivery.item_choice.is_some()
        || app.show_settings
        || app.show_view_menu
        || app.show_folders
        || app.show_resume
        || app.show_new
        || app.show_more
        || app.clips.open
        || app.notes.open
        || app.font_menu.is_some()
        || app.pr_watch.menu.is_some()
        || app.confirm_quit.is_some()
        || app.settings_import.is_some()
        || app.data_import.is_some()
        || app.catch_up.is_some()
        || app.update_offer_open
}

/// The task for a key the Board uses, or None when the key is not the Board's.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    if app.layout != Layout::TeamBoard || covered(app) {
        return None;
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    if app.team_board.open_pill.is_some() {
        return menu_key(app, key);
    }
    match key {
        Key::Character(letter) if letter.as_str() == "/" => {
            Some(operation::focus(Id::new(SEARCH_ID)))
        }
        Key::Named(Named::ArrowDown) => Some(step(app, 1)),
        Key::Named(Named::ArrowUp) => Some(step(app, -1)),
        Key::Named(Named::Tab) => tab(app, modifiers.shift()),
        Key::Named(Named::Enter) => enter(app),
        _ => None,
    }
}

/// The keys of an open filter menu: letters and arrows move its highlight, Enter picks it.
fn menu_key(app: &mut App, key: &Key) -> Option<Task<Msg>> {
    let (list, chosen, change) = crate::view::team_board_filters::open_filter(app)?;
    let current = app
        .team_board
        .menu_at
        .or_else(|| list.iter().position(|(value, _)| *value == chosen))
        .unwrap_or(0);
    let step = match key {
        Key::Named(Named::Enter) => {
            let value = list.get(current)?.0.clone();
            return Some(update(app, Msg::TeamBoard(change(value))));
        }
        Key::Named(Named::Home) => MenuKey::First,
        Key::Named(Named::End) => MenuKey::Last,
        Key::Named(Named::ArrowUp) => MenuKey::Up,
        Key::Named(Named::ArrowDown) => MenuKey::Down,
        Key::Character(text) => MenuKey::Letter(text.chars().next()?),
        _ => return None,
    };
    let labels: Vec<&str> = list.iter().map(|(_, label)| label.as_str()).collect();
    let Some(next) = menu_step(&labels, current, step) else {
        return Some(Task::none());
    };
    app.team_board.menu_at = Some(next);
    Some(crate::view::team_board_filters::show_menu_entry(next))
}

fn rows(app: &App) -> Vec<RowKey> {
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    row_order(&app.team_board, &model)
}

fn step(app: &mut App, by: i32) -> Task<Msg> {
    let rows = rows(app);
    let Some(current) = crate::team_board_rows::current_row(&app.team_board, &rows) else {
        return Task::none();
    };
    let at = rows.iter().position(|row| *row == current).unwrap_or(0);
    let next = if by < 0 {
        at.saturating_sub(1)
    } else {
        (at + 1).min(rows.len().saturating_sub(1))
    };
    app.team_board.selected = rows.get(next).cloned();
    app.team_board.start_focus = false;
    let Some(row) = rows.get(next) else {
        return Task::none();
    };
    let reveal = crate::ui::reveal::Reveal::new(Id::new(SCROLL_ID), row.id_of());
    iced::advanced::widget::operate(reveal).then(|y| {
        operation::scroll_to(
            Id::new(SCROLL_ID),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    })
}

/// Tab goes from a story or task row to its "Start a session", and back.
fn tab(app: &mut App, back: bool) -> Option<Task<Msg>> {
    if app.team_board.tab != BoardTab::Items || rows(app).is_empty() {
        return None;
    }
    app.team_board.start_focus = !back && !app.team_board.start_focus;
    Some(Task::none())
}

fn enter(app: &mut App) -> Option<Task<Msg>> {
    let rows = rows(app);
    let row = crate::team_board_rows::current_row(&app.team_board, &rows)?;
    let (project_id, id) = (row.project.clone(), row.id);
    let message = if !row.item {
        Bm::OpenPullRequest { project_id, id }
    } else if app.team_board.start_focus {
        Bm::StartItem { project_id, id }
    } else {
        Bm::Lookup { project_id, id }
    };
    Some(update(app, Msg::TeamBoard(message)))
}
