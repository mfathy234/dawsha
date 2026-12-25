//! The panel docked at the right: the focused session's tabs, or its timeline.

use super::session_timeline::timeline_body;
use crate::app::{App, Msg};
use crate::panel::PanelTab;
use crate::theme::{Palette, GAP};
use crate::ui::{self, icons, IconSize, Look, Role};
use iced::widget::{container, row, Space};
use iced::{Element, Length, Padding};

pub(super) fn panel(app: &App, p: Palette) -> Element<'_, Msg> {
    if app.panel.tab != PanelTab::Timeline {
        let side = super::sessions::panel::panel(app, p, app.drawer_width());
        let side: Element<'_, Msg> = if app.columns().shared {
            // The database pane is behind: the switch brings it forward.
            let switch = container(super::db::beside::switch(app, p, app.drawer_width()))
                .padding(Padding::ZERO.left(GAP));
            iced::widget::column![switch, side].spacing(GAP).into()
        } else {
            side
        };
        return container(side)
            .padding(Padding {
                top: GAP,
                right: GAP,
                bottom: GAP,
                left: 0.0,
            })
            .height(Length::Fill)
            .into();
    }
    let look = Look::new(p);
    let header = row![
        ui::t(&look, Role::SectionTitle, "Timeline").width(Length::Fill),
        ui::icon_btn(
            &look,
            icons::CLOSE,
            "Close the panel",
            IconSize::Sm,
            false,
            Some(Msg::TogglePanel),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    ui::side_panel(
        &look,
        header.into(),
        Space::new().into(),
        timeline_body(app, p),
        None,
    )
}
