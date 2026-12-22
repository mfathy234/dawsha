//! The Board's rows: a person's avatar, a title with its build or state, and one line of facts under it.

use super::board_meta::{meta_line, MetaPart};
use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{fit_width, font_for, line, text_width, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The height of a Board row.
pub const BOARD_ROW: f32 = 63.0;
const LINE: f32 = 20.0;

/// The colour of the build or state words at the end of a title line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideTone {
    Good,
    Bad,
    Waiting,
    Quiet,
}

/// What one row shows.
pub struct BoardRow {
    pub name: String,
    pub title: String,
    pub unread: u64,
    /// The words at the end of the title line, when the row has them there.
    pub side: Option<(String, SideTone)>,
    pub meta: Vec<MetaPart>,
    /// Shown when the pointer rests on the facts; empty for none.
    pub tip: String,
}

fn title_line<'a, M: 'a>(
    look: &Look,
    title: String,
    unread: u64,
    side: Option<(String, SideTone)>,
) -> Element<'a, M> {
    let look = *look;
    iced::widget::responsive(move |size| {
        let new = (unread > 0).then(|| format!("{unread} new"));
        let used: f32 = new
            .iter()
            .chain(side.iter().map(|(words, _)| words))
            .map(|words| text_width(words, Role::Secondary, None) + SP2)
            .sum();
        let font = font_for(&title, super::fonts::ui_medium());
        let shown = fit_width(
            &title,
            (size.width - used).max(0.0),
            Role::SectionTitle,
            Some(font),
        );
        let mut head = row![line(&look, Role::SectionTitle, Ink::Text, shown).font(font)]
            .spacing(SP2)
            .height(Length::Fixed(LINE))
            .align_y(Vertical::Center);
        if let Some(new) = new {
            head = head.push(line(&look, Role::Secondary, Ink::Accent, new));
        }
        head = head.push(Space::new().width(Length::Fill));
        if let Some((words, tone)) = side.clone() {
            let ink = match tone {
                SideTone::Good => Ink::Accent,
                SideTone::Bad => Ink::Danger,
                SideTone::Waiting => Ink::Needs,
                SideTone::Quiet => Ink::Text3,
            };
            head = head.push(line(&look, Role::Secondary, ink, words));
        }
        head.into()
    })
    .height(Length::Fixed(LINE))
    .into()
}

/// A row's content: the avatar, the title line and the facts.
pub fn board_face<'a, M: 'a>(look: &Look, data: BoardRow) -> Element<'a, M> {
    let meta = meta_line(look, data.meta);
    let meta = if data.tip.is_empty() {
        meta
    } else {
        super::tip_on(look, meta, data.tip)
    };
    let words = column![title_line(look, data.title, data.unread, data.side), meta].spacing(3);
    container(
        row![super::avatar(look, &data.name), words]
            .spacing(SP3)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Vertical::Center)
    .into()
}

fn rounded(fill: Option<Color>) -> container::Style {
    container::Style {
        background: fill.map(Background::Color),
        border: Border {
            radius: R_TILE.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// One pressable pull request row: a hover wash, and a stronger one on the row the keyboard is on.
pub fn board_row<'a, M: Clone + 'a>(
    look: &Look,
    data: BoardRow,
    selected: bool,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(board_face(&look, data))
        .width(Length::Fill)
        .height(Length::Fixed(BOARD_ROW))
        .padding(Padding::from([0.0, SP3]))
        .on_press(press)
        .style(move |_, status| {
            let fill = if selected {
                Some(look.press)
            } else {
                (status == iced::widget::button::Status::Hovered).then_some(look.hover)
            };
            let style = rounded(fill);
            iced::widget::button::Style {
                background: style.background,
                border: style.border,
                text_color: look.p.text,
                ..iced::widget::button::Style::default()
            }
        })
        .into()
}

/// A story or task: the row, what stands beside it, and its detail when open, on one wash.
pub struct BoardItem<'a, M> {
    pub face: Element<'a, M>,
    pub aside: Element<'a, M>,
    pub detail: Option<Element<'a, M>>,
    pub selected: bool,
    pub hovered: bool,
    pub press: M,
    pub enter: M,
    pub exit: M,
}

/// The wash covers the row, the aside and the detail; only the row itself is pressed to open.
pub fn board_item<'a, M: Clone + 'a>(look: &Look, item: BoardItem<'a, M>) -> Element<'a, M> {
    let look = *look;
    let open = item.detail.is_some();
    let head = super::press::press(item.face)
        .width(Length::Fill)
        .height(Length::Fixed(BOARD_ROW))
        .padding(Padding {
            left: SP3,
            right: SP3,
            ..Padding::ZERO
        })
        .on_press(item.press)
        .style(move |_, _| iced::widget::button::Style {
            text_color: look.p.text,
            ..iced::widget::button::Style::default()
        });
    let mut content = column![row![head, item.aside].align_y(Vertical::Top)];
    if let Some(detail) = item.detail {
        content = content.push(detail);
    }
    let fill = if item.selected {
        Some(look.press)
    } else {
        (item.hovered || open).then_some(look.hover)
    };
    iced::widget::mouse_area(
        container(content)
            .width(Length::Fill)
            .style(move |_| rounded(fill)),
    )
    .on_enter(item.enter)
    .on_exit(item.exit)
    .into()
}

/// The ring the keyboard puts on a control it stands on.
pub fn focus_ring<'a, M: 'a>(
    look: &Look,
    on: bool,
    radius: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let color = if on { look.focus } else { Color::TRANSPARENT };
    container(content)
        .padding(2)
        .style(move |_| container::Style {
            border: Border {
                color,
                width: if on { 2.0 } else { 0.0 },
                radius: radius.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The open row's detail, set in under the row's words.
pub fn board_detail<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let _ = look;
    container(content)
        .width(Length::Fill)
        .padding(Padding {
            top: SP2,
            right: SP3,
            bottom: SP4,
            left: SP3 * 2.0 + SP6,
        })
        .into()
}

/// A row's shape in grey while the Board is first read.
pub fn board_skeleton<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    let bar = |share: u16, height: f32| {
        row![
            container(super::skeleton(look, Length::Fill, height))
                .width(Length::FillPortion(share)),
            Space::new().width(Length::FillPortion(100 - share))
        ]
    };
    let bars = column![bar(70, 12.0), bar(55, 10.0)].spacing(SP2);
    container(
        row![super::avatar(look, " "), bars]
            .spacing(SP3)
            .align_y(Vertical::Center),
    )
    .height(Length::Fixed(BOARD_ROW))
    .align_y(Vertical::Center)
    .padding(Padding::from([0.0, SP3]))
    .into()
}
