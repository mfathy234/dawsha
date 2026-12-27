//! The In this chat tab's presses: the row menus, the order of the cards and "Continue in a new
//! session".

use super::{App, Msg, LAUNCHERS};
use crate::panel::{ChatCard, InChatMsg, PlanView, RowAction};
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
    /// Set for Continue in another agent: where the conversation was saved, when it could be.
    pub saved: Option<Option<std::path::PathBuf>>,
}

/// Hands the tab what Settings say about its looks.
pub(super) fn sync_looks(app: &mut App) {
    app.panel.session.ui.compact = app.settings.more.compact_inventory;
    app.panel.session.ui.live = app.settings.more.live_activity_motion;
    let folded = app.settings.sessions.chat_folded.iter().copied().collect();
    app.panel.session.ui.folded = folded;
}

fn save_folded(app: &mut App) {
    let folded: Vec<ChatCard> = app.panel.session.ui.folded.iter().copied().collect();
    super::change_settings(app, |s| s.sessions.chat_folded = folded);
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
            let file = crate::files_ui::FilesMsg::OpenAt(path, None, None);
            return open_files(app, folder, file);
        }
        RowAction::ShowChanges(folder, path) => {
            let file = crate::files_ui::FilesMsg::ShowChanges(path);
            return open_files(app, folder, file);
        }
        RowAction::InDawsha(url) => return super::update(app, Msg::OpenInDawsha(url)),
        RowAction::StopPort(pid, port) => ask_stop(app, pid, port),
        RowAction::Reconnect => return reconnect(app),
        RowAction::Settings(section) => {
            let mut tasks = Vec::new();
            if !app.show_settings {
                tasks.push(super::update(app, Msg::ToggleSettings));
            }
            tasks.push(super::update(app, Msg::SettingsSectionChanged(section)));
            return Task::batch(tasks);
        }
        RowAction::Nothing | RowAction::Separator => {}
    }
    Task::none()
}

/// Reads the session's plan off the window's thread.
fn open_plan(app: &App) -> Task<Msg> {
    let Some(plan) = app.panel.session.plan_file.clone() else {
        return Task::none();
    };
    crate::work::perform(
        async move {
            let text = crate::plan_file::read(&plan.path)?;
            Ok(PlanView {
                blocks: std::sync::Arc::new(dawsha_chat::markdown::parse(&text)),
                path: plan.path,
                title: plan.title,
            })
        },
        |result| Msg::InChat(InChatMsg::PlanRead(result)),
    )
}

/// A plan of the project opens in Files; one from outside it is shown here.
fn plan_read(app: &mut App, result: Result<PlanView, String>) -> Task<Msg> {
    let plan = match result {
        Ok(plan) => plan,
        Err(error) => {
            app.status = error;
            return Task::none();
        }
    };
    let folder = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone());
    let within = folder.and_then(|folder| {
        let path = crate::plan_file::inside(&folder, &plan.path)?;
        Some((folder, path))
    });
    match within {
        Some((folder, path)) => run(app, RowAction::OpenInFiles(folder, path)),
        None => {
            app.panel.session.ui.plan = Some(plan);
            Task::none()
        }
    }
}

fn open_files(app: &mut App, folder: String, then: crate::files_ui::FilesMsg) -> Task<Msg> {
    app.files.set_folder(Some(folder));
    let shown = super::update(app, Msg::SetLayout(super::Layout::Files));
    let open = super::update(app, Msg::Files(then));
    Task::batch([shown, open])
}

fn ask_stop(app: &mut App, pid: u32, port: u16) {
    let found = app.services.ports.as_ref().and_then(|found| {
        found
            .ports
            .iter()
            .find(|each| each.pid == pid && each.port == port)
    });
    let owner = app.panes.get(app.focused).map(|pane| pane.name.as_str());
    let ask = found.and_then(|found| crate::services_ui::port_stop_ask(found, owner));
    if ask.is_none() {
        app.status = "Dawsha does not stop this process.".to_owned();
    }
    app.panel.session.ui.stop = ask;
}

/// Frees the port asked about, only if the same process still holds it.
fn stop_port(app: &mut App) -> Task<Msg> {
    let Some(crate::services_ui::Ask::StopPort {
        target, name, port, ..
    }) = app.panel.session.ui.stop.take()
    else {
        return Task::none();
    };
    let runtime = std::sync::Arc::clone(&app.services.runtime);
    crate::work::perform(
        async move {
            runtime
                .free_port(target)
                .map(|()| format!("Stopped {name} on :{port}."))
        },
        |result| Msg::InChat(InChatMsg::Stopped(result)),
    )
}

fn reconnect(app: &mut App) -> Task<Msg> {
    let index = app.focused;
    match super::pr_watch::type_into_pane(app, index, "/mcp") {
        Some(submit) => {
            app.panel.session.ui.mcp_sent = Some(std::time::Instant::now());
            submit
        }
        None => Task::none(),
    }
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
        saved: None,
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

fn saved(app: &App) -> Option<std::path::PathBuf> {
    app.panel.session.ui.next.as_ref()?.saved.clone()?
}

/// Shows the saved conversation in its folder, and nothing outside the folder Dawsha saves them in.
fn reveal_saved(app: &App) -> Task<Msg> {
    let Some(path) = saved(app) else {
        return Task::none();
    };
    let launcher = app.file_launcher.clone();
    crate::work::perform(
        async move {
            let dir = dawsha_supervisor::paths::data_dir().join("handoffs");
            let name = path.file_name().and_then(|name| name.to_str());
            crate::file_actions::run_file_action(
                launcher.as_ref(),
                &dir,
                name,
                &crate::file_actions::FileAction::Reveal,
            )
        },
        |result| Msg::Files(crate::files_ui::FilesMsg::PathRan(result)),
    )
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

fn reveal(card: ChatCard) -> Task<Msg> {
    let scroll = iced::widget::Id::new(crate::ui::SIDE_SCROLL);
    let target = iced::widget::Id::new(card.id());
    let find = crate::ui::reveal::Reveal::new(scroll.clone(), target);
    iced::advanced::widget::operate(find).then(move |y| {
        iced::widget::operation::scroll_to(
            scroll.clone(),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    })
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
                ("Move up".into(), RowAction::Move(card, -1)),
                ("Move down".into(), RowAction::Move(card, 1)),
                ("Move to top".into(), RowAction::Move(card, -far)),
                ("Reset order".into(), RowAction::ResetOrder),
                if app.settings.more.compact_inventory {
                    ("Comfortable rows".into(), RowAction::Density(false))
                } else {
                    ("Compact rows".into(), RowAction::Density(true))
                },
            ];
            app.panel.session.ui.menu = Some((entries, app.cursor_position));
        }
        InChatMsg::CloseMenu => {}
        InChatMsg::TabsMore => app.panel.session.ui.update(InChatMsg::TabsMore),
        InChatMsg::Empty(card) => app.panel.session.ui.update(InChatMsg::Empty(card)),
        InChatMsg::Do(action) => return run(app, action),
        InChatMsg::OpenPlan => return open_plan(app),
        InChatMsg::PlanRead(result) => return plan_read(app, result),
        InChatMsg::ClosePlan => app.panel.session.ui.plan = None,
        InChatMsg::Fold(card) => {
            app.panel.session.ui.update(InChatMsg::Fold(card));
            save_folded(app);
        }
        InChatMsg::GoTo(card) => {
            if app.panel.session.ui.folded.remove(&card) {
                save_folded(app);
            }
            return reveal(card);
        }
        InChatMsg::StopYes => return stop_port(app),
        InChatMsg::StopNo => app.panel.session.ui.stop = None,
        InChatMsg::Stopped(result) => {
            app.status = result.unwrap_or_else(|error| error);
            app.services.ports_next = None;
        }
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
        InChatMsg::CopySaved => {
            if let Some(path) = saved(app) {
                app.status = "Path copied".into();
                return super::clips::copied(app, path.display().to_string());
            }
        }
        InChatMsg::RevealSaved => return reveal_saved(app),
        other => {
            app.panel.session.ui.menu = menu;
            app.panel.session.ui.update(other);
        }
    }
    Task::none()
}
