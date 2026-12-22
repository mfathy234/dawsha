//! Empty, loading and error states, and callouts.

use super::icons;
use super::look::{alpha, mix, Ink, Look};
use super::tokens::*;
use super::typo::{line, t, tc, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, scrollable, Space};
use iced::{Background, Border, Element, Length, Padding};

/// An empty state inside a pane, panel, card or settings page: start-aligned, says what will appear and how.
pub fn empty<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    sentence: impl Into<String>,
    actions: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut col = column![
        tc(look, Role::DialogTitle, Ink::Text, title.into()).font(super::fonts::ui_medium()),
        container(tc(look, Role::Body, Ink::Text3, sentence.into())).max_width(360.0),
    ]
    .spacing(SP1);
    if !actions.is_empty() {
        let mut buttons = row![].spacing(SP2);
        for action in actions {
            buttons = buttons.push(action);
        }
        col = col
            .push(Space::new().height(Length::Fixed(SP2)))
            .push(buttons);
    }
    container(col).padding(SP6).width(Length::Fill).into()
}

/// The one-line empty state of a Home card.
pub fn empty_line<'a, M: 'a>(look: &Look, sentence: impl Into<String>) -> Element<'a, M> {
    tc(look, Role::Body, Ink::Text3, sentence.into()).into()
}

/// A first-run empty page: centred, with an icon in a round well.
pub fn empty_page<'a, M: 'a>(
    look: &Look,
    icon: icons::Icon,
    title: impl Into<String>,
    sentence: impl Into<String>,
    actions: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let fill = look.fill_neutral;
    let mark = container(super::icon_sized(icon, ICON_XL, look.p.text2))
        .center_x(Length::Fixed(44.0))
        .center_y(Length::Fixed(44.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let mut buttons = column![].spacing(SP2).align_x(iced::Alignment::Center);
    for action in actions {
        buttons = buttons.push(action);
    }
    let mut col = column![mark, tc(look, Role::DialogTitle, Ink::Text, title.into())]
        .spacing(SP3)
        .align_x(iced::Alignment::Center);
    let sentence = sentence.into();
    if !sentence.is_empty() {
        col = col
            .push(container(tc(look, Role::Body, Ink::Text3, sentence).center()).max_width(360.0));
    }
    let col = col.push(buttons);
    container(col).center(Length::Fill).into()
}

/// A single value or button still loading: an inline mark and label.
pub fn loading<'a, M: 'a>(look: &Look, label: impl Into<String>) -> Element<'a, M> {
    row![
        super::spinner::spinner(look),
        line(look, Role::Secondary, Ink::Text3, label.into())
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

/// A placeholder bar the size of the text it stands for.
pub fn skeleton<'a, M: 'a>(look: &Look, width: Length, height: f32) -> Element<'a, M> {
    let fill = look.fill_neutral;
    container(Space::new().width(width).height(Length::Fixed(height)))
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: R_BADGE.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A pane or card that failed: what happened, the detail in a mono well, and what to do.
pub fn error_block<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    what: impl Into<String>,
    detail: Option<String>,
    actions: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let mut col = column![
        row![
            super::icon_sized(icons::CIRCLE_ALERT, ICON_MD, look.p.err),
            tc(look, Role::DialogTitle, Ink::Text, title.into()).font(super::fonts::ui_medium())
        ]
        .spacing(SP2)
        .align_y(Vertical::Center),
        container(tc(look, Role::Body, Ink::Text2, what.into())).max_width(MEASURE),
    ]
    .spacing(SP2);
    if let Some(detail) = detail {
        let well = look.p.well;
        let edge = look.line;
        col = col.push(
            container(scrollable(t(look, Role::MonoSm, detail)).height(Length::Shrink))
                .max_height(6.0 * 16.0 + 20.0)
                .padding(Padding::from([10.0, SP3]))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(well)),
                    border: Border {
                        color: edge,
                        width: 1.0,
                        radius: R_TILE.into(),
                    },
                    ..container::Style::default()
                }),
        );
    }
    if !actions.is_empty() {
        let mut buttons = row![].spacing(SP2);
        for action in actions {
            buttons = buttons.push(action);
        }
        col = col.push(buttons);
    }
    container(col).padding(SP6).width(Length::Fill).into()
}

/// How serious a callout is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Plain information.
    Info,
    /// Something needs the user.
    Warning,
    /// Something failed.
    Error,
}

/// A note that does not block: an icon, a sentence and an optional action.
pub fn callout<'a, M: 'a>(
    look: &Look,
    severity: Severity,
    sentence: impl Into<String>,
    action: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let p = look.p;
    let (fill, icon, ink) = match severity {
        Severity::Info => (p.raised, icons::INFO, p.text2),
        Severity::Warning => (look.needs_soft, icons::CIRCLE_ALERT, look.needs_ink),
        Severity::Error => (mix(p.err, p.surface, 11.0), icons::CIRCLE_ALERT, p.err),
    };
    let mut content = row![
        super::icon_sized(icon, ICON_MD, ink),
        container(t(look, Role::Body, sentence.into())).width(Length::Fill)
    ]
    .spacing(10)
    .align_y(Vertical::Center);
    if let Some(action) = action {
        content = content.push(action);
    }
    let edge = alpha(ink, 25.0);
    container(content)
        .padding(Padding::from([SP3, SP4]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: edge,
                width: 1.0,
                radius: R_CARD.into(),
            },
            ..container::Style::default()
        })
        .into()
}
