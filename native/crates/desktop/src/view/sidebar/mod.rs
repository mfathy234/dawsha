//! The project sidebar: the find field, the projects with their sessions and the foot, or the rail
//! when folded. Built only from the design system.

mod broadcast;
mod care_dialogs;
mod care_rows;
mod frame;
mod menus;
mod rail;
mod rows;
mod session;

pub(super) use menus::layers;

use crate::app::carry::{CarryMsg, Thing};
use crate::app::sidebar::{projects, sessions, Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{sort_projects, zones, Entry, Session, Zones};
use crate::frame::project::Project;
use crate::frame::rows::{self as list, Input, Row};
use crate::theme::Palette;
use crate::ui::drag::{drag, Mark};
use crate::ui::{self, icons, IconSize, Look};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length};
use std::collections::HashSet;

/// The height of the head with the find field.
const HEAD: f32 = 50.0;

/// Everything the list is drawn from.
pub(super) struct Data {
    pub projects: Vec<Project>,
    pub sessions: Vec<Session>,
    pub zones: Zones,
    pub missing: HashSet<String>,
    pub rows: Vec<Row>,
    /// Snoozed sessions, which are left out of `sessions`.
    pub snoozed: Vec<Session>,
}

/// The recent folder that is this project's folder, as the settings spell it.
pub(super) fn recent_of<'a>(app: &'a App, folder: &str) -> Option<&'a String> {
    app.settings.recent_folders.iter().find(|recent| {
        crate::recent::clean(recent).is_some_and(|clean| clean.eq_ignore_ascii_case(folder))
    })
}

/// The picture the project is known by, when Home found or was given one.
pub(super) fn icon_of<'a>(app: &'a App, folder: &str) -> Option<&'a str> {
    let initials = |p: &&Project| p.initials() && p.folder.eq_ignore_ascii_case(folder);
    if app.settings.sidebar.projects.iter().any(|p| initials(&p)) {
        return None;
    }
    let recent = recent_of(app, folder)?;
    app.home.icon_paths.get(recent)?.as_deref()
}

/// Groups the projects and sessions into rows.
pub(super) fn data(app: &App) -> Data {
    let (snoozed, sessions): (Vec<Session>, Vec<Session>) =
        sessions(app).into_iter().partition(|s| {
            app.panes
                .get(s.pane)
                .is_some_and(|pane| pane.mine.snooze.is_some())
        });
    let prefs = &app.settings.sidebar;
    let projects = projects(app);
    let sorted = sort_projects(&projects, prefs.sort, &sessions);
    let filter = &app.sidebar.filter;
    let mut zones = zones(&sorted, &sessions, filter, prefs.hide_empty);
    let closed = crate::app::tabs::closed_sessions(app);
    let has_closed = |id: &str| closed.iter().any(|k| k.project == id);
    if filter.trim().is_empty() {
        keep_open(&mut zones, &sorted, prefs.hide_empty, has_closed);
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
    add_closed(&mut rows, has_closed);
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
            Row::Session { .. } | Row::NoSessions(_) | Row::Missing(_)
        );
        if !inside {
            if let Some(id) = project.take().filter(|id| open && has(id)) {
                closing(&mut out, id);
            }
            open = false;
        }
        match &row {
            Row::Project { id, .. } => project = Some(id.clone()),
            Row::Session { .. } | Row::NoSessions(_) => open = true,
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
        app.settings.sidebar.collapsed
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
        .on_press(Msg::SetLayout(if manage {
            crate::app::Layout::Grid
        } else {
            crate::app::Layout::Projects
        })),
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
            .height(Length::Fixed(44.0))
            .padding(iced::Padding::from([0.0, ui::tokens::SP2]))
            .align_y(iced::alignment::Vertical::Center),
    ]);
    let content = if app.settings.appearance.framed() {
        content.push(frame::bottom(app, &look))
    } else {
        content
    };
    ui::frame::column_surface(&look, ui::tokens::SIDEBAR, content)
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
        frame::TOP
    } else {
        ui::tokens::TOP_BAR
    }
}

/// Where a menu opened from row `at` hangs: just under the row.
pub(super) fn menu_top(app: &App, rows: &[Row], at: usize, scroll: f32) -> f32 {
    list_top(app) + HEAD + list::offset_of(rows, at + 1) - scroll
}

/// A menu that opens at this height.
pub(super) fn open(menu: Menu) -> Msg {
    Msg::Sidebar(SidebarMsg::Menu(menu))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use iced::advanced::layout::{Limits, Node};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::Tree;
    use iced::{Pixels, Size};

    fn lay_out(mut element: Element<'_, Msg>, height: f32) -> Node {
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            Default::default(),
            Pixels(13.0),
            Some("tiny-skia"),
        ))
        .expect("a software renderer");
        let mut tree = Tree::new(&element);
        let limits = Limits::new(Size::ZERO, Size::new(1000.0, height));
        element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits)
    }

    fn filled() -> App {
        let mut app = App::new(None, String::new(), Settings::default());
        for n in 0..39 {
            app.settings
                .sidebar
                .add_folder(&format!(r"C:\w\a-project-with-a-very-long-name-{n}"));
        }
        app.settings.sidebar.add_folder(r"C:\w\مشروع الفواتير");
        for session in 1..=60 {
            let id = dawsha_core::ids::SessionId(session);
            crate::app::apply(
                &mut app,
                dawsha_core::message::Message::Info {
                    session: id,
                    command: "claude.exe".into(),
                },
            );
            crate::app::apply(
                &mut app,
                dawsha_core::message::Message::Snapshot(dawsha_core::snapshot::Snapshot {
                    session: id,
                    generation: 1,
                    seq: 0,
                    cols: 20,
                    rows: 1,
                    lines: vec![String::new()],
                    styles: Vec::new(),
                    cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
                }),
            );
        }
        app
    }

    #[test]
    fn the_sidebar_keeps_its_width_and_the_head_is_one_line() {
        for app in [App::new(None, String::new(), Settings::default()), filled()] {
            let p = crate::theme::palette_of(&app.settings);
            for height in [600.0, 900.0] {
                let node = lay_out(sidebar(&app, p), height);
                assert_eq!(node.size().width, ui::tokens::SIDEBAR);
                let column = &node.children()[0].children()[0];
                let head = &column.children()[0].children()[0];
                assert!(head.size().height <= HEAD);
                let centre = head.size().height / 2.0;
                for part in head.children() {
                    let middle = part.bounds().y + part.size().height / 2.0;
                    assert!((middle - centre).abs() <= 1.0, "{middle} of {centre}");
                    assert!(part.bounds().x + part.size().width <= head.size().width + 0.5);
                }
            }
        }
    }

    #[test]
    fn only_the_rows_in_view_are_built() {
        let app = filled();
        let data = data(&app);
        assert!(data.rows.len() > 100);
        let window = list::visible(&data.rows, 0.0, 700.0);
        assert!(window.end - window.start < 30, "{window:?}");
    }
}
