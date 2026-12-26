//! The parts of the bar's More menu: its pill, a hidden page's row and the pin that brings the page back.

use super::look::{Ink, Look};
use super::tokens::{H_LG, ICON_MD, ICON_SM, R_PILL, SP1, SP2, SP3};
use super::typo::{line, plain, Role};
use super::{icon_sized, icons};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, container, row, stack};
use iced::{Background, Border, Color, Element, Font, Length, Padding};

const PIN_PILL: f32 = 22.0;
const PIN_RADIUS: f32 = 6.0;

/// The More pill: the word, or on a narrow window its icon, then what waits on a hidden page.
pub fn more_pill<'a, M: Clone + 'a>(
    look: &Look,
    as_icon: bool,
    count: usize,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let lead: Element<'a, M> = if as_icon {
        icon_sized(icons::MORE, ICON_MD, look.p.text2)
    } else {
        plain(Role::Label, "More").into()
    };
    let mut inside = row![lead].spacing(SP1).align_y(Vertical::Center);
    if count > 0 {
        let count = line(&look, Role::MonoSm, Ink::Needs, count.min(99).to_string());
        inside = inside.push(count.font(Font {
            weight: iced::font::Weight::Medium,
            ..super::fonts::mono()
        }));
    }
    if !as_icon {
        inside = inside.push(icon_sized(icons::CHEVRON_DOWN, ICON_SM, look.p.text2));
    }
    let face = container(inside)
        .height(Length::Fill)
        .align_y(Vertical::Center);
    let padding = if as_icon {
        Padding::from([0.0, SP2])
    } else {
        Padding::ZERO.left(SP3).right(SP2)
    };
    let pill = super::press::press(face)
        .height(Length::Fixed(30.0))
        .padding(padding)
        .on_press(on_press)
        .style(move |_, status| {
            let (bg, ink) = match status {
                button::Status::Pressed => (look.press, look.p.text),
                button::Status::Hovered => (look.hover, look.p.text),
                _ if open => (look.hover, look.p.text),
                _ => (Color::TRANSPARENT, look.p.text2),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: ink,
                border: Border {
                    radius: R_PILL.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        });
    if as_icon && !open {
        super::tip_on(&look, pill, "More")
    } else {
        pill.into()
    }
}

/// A small pill with the pin: "Show in bar".
fn pin<'a, M: Clone + 'a>(look: &Look, label: &'static str, on_press: M) -> Element<'a, M> {
    let look = *look;
    let content = row![
        icon_sized(icons::PIN, ICON_SM, look.p.text2),
        line(&look, Role::Secondary, Ink::Text2, label),
    ]
    .spacing(SP1)
    .align_y(Vertical::Center);
    super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .height(Length::Fixed(PIN_PILL))
    .padding(Padding::from([0.0, SP2]))
    .on_press(on_press)
    .style(move |_, status| button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered => look.press,
            _ => look.fill_neutral,
        })),
        text_color: look.p.text2,
        border: Border {
            radius: PIN_RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    })
    .into()
}

/// A menu row that offers a second action under the pointer: `(label, message)` while `hovered`.
pub fn pin_row<'a, M: Clone + 'a>(
    look: &Look,
    content: Element<'a, M>,
    hovered: bool,
    (label, pinned): (&'static str, M),
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = super::press::press(
        container(content)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .menu_row()
    .width(Length::Fill)
    .height(Length::Fixed(H_LG))
    .padding(Padding::from([0.0, 10.0]))
    .on_press(on_press)
    .style(move |_, status| {
        let status = if hovered && status == button::Status::Active {
            button::Status::Hovered
        } else {
            status
        };
        super::menu::item_style(&look, false, status)
    });
    let mut layers = stack![face];
    if hovered {
        layers = layers.push(
            container(pin(&look, label, pinned))
                .width(Length::Fill)
                .height(Length::Fixed(H_LG))
                .padding(Padding::from([0.0, SP1]))
                .align_x(Horizontal::Right)
                .align_y(Vertical::Center),
        );
    }
    layers.into()
}
