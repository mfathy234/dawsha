//! The Board's rows: a person's avatar, a title with its state, and one line of facts under it.

use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{line, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Element, Length, Padding};

/// The height of a Board row.
pub const BOARD_ROW: f32 = 64.0;
/// The height of the Board's header.
pub const BOARD_HEAD: f32 = 54.0;

/// What one row shows.
pub struct BoardRow {
    pub name: String,
    pub title: String,
    pub meta: String,
    pub side: String,
    /// The side words are an error.
    pub failed: bool,
    pub unread: u64,
    pub selected: bool,
    /// The row is open and its detail sits under it, so its lower corners are square.
    pub open: bool,
}

fn fill(
    look: &Look,
    on: bool,
    radius: iced::border::Radius,
) -> impl Fn(&iced::Theme) -> container::Style {
    let color = on.then_some(look.hover);
    move |_| container::Style {
        background: color.map(Background::Color),
        border: Border {
            radius,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// One pressable row.
pub fn board_row<'a, M: Clone + 'a>(look: &Look, data: BoardRow, press: M) -> Element<'a, M> {
    let look = *look;
    let mut head = row![super::fill_line(
        &look,
        Role::SectionTitle,
        Ink::Text,
        data.title
    )]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if data.unread > 0 {
        let new = format!("{} new", data.unread);
        head = head.push(line(&look, Role::Secondary, Ink::Accent, new));
    }
    let ink = if data.failed { Ink::Danger } else { Ink::Text3 };
    head = head.push(line(&look, Role::Secondary, ink, data.side));
    let words = column![
        head,
        super::fill_line(&look, Role::Secondary, Ink::Text3, data.meta)
    ]
    .spacing(3);
    let content = row![super::avatar(&look, &data.name), words]
        .spacing(SP3)
        .align_y(Vertical::Center);
    let (selected, open) = (data.selected, data.open);
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(BOARD_ROW))
    .padding(Padding::from([0.0, SP3]))
    .on_press(press)
    .style(move |_, status| iced::widget::button::Style {
        background: (selected || status == iced::widget::button::Status::Hovered)
            .then_some(Background::Color(look.hover)),
        text_color: look.p.text,
        border: Border {
            radius: iced::border::Radius {
                top_left: R_CONTROL,
                top_right: R_CONTROL,
                bottom_left: if open { 0.0 } else { R_CONTROL },
                bottom_right: if open { 0.0 } else { R_CONTROL },
            },
            ..Border::default()
        },
        ..iced::widget::button::Style::default()
    })
    .into()
}

/// The open row's detail, on the same fill as the row.
pub fn board_detail<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let radius = iced::border::Radius {
        top_left: 0.0,
        top_right: 0.0,
        bottom_left: R_CONTROL,
        bottom_right: R_CONTROL,
    };
    container(content)
        .width(Length::Fill)
        .padding(Padding {
            top: SP2,
            right: SP3,
            bottom: SP4,
            left: SP3 * 2.0 + H_MD,
        })
        .style(fill(look, true, radius))
        .into()
}

/// A section's heading: a chevron, the title and how many it holds. Pressing folds the section.
pub fn fold_head<'a, M: Clone + 'a>(
    look: &Look,
    title: &'a str,
    count: usize,
    open: bool,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    let chevron = if open {
        super::icons::CHEVRON_DOWN
    } else {
        super::icons::CHEVRON_RIGHT
    };
    let content = row![
        super::icon_sized(chevron, 12.0, look.p.text3),
        line(&look, Role::Label, Ink::Text, title),
        line(&look, Role::Secondary, Ink::Text3, count.to_string()),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    super::press::press(content)
        .padding(Padding::from([SP1, 0.0]))
        .on_press(press)
        .style(move |_, _| iced::widget::button::Style {
            text_color: look.p.text,
            ..iced::widget::button::Style::default()
        })
        .into()
}

/// A row's shape in grey while the Board is first read.
pub fn board_skeleton<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    let bars = column![
        super::skeleton(look, Length::Fixed(420.0), 12.0),
        super::skeleton(look, Length::Fixed(300.0), 10.0)
    ]
    .spacing(SP2);
    let dot = super::avatar(look, " ");
    container(
        row![dot, bars, Space::new().width(Length::Fill)]
            .spacing(SP3)
            .align_y(Vertical::Center),
    )
    .height(Length::Fixed(BOARD_ROW))
    .align_y(Vertical::Center)
    .padding(Padding::from([0.0, SP3]))
    .into()
}

/// The header's tabs, as tall as the header, the open one underlined. A tab is its words, its count and its message.
pub fn board_tabs<'a, M: Clone + 'a>(
    look: &Look,
    tabs: Vec<(&'a str, Option<usize>, bool, M)>,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP4);
    for (label, count, selected, press) in tabs {
        let ink = if selected { Ink::Text } else { Ink::Text2 };
        let mut words = row![line(&look, Role::Label, ink, label)]
            .spacing(6)
            .align_y(Vertical::Center);
        if let Some(count) = count {
            words = words.push(line(&look, Role::Secondary, Ink::Text3, count.to_string()));
        }
        let mark = if selected {
            look.p.accent
        } else {
            iced::Color::TRANSPARENT
        };
        let under = container(Space::new().width(Length::Fill).height(Length::Fixed(2.0))).style(
            move |_| container::Style {
                background: Some(Background::Color(mark)),
                ..container::Style::default()
            },
        );
        let face = column![
            container(words)
                .height(Length::Fixed(BOARD_HEAD - 2.0))
                .align_y(Vertical::Center)
                .padding(Padding::from([0.0, SP2])),
            under
        ]
        .width(Length::Shrink);
        strip = strip.push(super::press::press(face).padding(0).on_press(press).style(
            move |_, _| iced::widget::button::Style {
                text_color: look.p.text,
                ..iced::widget::button::Style::default()
            },
        ));
    }
    strip.into()
}

/// Words side by side of which one is on: no track, the chosen one on the hover fill.
pub fn flat_choices<'a, M: Clone + 'a>(
    look: &Look,
    height: f32,
    options: Vec<(&'a str, bool, M)>,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].spacing(SP_H);
    for (label, selected, press) in options {
        let ink = if selected { Ink::Text } else { Ink::Text3 };
        let face = container(line(&look, Role::Body, ink, label))
            .height(Length::Fill)
            .align_y(Vertical::Center);
        strip = strip.push(
            super::press::press(face)
                .height(Length::Fixed(height))
                .padding(Padding::from([0.0, SP3]))
                .on_press(press)
                .style(move |_, status| iced::widget::button::Style {
                    background: (selected || status == iced::widget::button::Status::Hovered)
                        .then_some(Background::Color(look.hover)),
                    text_color: look.p.text,
                    border: Border {
                        radius: R_CONTROL.into(),
                        ..Border::default()
                    },
                    ..iced::widget::button::Style::default()
                }),
        );
    }
    strip.into()
}
