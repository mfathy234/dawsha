//! The shell drawer under a pane's terminal.

use super::terminal::{terminal_snapshot, Links};
use crate::app::drawer::{self, DrawerMsg};
use crate::app::{App, Msg};
use crate::pane::{Kind, Pane};
use crate::theme::{Palette, PANE_PAD};
use crate::ui::{self, icons, IconSize, Ink, Look, Role};
use iced::widget::{column, container, mouse_area, row};
use iced::{Alignment, Element, Length, Padding};

/// The grip's own range; a drag down from it makes the drawer smaller.
const MIRROR: f32 = 770.0;

pub(super) fn view<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    pane_height: f32,
    look: &Look,
    p: Palette,
) -> Option<Element<'a, Msg>> {
    let owner = pane.snapshot.session;
    let held = app.drawers.get(owner)?;
    let height = drawer::height(app, owner, pane_height);
    let grip = ui::height_grip(look, MIRROR - height, |mirrored| {
        Msg::Drawer(DrawerMsg::Height(MIRROR - mirrored))
    });
    let folder = crate::recent::label(&held.folder);
    let other = if held.commands.is_some() {
        "Live shell"
    } else {
        "Commands"
    };
    let head = row![
        ui::line(look, Role::Label, Ink::Text, "Shell"),
        container(ui::fit_line(look, Role::Caption, Ink::Text3, folder)).width(Length::Fill),
        ui::btn(look, ui::Kind::Ghost, other)
            .size(ui::Size::Sm)
            .on_press_maybe(
                held.session
                    .is_some()
                    .then_some(Msg::Drawer(DrawerMsg::Commands(i)))
            ),
        ui::btn(look, ui::Kind::Ghost, "New session here")
            .size(ui::Size::Sm)
            .on_press(Msg::Drawer(DrawerMsg::NewSession(i))),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Hide shell",
            IconSize::Sm,
            false,
            Some(Msg::Drawer(DrawerMsg::Toggle(i))),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let head = container(head)
        .height(Length::Fixed(drawer::HEAD))
        .padding(Padding::from([0.0, ui::tokens::SP2]))
        .align_y(iced::alignment::Vertical::Center);
    let screen: Element<'a, Msg> = match held.snapshot.as_ref() {
        Some(snapshot) => terminal_snapshot(
            app,
            snapshot,
            Kind::Shell,
            None,
            held.focused && i == app.focused,
            Links::default(),
            p,
        ),
        None => ui::loading(look, "Starting the shell…"),
    };
    let lines = (app.cell().1 * 3.0).max(1.0);
    let session = held.session;
    let screen = mouse_area(
        container(screen)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(PANE_PAD)
            .clip(true),
    )
    .on_press(Msg::Drawer(DrawerMsg::Focus(i)))
    .on_scroll(move |delta| match (session, delta) {
        (Some(session), iced::mouse::ScrollDelta::Lines { y, .. }) => {
            Msg::Drawer(DrawerMsg::Wheel(session, (y * 3.0).round() as i32))
        }
        (Some(session), iced::mouse::ScrollDelta::Pixels { y, .. }) => {
            Msg::Drawer(DrawerMsg::Wheel(session, (y * 3.0 / lines).round() as i32))
        }
        (None, _) => Msg::Drawer(DrawerMsg::Focus(i)),
    });
    let body: Element<'a, Msg> = match held.commands.as_ref() {
        Some(commands) => mouse_area(
            container(super::drawer_commands::list(app, look, i, commands))
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Msg::Drawer(DrawerMsg::Focus(i)))
        .into(),
        None => screen.into(),
    };
    let content = column![grip, ui::seam(look), head, body];
    Some(
        container(content)
            .width(Length::Fill)
            .height(Length::Fixed(height))
            .clip(true)
            .into(),
    )
}
