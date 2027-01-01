//! The Projects page: its header, its tabs and the list of projects with each row's actions.

use super::{instructions, tasks};
use crate::app::pages::{default_agent, PageMsg, ProjectsMsg, Tab, AGENTS};
use crate::app::project_care::ProjectMsg;
use crate::app::sidebar::SidebarMsg;
use crate::app::{App, Msg};
use crate::frame::project::Project;
use crate::projects_page::{self, middle};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP5, SP7, SP8};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Size, Tone};
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length, Padding};

const SEARCH: f32 = 220.0;
const SESSIONS: f32 = 130.0;
const LAST: f32 = 80.0;
const ACTIONS: f32 = 205.0;
const MENU: f32 = 232.0;
/// Under this content width a row keeps only its name and actions.
const NARROW: f32 = 620.0;
/// Under this content width the branch keeps only its own room and the name takes the rest.
const TIGHT: f32 = 900.0;
const TIGHT_BRANCH: f32 = 90.0;
const TIGHT_SESSIONS: f32 = 120.0;
const TIGHT_ACTIONS: f32 = 185.0;
/// Under this content width the live and closed counts stand one over the other.
const SLIM: f32 = 760.0;
const SLIM_SESSIONS: f32 = 84.0;
/// The width of one character of a folder path.
const PATH_CHAR: f32 = 7.2;

fn send(message: ProjectsMsg) -> Msg {
    Msg::Page(PageMsg::Projects(message))
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.pages.projects;
    let search = container(
        ui::field(&look, "Search projects", state.search.clone())
            .on_input(|text| send(ProjectsMsg::Search(text))),
    )
    .width(Length::Fixed(SEARCH));
    let head = ui::page_head(
        &look,
        "Projects",
        "Folders your sessions run in. Add, locate or remove them here.",
        vec![
            search.into(),
            ui::btn(&look, Kind::Ghost, "Add project")
                .on_press(Msg::PickFolder)
                .into(),
        ],
    );
    let tabs = [
        (Tab::Projects, "Projects"),
        (Tab::Tasks, "Tasks"),
        (Tab::Instructions, "Instructions"),
    ]
    .into_iter()
    .map(|(tab, label)| ui::tab(label, state.tab == tab, send(ProjectsMsg::Show(tab))))
    .collect();
    let tabs = ui::tabs(&look, false, tabs);
    let width = super::content_width(app);
    let content = match state.tab {
        Tab::Projects => list(app, &look, width),
        Tab::Tasks => tasks::tab(app, &look, width < NARROW),
        Tab::Instructions => instructions::tab(app, &look),
    };
    let body = container(column![tabs, content].spacing(SP5))
        .width(Length::Fill)
        .padding(Padding {
            top: SP5,
            right: SP7,
            bottom: SP8,
            left: SP7,
        });
    ui::scroll(&look, column![head, body])
}

/// The projects with their worktrees listed under them, narrowed by the search.
fn listed(app: &App) -> Vec<(Project, bool)> {
    let projects = crate::app::sidebar::projects(app);
    let facts = &app.pages.projects.facts;
    let query = app.pages.projects.search.trim().to_lowercase();
    let parent = |project: &Project| {
        let main = facts.get(&project.folder)?.main.as_deref()?;
        projects
            .iter()
            .find(|other| other.id != project.id && crate::recent::same(&other.folder, main))
            .map(|other| other.id.clone())
    };
    let found = |project: &Project| {
        query.is_empty()
            || project.name.to_lowercase().contains(&query)
            || project.folder.to_lowercase().contains(&query)
    };
    let mut rows = Vec::new();
    for root in projects.iter().filter(|project| parent(project).is_none()) {
        let trees: Vec<&Project> = projects
            .iter()
            .filter(|project| parent(project).as_deref() == Some(root.id.as_str()))
            .collect();
        let root_hit = found(root);
        let shown: Vec<&Project> = trees.into_iter().filter(|t| root_hit || found(t)).collect();
        if root_hit || !shown.is_empty() {
            rows.push((root.clone(), false));
            rows.extend(shown.into_iter().map(|tree| (tree.clone(), true)));
        }
    }
    rows
}

fn cell<'a>(content: impl Into<Element<'a, Msg>>, width: Length) -> Element<'a, Msg> {
    container(content)
        .width(width)
        .padding(Padding::from([0.0, SP2]))
        .clip(true)
        .into()
}

/// The widths of the name and branch columns, and the name's room in characters of a path.
fn fixed_columns(width: f32) -> (f32, f32) {
    if width < SLIM {
        (SLIM_SESSIONS, TIGHT_ACTIONS)
    } else if width < TIGHT {
        (TIGHT_SESSIONS, TIGHT_ACTIONS)
    } else {
        (SESSIONS, ACTIONS)
    }
}

fn columns(width: f32) -> (Length, Length, usize) {
    let (sessions, actions) = fixed_columns(width);
    let rest = width - sessions - LAST - actions;
    let (name, branch, room) = if width < NARROW {
        (Length::Fill, Length::Shrink, width - actions)
    } else if width < TIGHT {
        (
            Length::Fill,
            Length::Fixed(TIGHT_BRANCH),
            rest - TIGHT_BRANCH,
        )
    } else {
        (Length::FillPortion(3), Length::FillPortion(2), rest * 0.6)
    };
    let chars = ((room - 2.0 * SP2 - SP3) / PATH_CHAR).max(12.0) as usize;
    (name, branch, chars.min(46))
}

fn list(app: &App, look: &Look, width: f32) -> Element<'static, Msg> {
    let narrow = width < NARROW;
    let (name_column, branch_column, _) = columns(width);
    let (sessions_column, actions_column) = fixed_columns(width);
    let rows = listed(app);
    if rows.is_empty() {
        let search = app.pages.projects.search.trim();
        let line = if search.is_empty() {
            "No projects yet. Add one to start a session.".to_string()
        } else {
            format!("No project matches \"{search}\".")
        };
        return ui::empty_line(look, ui::ltr(&line));
    }
    let mut table = Column::new();
    if !narrow {
        let head = |label: &'static str, width| {
            cell(ui::tc(look, Role::Secondary, Ink::Text2, label), width)
        };
        table = table.push(
            container(row![
                head("Project", name_column),
                head("Branch", branch_column),
                head("Sessions", Length::Fixed(sessions_column)),
                head("Last active", Length::Fixed(LAST)),
                head("", Length::Fixed(actions_column)),
            ])
            .padding(Padding::from([SP2, 0.0])),
        );
    }
    let sessions = crate::app::sidebar::sessions(app);
    let now = now_millis();
    for (project, worktree) in rows {
        let live: Vec<_> = sessions
            .iter()
            .filter(|s| s.project == project.id)
            .collect();
        table = table.push(ui::seam(look)).push(
            container(project_row(
                app, look, &project, worktree, &live, now, width,
            ))
            .padding(Padding::from([SP3, 0.0])),
        );
    }
    table.push(ui::seam(look)).into()
}

fn project_row(
    app: &App,
    look: &Look,
    project: &Project,
    worktree: bool,
    live: &[&crate::frame::model::Session],
    now: i64,
    width: f32,
) -> Element<'static, Msg> {
    let narrow = width < NARROW;
    let (name_column, branch_column, path_chars) = columns(width);
    let (sessions_column, actions_column) = fixed_columns(width);
    let missing = app.sidebar.missing.contains(&project.folder);
    let mut name = row![].spacing(SP2).align_y(Vertical::Center);
    if worktree {
        name = name.push(ui::chip(look, Tone::Muted, "Worktree"));
    }
    let face = super::super::sidebar::folder_face(app, &project.folder);
    name = name.push(ui::project_face(look, &face, ui::tokens::H_XS, 1.0));
    name = name.push(
        ui::tc(look, Role::Label, Ink::Text, ui::ltr(&project.name))
            .wrapping(Wrapping::WordOrGlyph),
    );
    let folder = if project.folder.is_empty() {
        "Home folder".to_string()
    } else {
        ui::ltr(&middle(&project.folder, path_chars))
    };
    let folder = ui::tip_on(
        look,
        ui::fill_line(look, Role::MonoSm, Ink::Text2, folder),
        ui::ltr(&project.folder),
    );
    let mut names = column![name, folder].spacing(SP1);
    if missing {
        names = names.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Danger,
            "Folder not found",
        ));
    }
    let actions = actions(app, look, project, missing);
    if narrow {
        return row![
            cell(names, Length::Fill),
            cell(actions, Length::Fixed(actions_column))
        ]
        .align_y(Vertical::Center)
        .into();
    }
    let facts = app.pages.projects.facts.get(&project.folder);
    let branch: Element<'static, Msg> = match facts.and_then(|f| f.branch.clone()) {
        Some(branch) => row![
            ui::icon_ink(look, icons::BRANCH, ui::tokens::ICON_SM, Ink::Text2),
            ui::fill_line(look, Role::MonoSm, Ink::Text, branch),
        ]
        .spacing(SP1)
        .align_y(Vertical::Center)
        .into(),
        None => ui::tc(look, Role::Secondary, Ink::Text2, "No branch").into(),
    };
    use crate::frame::model::State;
    let count = |state: State| live.iter().filter(|s| s.state == state).count();
    let (closed, last_closed) = app.settings.care.closed(&project.id);
    let mut counts = row![ui::line(
        look,
        Role::CardTitle,
        Ink::Text,
        format!("{} live", live.len())
    )]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let needs = count(State::Needs);
    if needs > 0 {
        counts = counts.push(ui::chip(look, Tone::Needs, needs.to_string()));
    }
    let working = count(State::Working);
    if working > 0 {
        counts = counts.push(ui::chip(look, Tone::Accent, working.to_string()));
    }
    let closed = ui::line(
        look,
        Role::Secondary,
        Ink::Text2,
        format!("{closed} closed"),
    );
    let counts: Element<'static, Msg> = if width < SLIM {
        column![counts, closed].into()
    } else {
        counts.push(closed).into()
    };
    let last = match (live.is_empty(), last_closed) {
        (false, _) => "Now".to_string(),
        (true, Some(at)) => projects_page::age(at, now),
        (true, None) => "Never".to_string(),
    };
    row![
        cell(names, name_column),
        cell(branch, branch_column),
        cell(counts, Length::Fixed(sessions_column)),
        cell(
            ui::line(look, Role::Secondary, Ink::Text2, last),
            Length::Fixed(LAST)
        ),
        cell(actions, Length::Fixed(actions_column)),
    ]
    .align_y(Vertical::Center)
    .into()
}

fn actions(app: &App, look: &Look, project: &Project, missing: bool) -> Element<'static, Msg> {
    let id = project.id.clone();
    let mut tools = row![
        iced::widget::Space::new().width(Length::Fill),
        ui::btn(look, Kind::Default, "New session")
            .size(Size::Sm)
            .on_press_maybe(
                (!missing && app.link.is_some()).then(|| send(ProjectsMsg::NewSession(id.clone())))
            ),
    ]
    .spacing(SP1)
    .align_y(Vertical::Center);
    if missing {
        tools = tools.push(
            ui::btn(look, Kind::Ghost, "Locate…")
                .size(Size::Sm)
                .on_press(Msg::Sidebar(SidebarMsg::Locate(id.clone()))),
        );
    } else if !project.folder.is_empty() {
        tools = tools.push(ui::icon_btn(
            look,
            icons::FOLDER,
            "Open the folder",
            IconSize::Md,
            false,
            Some(send(ProjectsMsg::Explore(project.folder.clone()))),
        ));
    }
    let open = app.pages.projects.menu.as_ref() == Some(&project.id);
    let more = ui::icon_btn(
        look,
        icons::MORE,
        "More",
        IconSize::Md,
        open,
        Some(send(ProjectsMsg::Menu((!open).then(|| id.clone())))),
    );
    let menu = open.then(|| menu(look, project, missing));
    tools
        .push(ui::anchored(more, menu, send(ProjectsMsg::Menu(None))))
        .into()
}

fn menu(look: &Look, project: &Project, missing: bool) -> Element<'static, Msg> {
    let id = project.id.clone();
    let item = |label: String, message: Option<Msg>| -> Element<'static, Msg> {
        ui::menu_item(
            look,
            ui::Lead::None,
            label,
            None,
            false,
            message.map(|next| send(ProjectsMsg::Pick(Box::new(next)))),
        )
    };
    let there = !missing && !project.folder.is_empty();
    let care = |message: ProjectMsg| Msg::Sidebar(SidebarMsg::Project(message));
    let mut items = vec![
        item(
            "Rename…".into(),
            Some(Msg::Sidebar(SidebarMsg::Rename(id.clone()))),
        ),
        item(
            "Change folder…".into(),
            Some(Msg::Sidebar(SidebarMsg::Locate(id.clone()))),
        ),
        item(
            "Project settings…".into(),
            Some(care(ProjectMsg::Settings(id.clone()))),
        ),
        ui::menu_group(look, "Default agent"),
    ];
    let chosen = default_agent(project).0;
    for (agent, label, _) in AGENTS {
        items.push(ui::menu_item(
            look,
            ui::Lead::None,
            label,
            None,
            agent == chosen,
            Some(send(ProjectsMsg::DefaultAgent(id.clone(), agent))),
        ));
    }
    items.push(ui::menu_separator(look));
    items.push(ui::menu_item(
        look,
        ui::Lead::None,
        crate::system_words::on("Open in Explorer", "Open in Finder"),
        None,
        false,
        there.then(|| send(ProjectsMsg::Explore(project.folder.clone()))),
    ));
    items.push(item(
        "Open a terminal here".into(),
        there.then(|| Msg::Sidebar(SidebarMsg::Start(id.clone(), 0))),
    ));
    items.push(ui::menu_item(
        look,
        ui::Lead::None,
        "Worktree setup…",
        None,
        false,
        there.then(|| send(ProjectsMsg::Setup(id.clone()))),
    ));
    items.push(item(
        "Clean up worktrees…".into(),
        there.then(|| care(ProjectMsg::Cleanup(id.clone()))),
    ));
    items.push(ui::menu_separator(look));
    items.push(item(
        format!("Remove {}…", ui::fit_text(&project.name, 18)),
        Some(Msg::Sidebar(SidebarMsg::Remove(id.clone()))),
    ));
    ui::menu(look, MENU, items)
}
