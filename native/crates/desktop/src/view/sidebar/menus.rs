//! The sidebar's popup menus and its rename and remove dialogs.

use super::{care_dialogs, data, Data};
use crate::app::care::CareMsg;
use crate::app::project_care::ProjectMsg;
use crate::app::sidebar::{Menu, SidebarMsg};
use crate::app::{App, Msg, LAUNCHERS};
use crate::care::Tag;
use crate::frame::model::{status_line, State};
use crate::frame::project::{Project, Sort};
use crate::theme::Palette;
use crate::ui::{self, Anchor, Lead, Look};
use iced::widget::row;
use iced::Element;

/// Wide enough for the longest entry, "Remove … from Dawsha…".
const PROJECT_MENU: f32 = 290.0;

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
            let mut items = Vec::new();
            if let Some(i) = app.panes.iter().position(|p| p.snapshot.session.0 == *id) {
                items = super::super::pane_head::menu_extras(app, look, i);
            }
            if !items.is_empty() {
                items.push(ui::menu_separator(look));
            }
            items.extend(session_items(app, look, &data, *id));
            (right - 240.0, *top, 240.0, items)
        }
        Menu::Flyout(id, top) => (
            app.sidebar_width() + ui::tokens::SP1,
            *top,
            260.0,
            flyout_items(app, look, &data, id),
        ),
    };
    // Kept inside the window, so the last row's menu opens upwards.
    let tall = 34.0 * items.len() as f32 + 8.0;
    let top = top.min(app.window.height - tall - ui::tokens::SP2).max(0.0);
    let close = Msg::Sidebar(SidebarMsg::Menu(menu.clone()));
    ui::popup_layer(ui::menu(look, width, items), Anchor::At(x, top), close)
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
    let start = |i: usize| {
        (there && app.link.is_some()).then(|| Msg::Sidebar(SidebarMsg::Start(id.to_string(), i)))
    };
    let ready = |msg: SidebarMsg| there.then(|| Msg::Sidebar(msg));
    let mut items: Vec<Element<'a, Msg>> = LAUNCHERS
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, (kind, _, _))| {
            let mark = super::super::home_marks::agent_mark(look, *kind, app.settings.theme);
            ui::menu_item(
                look,
                Lead::Element(mark),
                format!("{} session", kind.label()),
                None,
                false,
                start(i),
            )
        })
        .collect();
    items.push(item(
        look,
        format!(
            "Resume in {}…",
            ui::fit_text(&project.name, 18).trim_end_matches('…')
        ),
        ready(SidebarMsg::Resume(id.to_string())),
    ));
    items.push(item(
        look,
        "Open in Files",
        ready(SidebarMsg::Files(id.to_string())),
    ));
    items.push(item(look, "Open terminal here", start(0)));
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
        "Project settings…",
        project_act(ProjectMsg::Settings(id.to_string())),
    ));
    items.push(ui::menu_separator(look));
    items.push(item(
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

/// Electron's session menu in its order.
fn session_items<'a>(app: &App, look: &Look, data: &Data, id: u64) -> Vec<Element<'a, Msg>> {
    let Some(session) = data.sessions.iter().find(|s| s.id == id) else {
        return Vec::new();
    };
    let Some(pane) = app.panes.get(session.pane) else {
        return Vec::new();
    };
    let mine = &pane.mine;
    let act = |msg: CareMsg| send(SidebarMsg::Care(msg));
    let pin = if mine.starred { "Unpin" } else { "Pin to top" };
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
        ui::menu_separator(look),
    ];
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

fn flyout_items<'a>(app: &App, look: &Look, data: &Data, id: &str) -> Vec<Element<'a, Msg>> {
    let Some(project) = data.projects.iter().find(|p| p.id == id) else {
        return Vec::new();
    };
    let mut items = vec![ui::menu_group(look, ui::fit_text(&project.name, 34))];
    let own: Vec<_> = data.sessions.iter().filter(|s| s.project == id).collect();
    if own.is_empty() {
        items.push(item(look, "No sessions", None));
    }
    for session in own {
        let Some(pane) = app.panes.get(session.pane) else {
            continue;
        };
        let mark = super::super::home_marks::agent_mark(look, pane.kind, app.settings.theme);
        let state = if session.state == State::Needs {
            "Needs you".into()
        } else {
            status_line(session.state, super::session::running_agents(app, pane))
        };
        items.push(ui::menu_item(
            look,
            Lead::Element(mark),
            session.title.clone(),
            Some(state),
            false,
            send(SidebarMsg::Open(session.id)),
        ));
    }
    items.push(ui::menu_separator(look));
    let start = (!data.missing.contains(id) && app.link.is_some())
        .then(|| Msg::Sidebar(SidebarMsg::Start(id.to_string(), 1)));
    items.push(item(look, "New Claude Code session", start));
    if data.missing.contains(id) {
        items.push(item(
            look,
            "Locate…",
            send(SidebarMsg::Locate(id.to_string())),
        ));
    }
    items.push(ui::menu_separator(look));
    let project_act = |msg: ProjectMsg| send(SidebarMsg::Project(msg));
    if super::recent_of(app, &project.folder).is_some() {
        items.push(item(
            look,
            "Change icon…",
            project_act(ProjectMsg::ChooseIcon(id.to_string())),
        ));
    }
    items.push(item(
        look,
        "Project settings…",
        project_act(ProjectMsg::Settings(id.to_string())),
    ));
    if super::icon_of(app, &project.folder).is_some() {
        items.push(item(
            look,
            "Use initials",
            project_act(ProjectMsg::Initials(id.to_string())),
        ));
    }
    items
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
