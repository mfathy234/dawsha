//! A 28 px row of the Files explorer: marks, a name, a quiet folder beside it and what trails it.

use super::look::{Ink, Look};
use super::tokens::{R_CONTROL, SP2};
use super::typo::{fit_width, line, text_width, Role};
use iced::alignment::Vertical;
use iced::widget::{container, mouse_area, responsive, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// One explorer row.
pub struct FileRow<'a, M> {
    /// Columns before the name: indent, chevron and mark.
    pub lead: Element<'a, M>,
    /// The file or folder name.
    pub name: String,
    /// The folder of a flat row, shown quietly after the name.
    pub folder: String,
    /// The Git letter or a count at the row's end.
    pub trailing: Option<Element<'a, M>>,
    /// Whether this row is the chosen one.
    pub selected: bool,
    /// What a click does.
    pub on_press: M,
    /// What a right click does.
    pub on_right_press: Option<M>,
}

/// The name and quiet folder, each cut with "…" to what `width` has room for.
fn words<'a, M: 'a>(look: &Look, name: &str, folder: &str, width: f32) -> Element<'a, M> {
    // The name wins: the folder is cut first, and dropped when nothing is left for it.
    let name = fit_width(name, width, Role::Body, None);
    let rest = width - text_width(&name, Role::Body, None) - SP2;
    let mut words = row![line(look, Role::Body, Ink::Text, name)]
        .spacing(SP2)
        .height(Length::Fill)
        .align_y(Vertical::Center);
    if !folder.is_empty() && rest > SP2 * 2.0 {
        let folder = fit_width(folder, rest, Role::Secondary, None);
        words = words.push(line(look, Role::Secondary, Ink::Text3, folder));
    }
    words.into()
}

/// Draws an explorer row.
pub fn file_row<'a, M: Clone + 'a>(look: &Look, item: FileRow<'a, M>) -> Element<'a, M> {
    let look = *look;
    // The mark keeps an Arabic name laid out left to right, so its extension stays at the end.
    let name = format!("\u{200E}{}", item.name);
    let folder = item.folder;
    let words = responsive(move |size| words(&look, &name, &folder, size.width));
    let mut content = row![item.lead, container(words).width(Length::Fill).clip(true)]
        .spacing(6)
        .align_y(Vertical::Center);
    if let Some(trailing) = item.trailing {
        content = content.push(trailing);
    } else {
        content = content.push(Space::new());
    }
    let selected = item.selected;
    let button = super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .row()
    .width(Length::Fill)
    .height(Length::Fixed(28.0))
    .padding(Padding::from([0.0, SP2]))
    .on_press(item.on_press)
    .style(move |_, status| iced::widget::button::Style {
        background: Some(Background::Color(match status {
            _ if selected => look.accent_soft,
            iced::widget::button::Status::Hovered => look.hover,
            iced::widget::button::Status::Pressed => look.press,
            _ => Color::TRANSPARENT,
        })),
        text_color: look.p.text,
        border: Border {
            radius: R_CONTROL.into(),
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    });
    match item.on_right_press {
        Some(message) => mouse_area(button).on_right_press(message).into(),
        None => button.into(),
    }
}
