//! A pane's tab row, shown once it has a second tab (Electron's `.tabs`).

use crate::app::carry::{CarryMsg, Thing};
use crate::app::pane_menu::Sub;
use crate::app::sidebar::Menu;
use crate::app::tabs::{group_of, members, TabsMsg, BAR};
use crate::app::{App, Msg};
use crate::theme::{GAP, PANE_HEADER};
use crate::ui::drag::{drag, Mark};
use crate::ui::look::alpha;
use crate::ui::tokens::{SP2, SP3};
use crate::ui::{self, icons, IconSize, Ink, Look, Role};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Padding, Rectangle};

/// What a tab holds besides its name: mark, gaps, padding and the close button.
const EXTRA: f32 = 70.0;
const WIDEST: f32 = 180.0;
const ADD: f32 = 30.0;

/// The tab row of pane `i`, which stands at `rect`; None while it has one tab.
pub(super) fn bar<'a>(
    app: &'a App,
    i: usize,
    rect: Rectangle,
    look: &Look,
) -> Option<Element<'a, Msg>> {
    let group = group_of(app.panes.get(i)?);
    let tabs = members(app, group);
    if tabs.len() < 2 {
        return None;
    }
    let look = *look;
    let room = (rect.width - ADD - 2.0 * SP3) / tabs.len() as f32;
    let name_room = (room.min(WIDEST) - EXTRA).max(12.0);
    let mut line = row![]
        .spacing(2)
        .height(Length::Fill)
        .align_y(Alignment::Center);
    for at in tabs {
        line = line.push(tab(app, at, at == i, name_room, &look));
    }
    let session = app.panes[i].snapshot.session.0;
    let right = app.sidebar_width() + GAP + rect.x + rect.width - SP3;
    let top = app.top_height() + GAP + rect.y + PANE_HEADER + BAR;
    let menu = Msg::Tabs(TabsMsg::Picker(session, right, top));
    let open = app.pane_menu.sub == Some(Sub::Terminal)
        && matches!(app.sidebar.menu, Some(Menu::Pane(id, ..)) if id == session);
    line = line.push(ui::icon_btn(
        &look,
        icons::PLUS,
        "New terminal in this pane",
        IconSize::Sm,
        open,
        Some(menu),
    ));
    let face = container(line)
        .width(Length::Fill)
        .height(Length::Fixed(BAR - 1.0))
        .padding(Padding::from([0.0, 6.0]))
        .clip(true);
    Some(column![face, ui::seam(&look)].into())
}

fn tab<'a>(app: &'a App, i: usize, active: bool, room: f32, look: &Look) -> Element<'a, Msg> {
    let pane = &app.panes[i];
    let session = pane.snapshot.session.0;
    let ink = if active && !pane.ended() {
        Ink::Text
    } else {
        Ink::Text3
    };
    let name = ui::fit_width(&pane.name, room, Role::Label, None);
    let mut face = row![
        super::pane_head::mark_box(look, app, pane.kind),
        ui::line(look, Role::Label, ink, name),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    if active {
        face = face.push(ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Close tab",
            IconSize::Sm,
            false,
            Some(Msg::AskClose(i)),
        ));
    }
    let accent = look.p.accent;
    let under = ui::pane::tab_line(look, active);
    let body = column![
        container(face)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center),
        under
    ]
    .width(Length::Shrink);
    let body = container(body)
        .height(Length::Fill)
        .padding(Padding::from([0.0, SP2]));
    let thing = Thing::Tab(session);
    let landing = app.carry.landing() == Some(&thing);
    let held = app.carry.held.as_ref() == Some(&thing);
    drag(body)
        .on_click(Msg::Tabs(TabsMsg::Show(session)))
        .source(
            Msg::Carry(CarryMsg::Start(thing.clone())),
            Msg::Carry(CarryMsg::Drop),
        )
        .target(move |over| Msg::Carry(CarryMsg::Over(thing.clone(), over)))
        .mark(landing.then_some((Mark::Before, accent)))
        .veil(held.then(|| alpha(look.p.raised, 45.0)))
        .into()
}
