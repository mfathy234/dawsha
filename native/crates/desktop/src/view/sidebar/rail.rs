//! The folded sidebar: a column of project tiles with their state marks and tooltips.

use super::{data, open, Data};
use crate::app::sidebar::{Hover, Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::frame::model::{monogram, project_color, project_state, ProjectState, State};
use crate::frame::project::Project;
use crate::ui::frame::RailTile;
use crate::ui::{self, icons, IconSize, Look};
use iced::widget::{column, container, mouse_area, Space};
use iced::{Alignment, Element, Length};

/// Tile height with the gap under it.
const STEP: f32 = 50.0;

fn states<'a>(data: &'a Data, project: &'a Project) -> impl Iterator<Item = State> + 'a {
    data.sessions
        .iter()
        .filter(move |s| s.project == project.id)
        .map(|s| s.state)
}

/// Projects that need you, then those with sessions, then the rest.
fn ordered(data: &Data) -> Vec<(usize, &Project)> {
    let mut all: Vec<(usize, &Project)> = data
        .zones
        .active
        .iter()
        .chain(&data.zones.pinned)
        .chain(&data.zones.quiet)
        .map(|entry| {
            let states: Vec<State> = states(data, &entry.project).collect();
            let group = if states.contains(&State::Needs) {
                0
            } else if states.iter().any(|&s| s != State::Exited) {
                1
            } else {
                2
            };
            (group, &entry.project)
        })
        .collect();
    all.sort_by_key(|(group, _)| *group);
    all
}

pub(super) fn rail<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let data = data(app);
    let focused = data
        .sessions
        .iter()
        .find(|s| s.pane == app.focused)
        .map(|s| s.project.clone());
    let mut tiles = column![].spacing(10).align_x(Alignment::Center);
    let mut before = None;
    let framed = app.settings.appearance.framed();
    let mut y = if framed {
        super::frame::RAIL_TOP
    } else {
        ui::tokens::TOP_BAR + 60.0
    } + ui::tokens::SP1;
    for (group, project) in ordered(&data) {
        if group == 2 && before.is_some_and(|b| b < 2) {
            tiles = tiles.push(divider(look));
            y += 12.0;
        }
        before = Some(group);
        let states: Vec<State> = states(&data, project).collect();
        let needs = states.iter().filter(|&&s| s == State::Needs).count();
        let tip = match project_state(&states) {
            Some(ProjectState::Needs(words)) => format!("{} · {words}", project.name),
            Some(ProjectState::Working) => format!("{} · working", project.name),
            _ => project.name.clone(),
        };
        let tile = RailTile {
            letters: monogram(&project.name),
            icon: super::icon_of(app, &project.folder).map(str::to_string),
            tip,
            color: project_color(&project.name, project.color.as_deref()),
            open: group < 2,
            working: states.contains(&State::Working),
            selected: focused.as_deref() == Some(project.id.as_str()),
            needs,
            unread: states.contains(&State::Done),
            hovered: app.sidebar.hover.as_ref() == Some(&Hover::Project(project.id.clone())),
        };
        let menu = open(Menu::Flyout(project.id.clone(), y));
        let hover = Hover::Project(project.id.clone());
        let tile: Element<'a, Msg> = mouse_area(ui::frame::rail_tile(look, tile, menu))
            .on_enter(Msg::Sidebar(SidebarMsg::Enter(hover.clone())))
            .on_exit(Msg::Sidebar(SidebarMsg::Leave(hover)))
            .into();
        tiles = tiles.push(super::carried_project(
            app,
            look,
            &project.id,
            tile,
            0.0,
            true,
        ));
        y += STEP;
    }
    let tool =
        |icon, tip, message| ui::icon_btn(look, icon, tip, IconSize::Lg, false, Some(message));
    let mut content = column![Space::new().height(Length::Fixed(ui::tokens::SP2))]
        .spacing(ui::tokens::SP1)
        .width(Length::Fill)
        .align_x(Alignment::Center);
    if framed {
        content = content.push(super::frame::rail_top(app, look));
    } else {
        content = content.push(tool(
            icons::EXPAND,
            "Expand sidebar",
            Msg::Sidebar(SidebarMsg::Collapse),
        ));
    }
    content = content
        .push(divider(look))
        .push(
            container(ui::scroll_bare(
                container(tiles)
                    .center_x(Length::Fill)
                    .padding([ui::tokens::SP1, 0.0]),
            ))
            .height(Length::Fill),
        )
        .push(divider(look))
        .push(tool(icons::PLUS, "Add project", Msg::PickFolder));
    if framed {
        content = content.push(tool(icons::SETTINGS, "Settings", Msg::ToggleSettings));
        content = content.push(tool(
            icons::EXPAND,
            "Expand sidebar",
            Msg::Sidebar(SidebarMsg::Collapse),
        ));
    }
    content = content.push(Space::new().height(Length::Fixed(ui::tokens::SP1)));
    ui::frame::column_surface(look, crate::theme::RAIL, content)
}

fn divider<'a>(look: &Look) -> Element<'a, Msg> {
    container(ui::seam(look)).width(Length::Fixed(32.0)).into()
}
