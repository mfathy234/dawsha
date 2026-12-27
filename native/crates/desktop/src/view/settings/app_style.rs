//! Settings > Appearance: the Desktop app style, the panes and the frame.

use super::{choice, toggle, Item, Keys};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::appearance::{Appearance, FrameStyle, PaneStyle, RailIcons};
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, row};
use iced::Length;

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

pub(super) fn desktop_card<'a>(app: &App, look: &Look) -> Item<'a> {
    let now = app.settings.appearance;
    let on = now == Appearance::DESKTOP && app.settings.warm_tone;
    let classic = now == Appearance::default() && !app.settings.warm_tone;
    let words = column![
        ui::t(look, Role::CardTitle, "Desktop app style"),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Turns on Quiet panes, Sidebar frame and Warm tone in one step."
        ),
    ]
    .spacing(ui::tokens::SP1)
    .width(Length::Fill);
    let state: iced::Element<'a, Msg> = if on {
        ui::tc(look, Role::Label, Ink::Accent, "On").into()
    } else {
        ui::btn(look, Kind::Primary, "Use it")
            .on_press(send(SettingsMsg::DesktopStyle(true)))
            .into()
    };
    let back = ui::btn(look, Kind::Default, "Back to Classic")
        .on_press_maybe((!classic).then(|| send(SettingsMsg::DesktopStyle(false))));
    let face = row![words, state, back]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center)
        .padding([ui::tokens::SP3, ui::tokens::SP4]);
    let toggle = send(SettingsMsg::DesktopStyle(!on));
    Item::new(
        "Desktop app style Use it Back to Classic",
        face,
        Keys::press(Some(toggle)),
    )
}

pub(super) fn panes_row<'a>(app: &App, look: &Look) -> Item<'a> {
    let panes = app.settings.appearance.panes;
    choice(
        look,
        "Panes",
        Some("Quiet: rounded panes, a calmer header, and one line that sums up the last reply with Review, Commit and Undo.".into()),
        [("Classic", PaneStyle::Classic), ("Quiet", PaneStyle::Quiet)]
            .into_iter()
            .map(|(label, style)| (label, panes == style, send(SettingsMsg::Panes(style))))
            .collect(),
        true,
    )
}

pub(super) fn frame_row<'a>(app: &App, look: &Look) -> Item<'a> {
    let frame = app.settings.appearance.frame;
    choice(
        look,
        "Frame",
        Some("Sidebar: New session, Search and the Sessions, Missions, Files, Work and Skills tabs move into the sidebar, and the top bar goes away.".into()),
        [("Top bar", FrameStyle::TopBar), ("Sidebar", FrameStyle::Sidebar)]
            .into_iter()
            .map(|(label, style)| (label, frame == style, send(SettingsMsg::Frame(style))))
            .collect(),
        true,
    )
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
}

/// Only Windows has a title bar to merge.
pub(super) fn title_bar_row<'a>(app: &App, look: &Look) -> Option<Item<'a>> {
    let on = app.settings.merged_title_bar;
    cfg!(windows).then(|| {
        toggle(
            look,
            "Window buttons in Dawsha's bar",
            Some("Minimize, maximize and close stand at the end of Dawsha's own bar, and you move the window by the bar's free places. Off brings back the Windows title bar.".into()),
            on,
            Some(send(SettingsMsg::MergedTitleBar(!on))),
        )
    })
}
