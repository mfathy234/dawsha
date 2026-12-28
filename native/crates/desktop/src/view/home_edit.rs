//! Customizing Home: the bar with the layouts and the cards that can be added back, each card's handle and remove
//! button, and Undo.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::companion_prefs::Who;
use crate::home_layout::widget_title;
use crate::home_layout::PRESETS;
use crate::theme::Palette;
use crate::ui::{self, dash, icons, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Row, Space};
use iced::{Element, Length};

fn send(message: HomeBoardMsg) -> Msg {
    Msg::HomeBoard(message)
}

/// The handle a card is dragged by.
pub(super) fn handle(id: &'static str, p: Palette) -> Element<'static, Msg> {
    dash::drag_handle(
        &Look::new(p),
        send(HomeBoardMsg::Drag(id)),
        send(HomeBoardMsg::Drop),
    )
}

/// The remove button's tooltip, which names the card.
fn remove_tip(id: &str, who: Who) -> &'static str {
    match id {
        "away" => "Remove While you were away",
        "welcome" => "Remove Welcome",
        "pip" => who.remove_label(),
        "limits" => "Remove Agent limits",
        "day" => "Remove Your day",
        "needs" => "Remove Needs you",
        "pr" => "Remove Pull request",
        "upnext" => "Remove Up next",
        "tokens" => "Remove Tokens today",
        "sessions" => "Remove Live sessions",
        "recap" => "Remove What I worked on",
        "week" => "Remove This week",
        "usage" => "Remove Usage",
        "scheduled" => "Remove Scheduled",
        "ports" => "Remove Dev ports",
        _ => "Remove card",
    }
}

/// The button that takes a card off Home.
pub(super) fn remove_tool(id: &'static str, who: Who, p: Palette) -> Element<'static, Msg> {
    ui::icon_btn(
        &Look::new(p),
        icons::CLOSE,
        remove_tip(id, who),
        ui::IconSize::Sm,
        false,
        Some(send(HomeBoardMsg::Remove(id))),
    )
}

/// What the last change to the cards was, with Undo.
pub(super) fn undo_toast(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let undo = app.home.board.undo.as_ref()?;
    let look = Look::new(p);
    Some(ui::toast(
        &look,
        ui::Severity::Info,
        undo.text.clone(),
        vec![ui::btn(&look, Kind::Default, "Undo")
            .on_press(send(HomeBoardMsg::Undo))
            .into()],
        send(HomeBoardMsg::DismissUndo),
    ))
}

fn label(look: &Look, text: &'static str) -> Element<'static, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text3, text).into()
}

/// The layouts, the density, "Open Home at start", Reset, Done and the cards that are not on Home.
pub(super) fn edit_bar(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let layout = &app.settings.home_layout;
    let presets = ui::segmented(
        &look,
        ui::SegStyle::Quiet,
        true,
        PRESETS
            .iter()
            .map(|preset| {
                let on = preset.widgets() == layout.widgets;
                ui::segment(preset.title, on, send(HomeBoardMsg::Preset(preset.id)))
            })
            .collect(),
    );
    let density = ui::segmented(
        &look,
        ui::SegStyle::Quiet,
        true,
        [("Comfortable", false), ("Compact", true)]
            .into_iter()
            .map(|(label, compact)| {
                let on = layout.compact == compact;
                ui::segment(label, on, send(HomeBoardMsg::Compact(compact)))
            })
            .collect(),
    );
    let head = row![
        label(&look, "Layout"),
        presets,
        Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Ghost, "Reset")
            .icon(icons::REFRESH)
            .size(ui::Size::Sm)
            .on_press(send(HomeBoardMsg::Reset)),
        ui::btn(&look, Kind::Primary, "Done")
            .icon(icons::CHECK)
            .size(ui::Size::Sm)
            .on_press(send(HomeBoardMsg::Customize(false))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let options = row![
        label(&look, "Density"),
        density,
        Space::new().width(Length::Fill),
        ui::check(
            &look,
            "Open Home at start",
            layout.open_on_start,
            |on| send(HomeBoardMsg::OpenOnStart(on))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let hint = label(
        &look,
        "Drag to move, drag a corner to resize. Tab picks a card: arrows move it, Shift+arrows resize it.",
    );
    let hidden = layout.hidden();
    let gallery: Element<'static, Msg> = if hidden.is_empty() {
        label(&look, "Every card is on Home.")
    } else {
        hidden
            .into_iter()
            .fold(Row::new().spacing(ui::tokens::SP2), |list, info| {
                list.push(ui::tip_on(
                    &look,
                    ui::btn(
                        &look,
                        Kind::Default,
                        widget_title(info.id, app.settings.pip.who),
                    )
                    .icon(icons::PLUS)
                    .size(ui::Size::Sm)
                    .on_press(send(HomeBoardMsg::Add(info.id))),
                    info.description,
                ))
            })
            .wrap()
            .into()
    };
    container(column![head, options, hint, gallery].spacing(ui::tokens::SP3))
        .width(Length::Fill)
        .into()
}
