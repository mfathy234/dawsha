//! Settings > Appearance: the Desktop app style, the panes and the frame.

use super::{choice, toggle, Item, Keys};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::appearance::{Appearance, FrameStyle, PaneStyle, RailIcons};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::widget::row;

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

pub(super) fn desktop_card<'a>(app: &App, look: &Look) -> Item<'a> {
    let now = app.settings.appearance;
    let on = now == Appearance::DESKTOP && app.settings.warm_tone;
    let classic = now == Appearance::default() && !app.settings.warm_tone;
    let state: iced::Element<'a, Msg> = if on {
        ui::tc(look, Role::Label, Ink::Accent, "On").into()
    } else {
        ui::btn(look, Kind::Primary, "Use it")
            .on_press(send(SettingsMsg::DesktopStyle(true)))
            .into()
    };
    let back = ui::btn(look, Kind::Default, "Back to Classic")
        .on_press_maybe((!classic).then(|| send(SettingsMsg::DesktopStyle(false))));
    let buttons = row![state, back]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    super::line(
        look,
        "Desktop app style",
        Some("Turns on Quiet panes, Sidebar frame and Warm tone in one step.".into()),
        buttons,
        Keys::press(Some(send(SettingsMsg::DesktopStyle(!on)))),
    )
    .icon(icons::MONITOR)
}

pub(super) fn panes_row<'a>(app: &App, look: &Look) -> Item<'a> {
    let panes = app.settings.appearance.panes;
    choice(
        look,
        "Panes",
        Some(
            "Quiet: rounded panes, a calmer header, and one line that sums up the last reply."
                .into(),
        ),
        [("Classic", PaneStyle::Classic), ("Quiet", PaneStyle::Quiet)]
            .into_iter()
            .map(|(label, style)| (label, panes == style, send(SettingsMsg::Panes(style))))
            .collect(),
        true,
    )
    .icon(icons::LAYOUT)
}

pub(super) fn frame_row<'a>(app: &App, look: &Look) -> Item<'a> {
    let frame = app.settings.appearance.frame;
    choice(
        look,
        "Frame",
        Some("Sidebar: New session, Search and the pages move into the sidebar, and the top bar goes away.".into()),
        [("Top bar", FrameStyle::TopBar), ("Sidebar", FrameStyle::Sidebar)]
            .into_iter()
            .map(|(label, style)| (label, frame == style, send(SettingsMsg::Frame(style))))
            .collect(),
        true,
    ).icon(icons::WINDOW)
}

pub(super) fn rail_row<'a>(app: &App, look: &Look) -> Item<'a> {
    let now = app.settings.rail_icons;
    choice(
        look,
        "Project icons in the folded sidebar",
        Some("How large they are when the sidebar shows only icons.".into()),
        RailIcons::ALL
            .into_iter()
            .map(|size| {
                (
                    size.label(),
                    now == size,
                    send(SettingsMsg::RailIcons(size)),
                )
            })
            .collect(),
        true,
    )
    .icon(icons::PANEL_LEFT)
}

/// Only Windows has a title bar to merge.
pub(super) fn title_bar_row<'a>(app: &App, look: &Look) -> Option<Item<'a>> {
    let on = app.settings.merged_title_bar;
    cfg!(windows).then(|| {
        toggle(
            look,
            "Window buttons in Dawsha's bar",
            Some(
                "Move the window by the bar's free places. Off brings back the Windows title bar."
                    .into(),
            ),
            on,
            Some(send(SettingsMsg::MergedTitleBar(!on))),
        )
        .icon(icons::WINDOW_MAXIMIZE)
    })
}
