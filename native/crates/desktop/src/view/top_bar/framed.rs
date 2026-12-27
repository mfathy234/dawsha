//! The Sidebar frame's slim row over the work: the layouts at its start, what waits and the usage rings at its end.

use super::{context, is_sessions, limits, plan::plan};
use crate::app::{App, Layout, Msg};
use crate::theme::{Palette, FRAME_BAR};
use crate::ui::tokens::{H_MD, SP1, SP2, SP3};
use crate::ui::{self, icons, Kind, Look, Size};
use crate::updates::{pill_label, show_pill, UpdateStatus};
use iced::alignment::Vertical;
use iced::widget::{container, responsive, row, Space};
use iced::{Element, Length, Padding};

/// Whether the Side panel's toggle stands in the row. The Side panel layout closes from the panel itself.
fn has_panel_toggle(app: &App) -> bool {
    let beside = app.layout == Layout::Panel && app.side_shown(app.sessions_room());
    is_sessions(app.layout) && !app.show_settings && !beside
}

/// Beside the session tabs there is room for one ring per agent only.
const RINGS_ONLY: limits::Parts = limits::Parts {
    words: false,
    both: false,
};

/// The room the rings and the panel toggle take beside the session tabs.
pub(in crate::view) fn rings_room(app: &App) -> f32 {
    let all = limits::usage(app);
    let rings = if all.is_empty() {
        0.0
    } else {
        limits::width(&all, RINGS_ONLY) + SP3
    };
    rings + H_MD + SP3 + app.caption_room()
}

pub(in crate::view) fn frame_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    responsive(move |size| bar_at(app, p, size.width))
        .height(Length::Shrink)
        .into()
}

fn bar_at(app: &App, p: Palette, width: f32) -> Element<'_, Msg> {
    let look = Look::new(p);
    let tabs = app.top_height() == 0.0;
    // Over the tab row the parts end where the terminals do, not on the panel beside them.
    let beside = if tabs && is_sessions(app.layout) && !app.show_settings {
        app.beside_width(app.sessions_room())
    } else {
        0.0
    };
    // The window's own buttons stand over the docked panel's end when it is the last thing in the window.
    let end = if app.drawer_shown() && !app.show_settings && app.recording_replay.is_none() {
        0.0
    } else {
        app.caption_room()
    };
    let mut shown = plan(app, width);
    shown.view_word = width >= 640.0;
    let mut bar = row![].spacing(SP2).align_y(Vertical::Center);
    if is_sessions(app.layout) && !app.show_settings && !tabs {
        bar = bar.push(context(app, &look, &shown));
    }
    bar = bar.push(Space::new().width(Length::Fill));
    if app.waiting > 0 && !tabs {
        let verb = if app.waiting == 1 { "needs" } else { "need" };
        bar = bar.push(
            ui::chip(
                &look,
                ui::Tone::Needs,
                format!("{} {verb} you", app.waiting),
            )
            .size(ui::ChipSize::Lg)
            .on_press(Msg::PetPressed),
        );
    }
    if show_pill(&app.update) && !tabs {
        let action = match app.update.status {
            UpdateStatus::Available => Some(Msg::ShowUpdateOffer),
            UpdateStatus::Ready | UpdateStatus::Error => Some(Msg::UpdatePressed),
            _ => None,
        };
        bar = bar.push(
            ui::btn(&look, Kind::Default, pill_label(&app.update))
                .size(Size::Sm)
                .on_press_maybe(action),
        );
    }
    let usage = limits::usage(app);
    if !usage.is_empty() && app.layout != Layout::Files {
        let parts = if !tabs && width >= 640.0 {
            shown.limits
        } else {
            RINGS_ONLY
        };
        bar = bar.push(limits::rings(app, &look, usage, parts));
    }
    if has_panel_toggle(app) {
        bar = bar.push(ui::icon_toggle(
            &look,
            icons::PANEL_RIGHT,
            "Session panel",
            app.panel.open,
            Some(Msg::TogglePanel),
        ));
    }
    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(FRAME_BAR))
        .padding(Padding {
            top: SP1,
            right: SP3 + beside.max(end),
            bottom: 0.0,
            left: SP3,
        })
        .align_y(Vertical::Center)
        .into()
}
