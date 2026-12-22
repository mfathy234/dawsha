//! Small pieces shared by the tool pages.

use crate::app::{tools::ToolsMsg, Msg};
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Alignment, Element, Length};

/// A message of the Tools workspace.
pub(super) fn msg(message: ToolsMsg) -> Msg {
    Msg::Tools(message)
}

/// A column title with things on its right, as tall as a small button row.
pub(super) fn heading<'a>(
    look: &Look,
    title: &'a str,
    trailing: Vec<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let mut line = row![
        ui::line(look, Role::CardTitle, Ink::Text, title),
        Space::new().width(Length::Fill)
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    for item in trailing {
        line = line.push(item);
    }
    line.height(Length::Shrink).into()
}

/// The red line under a field.
pub(super) fn error_line<'a>(look: &Look, sentence: impl Into<String>) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Danger, sentence.into()).into()
}

/// A muted sentence.
pub(super) fn note<'a>(look: &Look, sentence: impl Into<String>) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text3, sentence.into()).into()
}

/// Two parts side by side in equal columns, or one above the other when `side_by_side` is off.
pub(super) fn pair<'a>(
    side_by_side: bool,
    first: Element<'a, Msg>,
    second: Element<'a, Msg>,
) -> Element<'a, Msg> {
    if side_by_side {
        row![
            iced::widget::container(first).width(Length::Fill),
            iced::widget::container(second).width(Length::Fill)
        ]
        .spacing(ui::tokens::SP3)
        .into()
    } else {
        column![first, second].spacing(ui::tokens::SP3).into()
    }
}

/// Whether two 280 px columns fit.
pub(super) fn two_fit(width: f32) -> bool {
    width >= 2.0 * 280.0 + ui::tokens::SP3
}
