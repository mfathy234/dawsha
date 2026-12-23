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

use crate::app::sidebar::{projects, sessions, Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{sort_projects, zones, Session, Zones};
use crate::frame::project::Project;
use crate::frame::rows::{self as list, Input, Row};
use crate::theme::Palette;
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
