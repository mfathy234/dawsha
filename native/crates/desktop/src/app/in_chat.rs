//! The In this chat tab's presses: the row menus, the order of the cards and "Continue in a new
//! session".

use super::{App, Msg, LAUNCHERS};
use crate::panel::{ChatCard, InChatMsg, RowAction};
use iced::widget::text_editor;
use iced::Task;

pub const CONTINUE_ID: &str = "in-chat-continue";

/// The message being edited before the new session starts.
#[derive(Debug)]
pub struct Continue {
    pub message: text_editor::Content,
    pub launcher: usize,
    pub folder: String,
    pub error: Option<String>,
}

/// Hands the tab what Settings say about its looks.
pub(super) fn sync_looks(app: &mut App) {
    app.panel.session.ui.compact = app.settings.more.compact_inventory;
    app.panel.session.ui.live = app.settings.more.live_activity_motion;
}

fn run(app: &mut App, action: RowAction) -> Task<Msg> {
    match action {
        RowAction::Move(card, step) => return update(app, InChatMsg::Move(card, step)),
        RowAction::ResetOrder => return update(app, InChatMsg::ResetOrder),
        RowAction::Density(compact) => {
            super::change_settings(app, |s| s.more.compact_inventory = compact);
            sync_looks(app);
        }
        RowAction::Copy(text) => return super::clips::copied(app, text),
        RowAction::Browser(url) => return super::update(app, Msg::OpenExternal(url)),
        RowAction::AddToPrompt(path) => {
            let index = app.focused;
            if let Err(why) = super::pr_watch::insert_into_pane(app, index, &format!("@{path} ")) {
                app.status = why;
            }
        }
        RowAction::OpenInFiles(folder, path) => {
            app.files.set_folder(Some(folder));
            let shown = super::update(app, Msg::SetLayout(super::Layout::Files));
            let file = crate::files_ui::FilesMsg::OpenAt(path, None, None);
            let open = super::update(app, Msg::Files(file));
            return Task::batch([shown, open]);
        }
    }
    Task::none()
}

fn open_continue(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.panes.get(app.focused) else {
        return Task::none();
    };
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .unwrap_or_default();
    let kind = pane.kind;
    let Some(launcher) = LAUNCHERS
        .iter()
        .position(|(each, _, _)| *each == kind && *each != crate::pane::Kind::Shell)
    else {
        return Task::none();
    };
    if folder.is_empty() || !dawsha_core::local_path::is_local(std::path::Path::new(&folder)) {
        app.status = "A new session cannot start in this folder.".to_owned();
        return Task::none();
    }
    let text = crate::inventory_handoff::build(&app.panel.session.inventory, kind.label(), &folder);
    app.panel.session.ui.next = Some(Continue {
        message: text_editor::Content::with_text(&text),
        launcher,
        folder,
        error: None,
    });
    iced::widget::operation::focus(CONTINUE_ID)
}

fn start(app: &mut App) -> Task<Msg> {
    let Some(next) = app.panel.session.ui.next.as_mut() else {
        return Task::none();
    };
    let text = next.message.text().trim().to_owned();
    if text.is_empty() {
        next.error = Some("The first message cannot be empty.".to_owned());
        return Task::none();
    }
    let (launcher, folder) = (next.launcher, next.folder.clone());
    app.panel.session.ui.next = None;
    super::worktree_flow::start_agent(app, launcher, folder, Some(text));
    Task::none()
}

/// The order with `card` moved `step` places, kept inside the list.
fn moved(order: &[ChatCard], card: ChatCard, step: isize) -> Vec<ChatCard> {
    let mut next = order.to_vec();
    let Some(from) = next.iter().position(|each| *each == card) else {
        return next;
    };
    next.remove(from);
    let to = (from as isize).saturating_add(step);
    let to = to.clamp(0, next.len() as isize) as usize;
    next.insert(to, card);
    next
}

/// The order with `card` standing where `over` stands now.
fn dropped(order: &[ChatCard], card: ChatCard, over: ChatCard) -> Vec<ChatCard> {
    let place = |wanted: ChatCard| order.iter().position(|each| *each == wanted);
    match (place(card), place(over)) {
        (Some(from), Some(to)) => moved(order, card, to as isize - from as isize),
        _ => order.to_vec(),
    }
}

pub(super) fn update(app: &mut App, message: InChatMsg) -> Task<Msg> {
    let menu = app.panel.session.ui.menu.take();
    match message {
        InChatMsg::Menu(entries) => {
            let at = app.cursor_position;
            app.panel.session.ui.menu = Some((entries, at));
        }
        InChatMsg::CardMenu(card) => {
            let far = ChatCard::ALL.len() as isize;
            let entries = vec![
                ("Move up", RowAction::Move(card, -1)),
                ("Move down", RowAction::Move(card, 1)),
                ("Move to top", RowAction::Move(card, -far)),
                ("Reset order", RowAction::ResetOrder),
                if app.settings.more.compact_inventory {
                    ("Comfortable rows", RowAction::Density(false))
                } else {
                    ("Compact rows", RowAction::Density(true))
                },
            ];
            app.panel.session.ui.menu = Some((entries, app.cursor_position));
        }
        InChatMsg::CloseMenu => {}
        InChatMsg::Do(action) => return run(app, action),
        InChatMsg::Move(card, step) => {
            let order = moved(&app.settings.sessions.chat_order, card, step);
            super::change_settings(app, |s| s.sessions.chat_order = order);
        }
        InChatMsg::ResetOrder => {
            super::change_settings(app, |s| s.sessions.chat_order = ChatCard::ALL.to_vec());
        }
        InChatMsg::DragStart(card) => app.panel.session.ui.drag = Some((card, card)),
        InChatMsg::DragOver(card) => {
            if let Some((_, over)) = app.panel.session.ui.drag.as_mut() {
                *over = card;
            }
        }
        InChatMsg::Drop => {
            if let Some((card, over)) = app.panel.session.ui.drag.take() {
                let current = &app.settings.sessions.chat_order;
                let order = dropped(current, card, over);
                if order != *current {
                    super::change_settings(app, |s| s.sessions.chat_order = order);
                }
            }
        }
        InChatMsg::DragCancel => app.panel.session.ui.drag = None,
        InChatMsg::Continue => return open_continue(app),
        InChatMsg::ContinueEdit(action) => {
            if let Some(next) = app.panel.session.ui.next.as_mut() {
                next.message.perform(action);
                next.error = None;
            }
        }
        InChatMsg::ContinueStart => return start(app),
        InChatMsg::ContinueCancel => app.panel.session.ui.next = None,
        other => {
            app.panel.session.ui.menu = menu;
            app.panel.session.ui.update(other);
        }
    }
    Task::none()
}
