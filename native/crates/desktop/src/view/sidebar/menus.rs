//! The sidebar's popup menus and its rename and remove dialogs.

use super::{care_dialogs, data, Data};
use crate::app::broadcast::BroadcastMsg;
use crate::app::care::CareMsg;
use crate::app::project_icon_dialog::IconMsg;

use crate::app::project_care::ProjectMsg;
use crate::app::sidebar::{Menu, SidebarMsg};
use crate::app::{App, Msg, PaneGitStatus, LAUNCHERS};
use crate::care::Tag;
use crate::frame::model::{status_line, State};
use crate::frame::project::{Project, Sort};
use crate::frame::rows::Row;
use crate::theme::Palette;
use crate::ui::{self, icons, Anchor, Ink, Lead, Look, Role};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length};

/// Wide enough for the longest entry, "Remove … from Dawsha…".
const PROJECT_MENU: f32 = 290.0;
/// Closed sessions offered in a project's menu, and the letters of their names that fit.
const RESUME_SHOWN: usize = 3;
const RESUME_LETTERS: usize = 30;

fn send(msg: SidebarMsg) -> Option<Msg> {
    Some(Msg::Sidebar(msg))
}

/// The open menu and dialog, to draw over the window.
pub(in crate::view) fn layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let look = Look::new(p);
    let mut layers = Vec::new();
    if let Some(menu) = &app.sidebar.menu {
        layers.push(popup(app, &look, menu));
    }
    if let Some((_, name)) = &app.sidebar.rename {
        layers.push(rename(&look, name));
    }
    if let Some(remove) = app
        .sidebar
        .remove
        .as_ref()
        .and_then(|id| remove_dialog(app, &look, id))
    {
        layers.push(remove);
    }
    layers.extend(care_dialogs::layers(app, &look));
    layers.extend(super::broadcast::layer(app, &look));
    layers.extend(super::super::in_chat::extra::layers(app, &look));
    layers
}

fn popup<'a>(app: &'a App, look: &Look, menu: &Menu) -> Element<'a, Msg> {
    let data = data(app);
    let (x, top, width, items) = match menu {
        Menu::Sort(top) => (ui::tokens::SP6, *top, 250.0, sort_items(app, look)),
        Menu::Project(id, top) => (
            ui::tokens::SP6,
            *top,
            PROJECT_MENU,
            project_items(app, look, &data, id),
        ),
        Menu::Session(id, top) => (
            ui::tokens::SP6,
            *top,
            240.0,
            session_items(app, look, &data, *id),
        ),
        Menu::Pane(id, right, top) => {
            let at = app.panes.iter().position(|p| p.snapshot.session.0 == *id);
            let extras = |i| super::super::pane_menu_extras(app, i);
            let list = at.map(|i| crate::app::pane_menu::rows(app, i, extras(i)));
            let list = list.unwrap_or_default();
            return super::super::pane_menu::popup(app, look, menu, list, (*right, *top));
        }
        Menu::Start(launcher, project) => {
            let list = crate::app::pane_menu::start_rows(app, *launcher);
            let spot = start_spot(app, &data, project.as_deref());
            return super::super::pane_menu::popup(app, look, menu, list, spot);
        }
        Menu::Flyout(id, top) => (
            app.sidebar_width() + ui::tokens::SP1,
            *top,
            280.0,
            flyout_items(app, look, &data, id),
        ),
    };
    // Kept inside the window, so the last row's menu opens upwards.
    let tall = 34.0 * items.len() as f32 + 24.0;
    let top = top.min(app.window.height - tall - ui::tokens::SP2).max(0.0);
    let close = Msg::Sidebar(SidebarMsg::Menu(menu.clone()));
    ui::popup_layer(ui::menu(look, width, items), Anchor::At(x, top), close)
}

/// The right edge and top of the accounts a new session can start on: under the project's row when that is in sight, else
/// where the New session menu was.
fn start_spot(app: &App, data: &Data, project: Option<&str>) -> (f32, f32) {
    use super::super::pane_menu::WIDTH;
    let row = project.and_then(|id| {
        let is = |row: &Row| matches!(row, Row::Project { id: of, .. } if of == id);
        data.rows.iter().position(is)
    });
    let top = row.map(|at| super::menu_top(app, &data.rows, at, app.sidebar.scroll));
    let shown = |top: &f32| *top > super::list_top(app) && *top < app.window.height;
    match top.filter(shown) {
        Some(top) if !app.sidebar_folded() && !app.show_settings => (ui::tokens::SP6 + WIDTH, top),
        _ => match super::super::menus::new_anchor(app) {
            Anchor::At(x, y) => (x + WIDTH, y),
            _ => {
                let inset = ui::tokens::SP4 + app.caption_room();
                (
                    app.window.width - inset,
                    ui::tokens::TOP_BAR - ui::tokens::SP1,
                )
            }
        },
    }
}

fn item<'a>(look: &Look, label: impl Into<String>, press: Option<Msg>) -> Element<'a, Msg> {
    ui::menu_item(look, Lead::None, label, None, false, press)
}

fn sort_items<'a>(app: &App, look: &Look) -> Vec<Element<'a, Msg>> {
    let prefs = &app.settings.sidebar;
    let mut items: Vec<Element<'a, Msg>> = Sort::ALL
        .iter()
        .map(|&(sort, label)| {
            ui::menu_item(
                look,
                Lead::None,
                label,
                None,
                prefs.sort == sort,
                send(SidebarMsg::Sort(sort)),
            )
        })
        .collect();
    items.push(ui::menu_separator(look));
    items.push(ui::menu_item(
        look,
        Lead::None,
        "Hide projects without sessions",
        None,
        prefs.hide_empty,
        send(SidebarMsg::HideEmpty(!prefs.hide_empty)),
    ));
    items
}

fn project_items<'a>(app: &App, look: &Look, data: &Data, id: &str) -> Vec<Element<'a, Msg>> {
    let Some(project) = data.projects.iter().find(|p| p.id == id) else {
        return Vec::new();
    };
    let there = !data.missing.contains(id);
    let ready = |msg: SidebarMsg| there.then(|| Msg::Sidebar(msg));
    let mut items = start_items(app, look, data, project);
    let orchestrate = (there && app.settings.orchestrator.enabled && !project.folder.is_empty())
        .then(|| Msg::OrchUi(crate::orch::OrchUiMsg::SetupOpen(project.folder.clone())));
    items.push(ui::menu_item(
        look,
        Lead::Element(super::super::home_marks::icon_mark(look, icons::RELAY)),
        "Start an Orchestrator",
        None,
        false,
        orchestrate,
    ));
    items.push(ui::menu_separator(look));
    items.extend(resume_items(app, look, data, project));
    items.push(ui::menu_separator(look));
    items.push(item(
        look,
        "Open in Files",
        ready(SidebarMsg::Files(id.to_string())),
    ));
    let project_act = |msg: ProjectMsg| send(SidebarMsg::Project(msg));
    let limit = if app.settings.care.limit(id).is_some() {
        "Change spending limit…"
    } else {
        "Set spending limit…"
    };
    items.push(item(
        look,
        limit,
        project_act(ProjectMsg::Spend(id.to_string())),
    ));
    items.push(item(
        look,
        "Clean up worktrees…",
        there.then(|| Msg::Sidebar(SidebarMsg::Project(ProjectMsg::Cleanup(id.to_string())))),
    ));
    items.push(item(
        look,
        "Checks after each reply…",
        there.then(|| Msg::Sidebar(SidebarMsg::Project(ProjectMsg::Checks(id.to_string())))),
    ));
    items.push(ui::menu_separator(look));
    items.extend(arrange_items(app, look, data, project));
    items.push(item(
        look,
        "Icon…",
        project_act(ProjectMsg::Icon(IconMsg::Open(id.to_string()))),
    ));
    items.push(item(
        look,
        "Project settings…",
        project_act(ProjectMsg::Settings(id.to_string())),
    ));
    items.push(ui::menu_separator(look));
    items.push(ui::menu_danger(
        look,
        format!("Remove {} from Dawsha…", ui::fit_text(&project.name, 14)),
        send(SidebarMsg::Remove(id.to_string())),
    ));
    items
}

fn arrange_items<'a>(
    app: &App,
    look: &Look,
    data: &Data,
    project: &Project,
) -> Vec<Element<'a, Msg>> {
    let id = project.id.clone();
    let pin = if project.pinned {
        "Unpin"
    } else {
        "Pin to top"
    };
    let mut items = vec![item(
        look,
        pin,
        send(SidebarMsg::Pin(id.clone(), !project.pinned)),
    )];
    if app.settings.sidebar.sort == Sort::Manual {
        let group: Vec<&str> = data
            .projects
            .iter()
            .filter(|p| p.pinned == project.pinned)
            .map(|p| p.id.as_str())
            .collect();
        if group.first() != Some(&project.id.as_str()) {
            items.push(item(
                look,
                "Move up",
                send(SidebarMsg::Move(id.clone(), true)),
            ));
        }
        if group.last() != Some(&project.id.as_str()) {
            items.push(item(
                look,
                "Move down",
                send(SidebarMsg::Move(id.clone(), false)),
            ));
        }
    }
    items.push(item(look, "Rename…", send(SidebarMsg::Rename(id))));
    items
}

/// Dawsha 1's session menu in its order.
fn session_items<'a>(app: &App, look: &Look, data: &Data, id: u64) -> Vec<Element<'a, Msg>> {
    let Some(session) = data
        .sessions
        .iter()
        .chain(&data.finished)
        .find(|s| s.id == id)
    else {
        return Vec::new();
    };
    let Some(pane) = app.panes.get(session.pane) else {
        return Vec::new();
    };
    let mine = &pane.mine;
    let act = |msg: CareMsg| send(SidebarMsg::Care(msg));
    let pin = if mine.starred { "Unpin" } else { "Pin to top" };
    let finished = data.finished.iter().any(|session| session.id == id);
    let mut items = vec![
        item(look, "Rename", act(CareMsg::Rename(id))),
        item(
            look,
            "Copy session name",
            send(SidebarMsg::Copy(session.title.clone())),
        ),
        item(look, pin, act(CareMsg::Pin(id, !mine.starred))),
        item(look, "Add note…", act(CareMsg::Note(id))),
        item(look, "Snooze…", act(CareMsg::Snooze(id))),
        crate::view::when_done::menu_item(look, id),
        item(
            look,
            "Send to several…",
            send(SidebarMsg::Broadcast(BroadcastMsg::Open(Some(id)))),
        ),
        ui::menu_separator(look),
    ];
    if mine.keep_here {
        items.insert(
            4,
            item(
                look,
                "Let it tidy itself",
                act(CareMsg::KeepHere(id, false)),
            ),
        );
    } else if finished {
        items.insert(4, item(look, "Keep here", act(CareMsg::KeepHere(id, true))));
    }
    items.extend(Tag::ALL.into_iter().map(|tag| {
        let set = Msg::Sidebar(SidebarMsg::Care(CareMsg::Tag(id, Some(tag))));
        ui::tags::menu_tag(look, tag, mine.tag == Some(tag), set)
    }));
    if mine.tag.is_some() {
        items.push(item(look, "Remove tag", act(CareMsg::Tag(id, None))));
    }
    items.push(ui::menu_separator(look));
    items.push(item(look, "Close", send(SidebarMsg::Close(id))));
    items
}

fn flyout_items<'a>(app: &'a App, look: &Look, data: &Data, id: &str) -> Vec<Element<'a, Msg>> {
    let Some(project) = data.projects.iter().find(|p| p.id == id) else {
        return Vec::new();
    };
    let mut head = column![ui::frame::cut_line(
        look,
        Role::Label,
        Ink::Text,
        project.name.clone()
    )];
    if let Some(branch) = branch_of(app, &project.folder) {
        head = head.push(ui::frame::cut_line(
            look,
            Role::Secondary,
            Ink::Text3,
            branch.to_string(),
        ));
    }
    let head = container(head)
        .width(Length::Fill)
        .padding([ui::tokens::SP2, 10.0]);
    let mut items: Vec<Element<'a, Msg>> = vec![head.into()];
    let own: Vec<_> = data.sessions.iter().filter(|s| s.project == id).collect();
    if own.is_empty() && data.finished.iter().all(|session| session.project != id) {
        items.push(item(look, "No sessions", None));
    }
    for session in own {
        let Some(pane) = app.panes.get(session.pane) else {
            continue;
        };
        let mark = super::super::home_marks::agent_mark(look, pane.kind, app.settings.theme);
        let words = status_line(session.state, super::session::running_agents(app, pane));
        items.push(fly_session(
            look,
            mark,
            session.title.clone(),
            (session.state, words),
            Msg::Sidebar(SidebarMsg::Open(session.id)),
        ));
    }
    let finished: Vec<_> = data
        .finished
        .iter()
        .filter(|session| session.project == id)
        .collect();
    if !finished.is_empty() {
        items.push(ui::menu_group(look, "Finished"));
        for session in finished {
            let Some(pane) = app.panes.get(session.pane) else {
                continue;
            };
            let mark = super::super::home_marks::agent_mark(look, pane.kind, app.settings.theme);
            items.push(fly_session(
                look,
                mark,
                session.title.clone(),
                (State::Idle, "Finished".into()),
                Msg::Sidebar(SidebarMsg::Open(session.id)),
            ));
        }
    }
    items.push(ui::menu_separator(look));
    items.extend(resume_items(app, look, data, project));
    items.push(ui::menu_separator(look));
    items.extend(start_items(app, look, data, project));
    if data.missing.contains(id) {
        items.push(item(
            look,
            "Locate…",
            send(SidebarMsg::Locate(id.to_string())),
        ));
    }
    items.push(ui::menu_separator(look));
    let project_act = |msg: ProjectMsg| send(SidebarMsg::Project(msg));
    items.push(item(
        look,
        "Icon…",
        project_act(ProjectMsg::Icon(IconMsg::Open(id.to_string()))),
    ));
    items.push(item(
        look,
        "Project settings…",
        project_act(ProjectMsg::Settings(id.to_string())),
    ));
    items
}

/// The project's sessions closed last, then the list of all it has.
fn resume_items<'a>(
    app: &App,
    look: &Look,
    data: &Data,
    project: &Project,
) -> Vec<Element<'a, Msg>> {
    let there = !data.missing.contains(&project.id) && app.link.is_some();
    let ready = |msg: SidebarMsg| there.then(|| Msg::Sidebar(msg));
    let mut items = vec![ui::menu_group(look, "Resume")];
    let closed = crate::app::tabs::closed_sessions(app)
        .into_iter()
        .filter(|kept| kept.project == project.id)
        .take(RESUME_SHOWN);
    items.extend(closed.map(|kept| {
        let mark = LAUNCHERS
            .iter()
            .find(|(_, _, name)| *name == kept.agent)
            .map_or(Lead::None, |(kind, _, _)| {
                Lead::Element(super::super::home_marks::agent_mark(
                    look,
                    *kind,
                    app.settings.theme,
                ))
            });
        let open = ready(SidebarMsg::ResumeOne(kept.agent, kept.session));
        ui::menu_item(
            look,
            mark,
            ui::fit_text(&kept.title, RESUME_LETTERS),
            None,
            false,
            open,
        )
    }));
    // As wide as an agent's mark, so the names line up.
    let history = ui::icon_ink(look, icons::HISTORY, ui::tokens::ICON_MD, ui::Ink::Text2);
    let all = Lead::Element(
        iced::widget::container(history)
            .center(iced::Length::Fixed(ui::tokens::ICON_XL))
            .into(),
    );
    let list = ready(SidebarMsg::Resume(project.id.clone()));
    items.push(ui::menu_item(look, all, "All sessions…", None, false, list));
    items
}

/// One row for each agent that can be started, the project's own first, then a plain shell.
fn start_items<'a>(
    app: &App,
    look: &Look,
    data: &Data,
    project: &Project,
) -> Vec<Element<'a, Msg>> {
    let there = !data.missing.contains(&project.id) && app.link.is_some();
    let start = |i: usize| there.then(|| Msg::Sidebar(SidebarMsg::Start(project.id.clone(), i)));
    let installed = crate::home_limits::installed();
    let own = default_launcher(project);
    let mut agents: Vec<usize> = (1..LAUNCHERS.len())
        .filter(|&i| installed.is_none_or(|names| names.contains(&LAUNCHERS[i].0.label())))
        .collect();
    agents.sort_by_key(|&i| i != own);
    agents
        .into_iter()
        .chain([0])
        .map(|i| {
            let kind = LAUNCHERS[i].0;
            let label = if i == 0 {
                "New shell".to_string()
            } else {
                format!("New {} session", kind.label())
            };
            let mark = super::super::home_marks::agent_mark(look, kind, app.settings.theme);
            ui::menu_item(look, Lead::Element(mark), label, None, false, start(i))
        })
        .collect()
}

/// The launcher of the project's agent; Claude Code when none is saved.
pub(super) fn default_launcher(project: &Project) -> usize {
    let saved = project.extra.get("defaultAgent").and_then(|v| v.as_str());
    LAUNCHERS
        .iter()
        .position(|(_, _, name)| !name.is_empty() && saved == Some(*name))
        .unwrap_or(1)
}

fn branch_of<'a>(app: &'a App, folder: &str) -> Option<&'a str> {
    let root = app.pane_git_roots.get(folder)?;
    match app.pane_git_status.get(root)? {
        PaneGitStatus::Ready(repository) => repository.info.branch.as_deref(),
        _ => None,
    }
}

/// A session of the rail's flyout: its name over its state.
fn fly_session<'a>(
    look: &Look,
    mark: Element<'a, Msg>,
    title: String,
    (state, words): (State, String),
    press: Msg,
) -> Element<'a, Msg> {
    let look = *look;
    let ink = match state {
        State::Needs => Ink::Needs,
        State::Working => Ink::Working,
        State::Done => Ink::Done,
        State::Exited => Ink::Danger,
        State::Idle => Ink::Text3,
    };
    let lines = column![
        ui::fit_line(&look, Role::Body, Ink::Text, title),
        ui::line(&look, Role::Caption, ink, words),
    ];
    let face = row![mark, container(lines).width(Length::Fill).clip(true)]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    ui::menu_press(&look, face, press)
}

fn rename<'a>(look: &Look, name: &str) -> Element<'a, Msg> {
    let save = (!name.trim().is_empty()).then(|| Msg::Sidebar(SidebarMsg::SaveRename));
    let field = ui::field(look, "Project name", name)
        .on_input(|text| Msg::Sidebar(SidebarMsg::RenameText(text)))
        .on_submit(Msg::Sidebar(SidebarMsg::SaveRename))
        .label("Project name")
        .id(crate::app::sidebar::RENAME_ID.into());
    let actions = row![
        ui::btn(look, ui::Kind::Default, "Cancel").on_press(Msg::Sidebar(SidebarMsg::Cancel)),
        ui::btn(look, ui::Kind::Primary, "Rename").on_press_maybe(save),
    ];
    let body = ui::dialog_frame(look, "Rename project", field.into(), vec![actions.into()]);
    ui::dialog::dialog_layer(look, body)
}

fn remove_dialog<'a>(app: &App, look: &Look, id: &str) -> Option<Element<'a, Msg>> {
    let data = data(app);
    let project = data.projects.iter().find(|p| p.id == id)?;
    let open = data.sessions.iter().filter(|s| s.project == id).count();
    let consequence = match open {
        0 => "will be removed from Dawsha. The folder stays on disk.".to_string(),
        1 => "will be removed from Dawsha and its open session stopped. The folder stays on disk."
            .to_string(),
        n => format!(
            "will be removed from Dawsha and its {n} open sessions stopped. The folder stays on disk."
        ),
    };
    let body = ui::confirm(
        look,
        ui::Verb::Remove,
        "project",
        &project.name,
        &consequence,
        Msg::Sidebar(SidebarMsg::ConfirmRemove),
        Msg::Sidebar(SidebarMsg::Cancel),
    );
    Some(ui::dialog::dialog_layer(look, body))
}
