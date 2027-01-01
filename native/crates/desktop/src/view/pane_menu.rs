//! Draws the pane header's "…" menu: under its button, above it when there is more room there, and
//! scrolling inside what room there is. The accounts a new session can start on are drawn the same way.

use super::home_marks;
use crate::app::pane_menu::{Item, PaneMenuMsg, Row, SCROLL_ID};
use crate::app::sidebar::{Menu, SidebarMsg};
use crate::app::{App, Msg};
use crate::ui::tokens::{H_LG, ICON_MD, SP1, SP2, SP_H};
use crate::ui::{self, Anchor, Ink, Look, Role};
use iced::widget::{column, container, mouse_area, Space};
use iced::{Element, Length};

pub(super) const WIDTH: f32 = 280.0;
const HEADING: f32 = 28.0;
const SEPARATOR: f32 = 9.0;
/// The gap to the button and to the window's edge.
const GAP_BUTTON: f32 = 4.0;
const MARGIN: f32 = 8.0;
/// A header button's height and the space under it.
const BUTTON_AND_FOOT: f32 = 36.0;

/// Where the menu goes and how tall it may be: below the button when it fits or there is more room
/// there, else above it.
fn place(window: f32, under: f32, tall: f32) -> (f32, f32) {
    let below = under + GAP_BUTTON;
    let button_top = under - BUTTON_AND_FOOT;
    let room_below = window - MARGIN - below;
    let room_above = button_top - GAP_BUTTON - MARGIN;
    if tall <= room_below || room_below >= room_above {
        (below, tall.min(room_below))
    } else {
        let shown = tall.min(room_above);
        (button_top - GAP_BUTTON - shown, shown)
    }
}

fn height(row: &Row) -> f32 {
    match row {
        Row::Heading(_) | Row::Refused(_) => HEADING,
        Row::Separator => SEPARATOR,
        Row::Item(_) => H_LG,
    }
}

pub(super) fn popup<'a>(
    app: &'a App,
    look: &Look,
    menu: &Menu,
    list: Vec<Row>,
    (right, under): (f32, f32),
) -> Element<'a, Msg> {
    let tall = list.iter().map(|row| height(row) + SP_H).sum::<f32>() - SP_H + 2.0 * SP1;
    let (top, shown) = place(app.window.height, under, tall);
    let mut at = 0;
    let mut items = column![].spacing(SP_H);
    let mut lit = None;
    for (child, each) in list.into_iter().enumerate() {
        items = items.push(match each {
            Row::Heading(words) => container(ui::line(
                look,
                Role::Caption,
                Ink::Text3,
                crate::shortcuts::shown(words),
            ))
            .padding([0.0, SP2])
            .center_y(Length::Fixed(HEADING))
            .into(),
            Row::Refused(words) => container(ui::line(look, Role::Caption, Ink::Needs, words))
                .padding([0.0, SP2])
                .center_y(Length::Fixed(HEADING))
                .into(),
            Row::Separator => ui::menu_separator(look),
            Row::Item(item) => {
                if item.press.is_some() && at == app.pane_menu.cursor {
                    lit = Some(child);
                }
                let here = item.press.is_some().then_some(at);
                at += usize::from(here.is_some());
                let face = entry(app, look, *item);
                match here {
                    Some(row) => mouse_area(face)
                        .on_enter(Msg::PaneMenu(PaneMenuMsg::Point(row)))
                        .into(),
                    None => face,
                }
            }
        });
    }
    let mark = ui::slide::Mark::Row {
        fill: look.hover,
        inset: 0.0,
        radius: ui::tokens::R_TILE,
    };
    let items = ui::slide::glide(items, lit, app.pane_menu.cursor, mark);
    let face = ui::menu::menu_scroll(look, (WIDTH, shown.max(0.0)), SCROLL_ID, items.into());
    let close = Msg::Sidebar(SidebarMsg::Menu(menu.clone()));
    let x = (right - WIDTH).min(app.window.width - WIDTH - MARGIN);
    // The menu's own keys take Escape: it leaves a submenu before it closes the menu.
    let face = ui::focus::layer(face);
    ui::popup_layer(face, Anchor::At(x.max(MARGIN), top), close)
}

fn entry<'a>(app: &App, look: &Look, item: Item) -> Element<'a, Msg> {
    let faint = if item.press.is_some() && item.danger {
        look.p.err
    } else {
        look.p.text3
    };
    // The sub-menus have no icons; this window's own entries keep the column of the others.
    let disc = item.face.map(|face| {
        let tint = ui::account_tint(look, &face.color);
        ui::account_disc(look, face.initials, tint, ICON_MD)
    });
    let lead: Option<Element<'a, Msg>> = match (item.mark, item.icon) {
        _ if disc.is_some() => disc,
        (Some(kind), _) => Some(home_marks::agent_mark(look, kind, app.settings.theme)),
        (None, Some(icon)) => Some(ui::icon_sized(icon, ICON_MD, faint)),
        (None, None) => app.pane_menu.sub.is_none().then(|| Space::new().into()),
    };
    let action = ui::menu::Action {
        label: item.label,
        hint: item.hint,
        danger: item.danger,
        checked: item.checked,
        current: false,
        reason: item.reason,
        press: item.press,
    };
    ui::menu::menu_action(look, lead, action)
}
