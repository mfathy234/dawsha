//! The project sidebar: the find field, the projects with their sessions and the foot, or the rail
//! when folded. Built only from the design system.

mod broadcast;
mod care_dialogs;
mod care_rows;
mod frame;
mod icon_dialog;
mod menus;
mod rail;
mod rows;
mod runs;
mod session;

pub(super) use menus::layers;

use crate::app::carry::{CarryMsg, Thing};
use crate::app::sidebar::{projects, sessions, Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{monogram, project_color, sort_projects, zones, Entry, Session, Zones};
use crate::frame::project::{Project, LETTERS_KEY, SYMBOL_KEY};
use crate::frame::rows::{self as list, Input, Row};
use crate::project_picture::Picture;
use crate::theme::Palette;
use crate::ui::drag::{drag, Mark};
use crate::ui::project_icon::{Content, ProjectFace};
use crate::ui::{self, icons, IconSize, Look};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length};
use std::collections::HashSet;

/// The height of the head with the find field.
const HEAD: f32 = 50.0;
/// The height of the row under the list: Add project and Manage.
const FOOT: f32 = 44.0;

/// Everything the list is drawn from.
pub(super) struct Data {
    pub projects: Vec<Project>,
    pub sessions: Vec<Session>,
    pub zones: Zones,
    pub missing: HashSet<String>,
    pub rows: Vec<Row>,
    /// Snoozed sessions, which are left out of `sessions`.
    pub snoozed: Vec<Session>,
    /// Sessions in a project's Finished group.
    pub finished: Vec<Session>,
}

/// The recent folder that is this project's folder, as the settings spell it.
pub(super) fn recent_of<'a>(app: &'a App, folder: &str) -> Option<&'a String> {
    app.settings.recent_folders.iter().find(|recent| {
        crate::recent::clean(recent).is_some_and(|clean| clean.eq_ignore_ascii_case(folder))
    })
}

/// The picture the project is known by, when Home found or was given one.
pub(super) fn icon_of<'a>(app: &'a App, folder: &str) -> Option<&'a Picture> {
    let initials = |p: &&Project| p.initials() && p.folder.eq_ignore_ascii_case(folder);
    if app.settings.sidebar.projects.iter().any(|p| initials(&p)) {
        return None;
    }
    let found = app
        .home
        .icon_paths
        .get(folder)
        .or_else(|| app.home.icon_paths.get(recent_of(app, folder)?))?;
    found.as_ref()
}

/// The tile of a project: its symbol, its picture, or else its letters.
pub(crate) fn face_of(app: &App, project: &Project) -> ProjectFace {
    let symbol = project
        .saved_text(SYMBOL_KEY)
        .and_then(ui::project_icon::symbol)
        .map(Content::Symbol);
    let picture = || icon_of(app, &project.folder).cloned().map(Content::Picture);
    let letters = || {
        let typed = project.saved_text(LETTERS_KEY).map(str::to_string);
        Content::Letters(typed.unwrap_or_else(|| monogram(&project.name)))
    };
    ProjectFace {
        content: symbol.or_else(picture).unwrap_or_else(letters),
        color: project_color(&project.name, project.color.as_deref()),
    }
}

fn saved_at<'a>(app: &'a App, folder: &str) -> Option<&'a Project> {
    let projects = &app.settings.sidebar.projects;
    projects
        .iter()
        .find(|p| crate::recent::same(&p.folder, folder))
}

/// The tile of the project in `folder`, saved or not.
pub(in crate::view) fn folder_face(app: &App, folder: &str) -> ProjectFace {
    match saved_at(app, folder) {
        Some(project) => face_of(app, project),
        None => face_of(app, &Project::new(folder)),
    }
}

/// The project's tile at `size`, where a list would otherwise draw a folder; None for a folder
/// that is no project and has no picture.
pub(in crate::view) fn picture<'a, M: 'a>(
    app: &App,
    folder: &str,
    size: f32,
) -> Option<iced::Element<'a, M>> {
    if saved_at(app, folder).is_none() && icon_of(app, folder).is_none() {
        return None;
    }
    let look = ui::Look::new(crate::theme::palette_of(&app.settings));
    let face = folder_face(app, folder);
    Some(ui::project_face(&look, &face, size, 1.0))
}

/// [`picture`] as the lead of a row, or the folder icon.
pub(in crate::view) fn folder_lead<'a, M: 'a>(app: &App, folder: &str) -> ui::Lead<'a, M> {
    picture(app, folder, ui::tokens::ICON_XL)
        .map_or(ui::Lead::Icon(icons::FOLDER), ui::Lead::Element)
}

/// Groups the projects and sessions into rows.
pub(super) fn data(app: &App) -> Data {
    let (snoozed, open): (Vec<Session>, Vec<Session>) = sessions(app)
        .into_iter()
        .filter(|s| app.orch_run_of(s.id).is_none())
        .partition(|s| {
            app.panes
                .get(s.pane)
                .is_some_and(|pane| pane.mine.snooze.is_some())
        });
    let starred_ids: HashSet<u64> = app
        .panes
        .iter()
        .filter(|pane| pane.mine.starred)
        .map(|pane| pane.snapshot.session.0)
        .collect();
    let (finished, mut sessions) = partition_finished(open, &app.sidebar.finished, &starred_ids);
    let prefs = &app.settings.sidebar;
    let projects = projects(app);
    let sorted = sort_projects(&projects, prefs.sort, &sessions);
    let filter = &app.sidebar.filter;
    let mut zones = zones(&sorted, &sessions, filter, prefs.hide_empty);
    if !filter.trim().is_empty() {
        let needle = filter.trim().to_lowercase();
        for project in &sorted {
            let named = project.name.to_lowercase().contains(&needle);
            if !named
                && !finished.iter().any(|session| {
                    session.project == project.id && session.title.to_lowercase().contains(&needle)
                })
                || zones
                    .active
                    .iter()
                    .any(|entry| entry.project.id == project.id)
            {
                continue;
            }
            zones.active.push(Entry {
                project: project.clone(),
                sessions: Vec::new(),
            });
        }
        zones.active.sort_by_key(|entry| {
            sorted
                .iter()
                .position(|project| project.id == entry.project.id)
                .unwrap_or(usize::MAX)
        });
    }
    let closed = crate::app::tabs::closed_sessions(app);
    let has_closed = |id: &str| closed.iter().any(|k| k.project == id);
    if filter.trim().is_empty() {
        let has_run = |id: &str| run_project(app.orch_runs(), &projects, id);
        keep_open(&mut zones, &sorted, prefs.hide_empty, |id| {
            has_closed(id) || has_run(id) || finished.iter().any(|session| session.project == id)
        });
    }
    // A pinned session is listed once, above the projects.
    let starred = |at: usize| {
        app.panes
            .get(sessions[at].pane)
            .is_some_and(|pane| pane.mine.starred)
    };
    let mut pinned = Vec::new();
    for entry in zones.active.iter_mut() {
        pinned.extend(entry.sessions.iter().copied().filter(|&at| starred(at)));
        entry.sessions.retain(|&at| !starred(at));
    }
    let missing: HashSet<String> = projects
        .iter()
        .filter(|p| app.sidebar.missing.contains(&p.folder))
        .map(|p| p.id.clone())
        .collect();
    let mut rows = list::rows(&Input {
        zones: &zones,
        sessions: &sessions,
        folded: &prefs.folded,
        open_quiet: &app.sidebar.open_quiet,
        missing: &missing,
        filtering: !filter.trim().is_empty(),
        any_project: !projects.is_empty(),
    });
    add_finished(
        &mut rows,
        &finished,
        &prefs.finished_open,
        !filter.trim().is_empty(),
    );
    add_closed(&mut rows, has_closed);
    runs::add(
        &mut rows,
        app.orch_runs(),
        |run| project_holding(&projects, &run.project),
        &prefs.folded,
        filter,
    );
    if !pinned.is_empty() {
        let at = rows.iter().position(|row| *row == Row::Head).unwrap_or(0);
        let above = std::iter::once(Row::PinnedHead(pinned.len()))
            .chain(pinned.into_iter().map(Row::Pinned));
        rows.splice(at..at, above);
    }
    if !snoozed.is_empty() {
        rows.push(Row::SnoozedHead(snoozed.len()));
        if app.sidebar.care.snoozed_open {
            rows.extend((0..snoozed.len()).map(Row::Snoozed));
        }
    }
    Data {
        projects,
        sessions,
        zones,
        missing,
        rows,
        snoozed,
        finished,
    }
}

fn partition_finished(
    sessions: Vec<Session>,
    finished: &HashSet<u64>,
    starred: &HashSet<u64>,
) -> (Vec<Session>, Vec<Session>) {
    sessions
        .into_iter()
        .partition(|session| finished.contains(&session.id) && !starred.contains(&session.id))
}

fn add_finished(rows: &mut Vec<Row>, sessions: &[Session], open: &[String], filtering: bool) {
    if sessions.is_empty() {
        return;
    }
    let mut groups: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
    for (at, session) in sessions.iter().enumerate() {
        groups.entry(&session.project).or_default().push(at);
    }
    let mut out = Vec::with_capacity(rows.len() + sessions.len());
    let mut project: Option<String> = None;
    for row in rows.drain(..) {
        if matches!(row, Row::Project { .. }) {
            finish_project(&mut out, project.take(), &groups, open, filtering);
        } else if !matches!(
            row,
            Row::Missing(_) | Row::Session { .. } | Row::NoSessions(_)
        ) {
            finish_project(&mut out, project.take(), &groups, open, filtering);
        }
        if let Row::Project { id, .. } = &row {
            project = Some(id.clone());
        }
        out.push(row);
    }
    finish_project(&mut out, project, &groups, open, filtering);
    *rows = out;
}

fn finish_project(
    rows: &mut Vec<Row>,
    project: Option<String>,
    groups: &std::collections::HashMap<&str, Vec<usize>>,
    open: &[String],
    filtering: bool,
) {
    let Some(project) = project else { return };
    let Some(sessions) = groups.get(project.as_str()) else {
        return;
    };
    if matches!(rows.last(), Some(Row::NoSessions(_))) {
        rows.pop();
    }
    rows.push(Row::FinishedHead {
        id: project.clone(),
        count: sessions.len(),
    });
    if filtering || open.contains(&project) {
        rows.extend(sessions.iter().copied().map(Row::Finished));
    }
}

/// A project with a closed session to resume is not an empty one.
fn keep_open(zones: &mut Zones, sorted: &[Project], hide_empty: bool, has: impl Fn(&str) -> bool) {
    for (at, project) in sorted.iter().enumerate() {
        let listed = |e: &Entry| e.project.id == project.id;
        if !has(&project.id) || zones.active.iter().any(listed) {
            continue;
        }
        zones.quiet.retain(|e| !listed(e));
        zones.pinned.retain(|e| !listed(e));
        if hide_empty {
            zones.hidden = zones.hidden.saturating_sub(1);
        }
        let before = zones
            .active
            .iter()
            .filter(|e| sorted[..at].iter().any(|p| p.id == e.project.id))
            .count();
        zones.active.insert(
            before,
            Entry {
                project: project.clone(),
                sessions: Vec::new(),
            },
        );
    }
}

/// Puts "N closed" after the last row of each open project that has closed sessions.
fn add_closed(rows: &mut Vec<Row>, has: impl Fn(&str) -> bool) {
    let mut out = Vec::with_capacity(rows.len());
    let mut project: Option<String> = None;
    let mut open = false;
    for row in rows.drain(..) {
        let inside = matches!(
            row,
            Row::Session { .. }
                | Row::NoSessions(_)
                | Row::Missing(_)
                | Row::FinishedHead { .. }
                | Row::Finished(_)
        );
        if !inside {
            if let Some(id) = project.take().filter(|id| open && has(id)) {
                closing(&mut out, id);
            }
            open = false;
        }
        match &row {
            Row::Project { id, .. } => project = Some(id.clone()),
            Row::Session { .. }
            | Row::NoSessions(_)
            | Row::FinishedHead { .. }
            | Row::Finished(_) => open = true,
            _ => {}
        }
        out.push(row);
    }
    if let Some(id) = project.filter(|id| open && has(id)) {
        closing(&mut out, id);
    }
    *rows = out;
}

/// The closed line says more than "No sessions", so it takes that row's place.
fn closing(rows: &mut Vec<Row>, id: String) {
    if matches!(rows.last(), Some(Row::NoSessions(_))) {
        rows.pop();
    }
    rows.push(Row::Closed(id));
}

/// A project's row or rail tile as something to drag, and a place to drop another project on.
fn carried_project<'a>(
    app: &App,
    look: &Look,
    id: &str,
    content: impl Into<Element<'a, Msg>>,
    keep_right: f32,
    tile: bool,
) -> Element<'a, Msg> {
    let thing = Thing::Project(id.to_string());
    let held = app.carry.held.as_ref() == Some(&thing);
    let mark = match (&app.carry.held, app.carry.landing()) {
        (Some(Thing::Project(from)), Some(onto))
            if *onto == thing && crate::app::carry::may_drop(app, from, id) =>
        {
            // The dragged project takes this one's place, from above or from below.
            let order = crate::app::sidebar::displayed(app);
            let at = |id: &str| order.iter().position(|shown| shown == id);
            let side = if at(from) < at(id) {
                Mark::Below
            } else {
                Mark::Above
            };
            Some((side, look.p.accent))
        }
        _ => None,
    };
    let veil = held.then(|| {
        let ground = if tile { look.p.well } else { look.p.surface };
        crate::ui::look::alpha(ground, 45.0)
    });
    drag(content)
        .through(keep_right)
        .source(
            Msg::Carry(CarryMsg::Start(thing.clone())),
            Msg::Carry(CarryMsg::Drop),
        )
        .target(move |over| Msg::Carry(CarryMsg::Over(thing.clone(), over)))
        .mark(mark)
        .veil(veil)
        .into()
}

pub(super) fn sidebar(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let files_rail = app.settings.appearance.framed()
        && app.layout == crate::app::Layout::Files
        && !app.show_settings;
    let collapsed = if files_rail {
        !app.sidebar.files_expanded
    } else {
        app.sidebar_folded()
    };
    if collapsed {
        return rail::rail(app, &look);
    }
    let body = responsive(move |size| rows::list(app, &look, size.height));
    let manage = app.layout == crate::app::Layout::Projects;
    let foot = row![
        ui::btn(&look, ui::Kind::Ghost, "Add project")
            .icon(icons::PLUS)
            .size(ui::Size::Sm)
            .among_names()
            .on_press(Msg::PickFolder),
        ui::btn(
            &look,
            if manage {
                ui::Kind::Default
            } else {
                ui::Kind::Ghost
            },
            "Manage"
        )
        .size(ui::Size::Sm)
        .among_names()
        .on_press(if manage {
            Msg::Sessions(crate::app::sessions::SessionsMsg::Open)
        } else {
            Msg::SetLayout(crate::app::Layout::Projects)
        }),
    ]
    .spacing(crate::ui::tokens::SP2);
    let mut content = column![];
    if app.settings.appearance.framed() {
        content = content.push(frame::top(app, &look));
    }
    let content = content.push(column![
        container(head(app, &look))
            .height(Length::Fixed(HEAD))
            .padding(iced::Padding::from([ui::tokens::SP2, ui::tokens::SP2]))
            .align_y(iced::alignment::Vertical::Center),
        container(body).height(Length::Fill),
        ui::seam(&look),
        container(foot)
            .height(Length::Fixed(FOOT))
            .padding(iced::Padding::from([0.0, ui::tokens::SP2]))
            .align_y(iced::alignment::Vertical::Center),
    ]);
    let content = if app.settings.appearance.framed() {
        content.push(frame::bottom(app, &look))
    } else {
        content
    };
    iced::widget::mouse_area(ui::frame::column_surface(
        &look,
        ui::tokens::SIDEBAR,
        content,
    ))
    .on_enter(Msg::Sidebar(SidebarMsg::Pointer(true)))
    .on_exit(Msg::Sidebar(SidebarMsg::Pointer(false)))
    .into()
}

/// Where the parts of the page are, for the themes that draw a page under them: Notebook's rules, on which the list's
/// rows stand, and Cork board's sheets.
pub(super) fn ruled(app: &App) -> ui::paper::Page {
    use crate::app::Layout;
    let framed = app.settings.appearance.framed();
    let alone = app.show_settings || (app.layout == Layout::Files && !framed);
    let terminals = !app.show_settings
        && app.recording_replay.is_none()
        && app.orch.open.is_none()
        && app.orch.morning.is_none()
        && matches!(
            app.layout,
            Layout::Grid | Layout::Focus | Layout::Panel | Layout::Chat
        )
        && app.panes.iter().any(|pane| pane.mine.snooze.is_none());
    let shown = app.visible();
    ui::paper::Page {
        top: if framed { 0.0 } else { ui::tokens::TOP_BAR },
        side: if alone { 0.0 } else { app.sidebar_width() },
        first: list_top(app) + HEAD,
        // Without the list there is nothing to rule, and lines behind the icons of the folded one would cut them: the
        // end is above the start.
        list: if alone || app.sidebar_folded() {
            (0.0, f32::MAX)
        } else {
            (list_top(app), under_list(app))
        },
        scrolled: if alone || app.sidebar_folded() {
            0.0
        } else {
            app.sidebar.scroll
        },
        sheet: !terminals,
        tabs: match shown.first() {
            Some((_, rect)) if terminals && crate::app::sessions::single(app.layout) => rect.y,
            _ => 0.0,
        },
        panel: if app.drawer_shown() && !alone && app.recording_replay.is_none() {
            ui::tokens::SIDE_PANEL
        } else {
            0.0
        },
    }
}

fn head<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let filter = &app.sidebar.filter;
    let mut head = row![ui::frame::find_field(
        look,
        filter,
        crate::commands::palette_label(app),
        |text| { Msg::Sidebar(SidebarMsg::Filter(text)) }
    )]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center);
    if !filter.is_empty() {
        head = head.push(ui::icon_btn(
            look,
            icons::CLOSE,
            "Clear the filter",
            IconSize::Sm,
            false,
            Some(Msg::Sidebar(SidebarMsg::Filter(String::new()))),
        ));
    }
    head.push(Space::new().width(Length::Fixed(ui::tokens::SP1)))
        .push(ui::icon_btn(
            look,
            icons::PLUS,
            "Add project",
            IconSize::Md,
            false,
            Some(Msg::PickFolder),
        ))
        .push(ui::icon_btn(
            look,
            icons::COLLAPSE,
            "Collapse sidebar",
            IconSize::Md,
            false,
            Some(Msg::Sidebar(SidebarMsg::Collapse)),
        ))
        .into()
}

/// Where the sidebar's own head starts, under whatever stands above it.
pub(super) fn list_top(app: &App) -> f32 {
    if app.settings.appearance.framed() {
        frame::top_height(app)
    } else {
        ui::tokens::TOP_BAR
    }
}

/// How much room is under the list of projects.
fn under_list(app: &App) -> f32 {
    let rows = if app.settings.appearance.framed() {
        frame::foot(app)
    } else {
        0.0
    };
    1.0 + FOOT + rows
}

/// Where a menu opened from row `at` hangs: just under the row.
pub(super) fn menu_top(app: &App, rows: &[Row], at: usize, scroll: f32) -> f32 {
    list_top(app) + HEAD + list::offset_of(rows, at + 1) - scroll
}

/// A menu that opens at this height.
pub(super) fn open(menu: Menu) -> Msg {
    Msg::Sidebar(SidebarMsg::Menu(menu))
}

/// The saved or shown project whose folder a run works in.
fn project_holding(projects: &[Project], folder: &str) -> Option<String> {
    projects
        .iter()
        .find(|p| crate::recent::same(&p.folder, folder))
        .map(|p| p.id.clone())
}

fn run_project(
    runs: &[std::sync::Arc<dawsha_orchestrator::Run>],
    projects: &[Project],
    id: &str,
) -> bool {
    runs.iter()
        .any(|run| project_holding(projects, &run.project).as_deref() == Some(id))
}

#[cfg(test)]
mod finished_tests {
    use super::{add_finished, partition_finished};
    use crate::frame::model::{Session, State};
    use crate::frame::rows::Row;

    #[test]
    fn finished_sessions_leave_the_project_line_and_count_in_their_group() {
        let session = Session {
            pane: 0,
            id: 41,
            title: "Review".into(),
            project: "shop".into(),
            state: State::Idle,
            secs: 0,
            at: 0,
        };
        let mut rows = vec![
            Row::Project {
                id: "shop".into(),
                quiet: false,
            },
            Row::NoSessions("shop".into()),
        ];
        add_finished(&mut rows, &[session], &[], false);
        assert_eq!(
            rows,
            vec![
                Row::Project {
                    id: "shop".into(),
                    quiet: false,
                },
                Row::FinishedHead {
                    id: "shop".into(),
                    count: 1,
                },
            ]
        );
    }

    #[test]
    fn finished_sessions_leave_normal_rows_but_starred_sessions_stay() {
        let session = |id| Session {
            pane: 0,
            id,
            title: format!("Session {id}"),
            project: "shop".into(),
            state: State::Idle,
            secs: 0,
            at: 0,
        };
        let (finished, normal) = partition_finished(
            vec![session(1), session(2)],
            &std::collections::HashSet::from([1, 2]),
            &std::collections::HashSet::from([2]),
        );
        assert_eq!(finished.iter().map(|s| s.id).collect::<Vec<_>>(), [1]);
        assert_eq!(normal.iter().map(|s| s.id).collect::<Vec<_>>(), [2]);
    }
}
