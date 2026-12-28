//! What changes the cards of Home: add, remove, move, resize and presets, the question before a card or an
//! arrangement is replaced, Undo, and the keys that do the same while Home is customized.

use super::prefs::{change_settings, save_now};
use super::{update, HomeBoardMsg, Msg};
use crate::app::App;
use crate::home_data::{HomeAsk, HomeUndo};
use crate::home_layout::{preset, widget_info, widget_title, HomeLayout};
use iced::keyboard::{self, key::Named, Key};
use iced::Task;
use std::time::{Duration, Instant};

/// How long Undo stays on screen.
const UNDO_FOR: Duration = Duration::from_secs(8);

fn title(app: &App, id: &str) -> String {
    widget_info(id)
        .map_or("Card", |_| widget_title(id, app.settings.pip.who))
        .to_string()
}

/// Offers to take back a change from `before`; repeated changes of the same kind go back to the first.
fn remember(app: &mut App, text: String, before: HomeLayout) {
    if before == app.settings.home_layout {
        return;
    }
    let before = match app.home.board.undo.take() {
        Some(last) if last.text == text => last.before,
        _ => before,
    };
    app.home.board.undo = Some(HomeUndo {
        text,
        before,
        until: Instant::now() + UNDO_FOR,
    });
}

fn replace(app: &mut App, text: String, next: impl FnOnce(&HomeLayout) -> HomeLayout) {
    let before = app.settings.home_layout.clone();
    change_settings(app, |settings| {
        settings.home_layout = next(&settings.home_layout);
    });
    remember(app, text, before);
}

fn confirmed(app: &mut App) {
    match app.home.board.ask.take() {
        Some(HomeAsk::Reset) => replace(app, "Layout reset".to_string(), |layout| HomeLayout {
            open_on_start: layout.open_on_start,
            ..HomeLayout::default()
        }),
        Some(HomeAsk::Remove(id)) => {
            if app.home.board.selected == Some(id) {
                app.home.board.selected = None;
            }
            let name = title(app, id);
            replace(app, format!("{name} removed"), |layout| layout.without(id));
        }
        Some(HomeAsk::Preset(id)) => {
            let name = preset(id).map_or("New", |preset| preset.title);
            app.home.board.selected = None;
            replace(app, format!("{name} layout"), |layout| {
                layout.with_preset(id)
            });
        }
        None => {}
    }
}

/// Saves what a drag or a resize left and offers to undo it.
fn let_go(app: &mut App, id: &str, what: &str) {
    save_now(app);
    if let Some(before) = app.home.board.before.take() {
        let name = title(app, id);
        remember(app, format!("{name} {what}"), before);
    }
}

fn pick_next(app: &mut App, by: i32) {
    // The hero's parts have no place or size of their own to change.
    let known = app.settings.home_layout.below_hero().known();
    let count = known.len() as i32;
    if count == 0 {
        app.home.board.selected = None;
        return;
    }
    let at = app
        .home
        .board
        .selected
        .and_then(|id| known.iter().position(|item| *item == id));
    let next = match at {
        Some(at) => (at as i32 + by).rem_euclid(count),
        None if by < 0 => count - 1,
        None => 0,
    };
    app.home.board.selected = Some(known[next as usize]);
}

pub(super) fn arrange(app: &mut App, message: HomeBoardMsg) {
    match message {
        HomeBoardMsg::Customize(on) => {
            app.home.board.editing = on;
            app.home.board.dragged = None;
            app.home.board.resizing = None;
            app.home.board.before = None;
            app.home.board.selected = None;
        }
        HomeBoardMsg::Reset => app.home.board.ask = Some(HomeAsk::Reset),
        HomeBoardMsg::Preset(id) => {
            if app.settings.home_layout.with_preset(id) != app.settings.home_layout {
                app.home.board.ask = Some(HomeAsk::Preset(id));
            }
        }
        HomeBoardMsg::Remove(id) => app.home.board.ask = Some(HomeAsk::Remove(id)),
        HomeBoardMsg::ConfirmAsk => confirmed(app),
        HomeBoardMsg::CancelAsk => app.home.board.ask = None,
        HomeBoardMsg::Undo => {
            if let Some(undo) = app.home.board.undo.take() {
                change_settings(app, |settings| {
                    settings.home_layout = HomeLayout {
                        open_on_start: settings.home_layout.open_on_start,
                        away: settings.home_layout.away,
                        ..undo.before
                    };
                });
            }
        }
        HomeBoardMsg::DismissUndo => app.home.board.undo = None,
        HomeBoardMsg::Add(id) => change_settings(app, |settings| {
            settings.home_layout = settings.home_layout.with(id);
        }),
        HomeBoardMsg::ResizeStart(id) => {
            app.home.board.before = Some(app.settings.home_layout.clone());
            app.home.board.resizing = app
                .settings
                .home_layout
                .widgets
                .iter()
                .find(|item| item.id == id)
                .map(|item| (item.id.clone(), item.w, item.h));
        }
        HomeBoardMsg::ResizeBy(columns, rows) => {
            if let Some((id, w, h)) = app.home.board.resizing.clone() {
                // Shown at once and saved when the corner is let go.
                app.settings.home_layout = app.settings.home_layout.resized(
                    &id,
                    i32::from(w) + columns,
                    i32::from(h) + rows,
                );
            }
        }
        HomeBoardMsg::ResizeEnd => {
            if let Some((id, ..)) = app.home.board.resizing.take() {
                let_go(app, &id, "resized");
            }
        }
        HomeBoardMsg::Drag(id) => {
            app.home.board.before = Some(app.settings.home_layout.clone());
            app.home.board.dragged = Some(id.to_string());
        }
        HomeBoardMsg::Over(id) => {
            if let Some(dragged) = app.home.board.dragged.clone() {
                // The new order is shown at once and saved when the card is let go.
                app.settings.home_layout = app.settings.home_layout.moved(&dragged, id);
            }
        }
        HomeBoardMsg::Drop => {
            if let Some(id) = app.home.board.dragged.take() {
                app.home.board.resizing = None;
                let_go(app, &id, "moved");
            } else if let Some((id, ..)) = app.home.board.resizing.take() {
                let_go(app, &id, "resized");
            }
        }
        HomeBoardMsg::Select(by) => pick_next(app, by),
        HomeBoardMsg::Deselect => app.home.board.selected = None,
        HomeBoardMsg::Step(by) => {
            if let Some(id) = app.home.board.selected {
                let name = title(app, id);
                replace(app, format!("{name} moved"), |layout| {
                    layout.stepped(id, by)
                });
            }
        }
        HomeBoardMsg::Grow(columns, rows) => {
            if let Some(id) = app.home.board.selected {
                let name = title(app, id);
                replace(app, format!("{name} resized"), |layout| {
                    match layout.widgets.iter().find(|item| item.id == id) {
                        Some(item) => layout.resized(
                            id,
                            i32::from(item.w) + columns,
                            i32::from(item.h) + rows,
                        ),
                        None => layout.clone(),
                    }
                });
            }
        }
        _ => {}
    }
}

/// While Home is customized: Tab picks a card, the arrows move it, Shift with the arrows resizes it, Home and End
/// send it to the ends and Escape lets it go, then leaves Customize.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let care = &app.sidebar.care;
    if !app.home.board.editing
        || care.renaming.is_some()
        || care.dialog.is_some()
        || app.sidebar.project_care.dialog.is_some()
    {
        return None;
    }
    let keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.command() {
        return None;
    }
    let picked = app.home.board.selected.is_some();
    let resize = modifiers.shift();
    let message = match named {
        Named::Tab => HomeBoardMsg::Select(if resize { -1 } else { 1 }),
        Named::Escape if picked => HomeBoardMsg::Deselect,
        Named::Escape => HomeBoardMsg::Customize(false),
        Named::ArrowLeft if picked && resize => HomeBoardMsg::Grow(-1, 0),
        Named::ArrowRight if picked && resize => HomeBoardMsg::Grow(1, 0),
        Named::ArrowUp if picked && resize => HomeBoardMsg::Grow(0, -1),
        Named::ArrowDown if picked && resize => HomeBoardMsg::Grow(0, 1),
        Named::ArrowLeft | Named::ArrowUp if picked => HomeBoardMsg::Step(-1),
        Named::ArrowRight | Named::ArrowDown if picked => HomeBoardMsg::Step(1),
        Named::Home if picked => HomeBoardMsg::Step(-100),
        Named::End if picked => HomeBoardMsg::Step(100),
        _ => return None,
    };
    Some(update(app, Msg::HomeBoard(message)))
}
