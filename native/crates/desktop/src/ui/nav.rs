//! The top bar's view switch: words in pills, or icons on a narrow window with the current view
//! still in words.

use super::icons::Icon;
use super::look::Look;
use super::tokens::*;
use super::typo::{plain, Role};
use iced::alignment::Vertical;
use iced::widget::{container, row};
use iced::{Background, Border, Color, Element, Length, Padding};

/// One view of the switch.
pub struct NavEntry<M> {
    /// The word.
    pub label: &'static str,
    /// The icon that stands for it on a narrow window.
    pub icon: Icon,
    /// Whether this is the current view.
    pub current: bool,
    /// Opens the view.
    pub on_press: M,
}

/// The view switch. `icons` shows every view but the current one as its icon, with a tooltip.
pub fn nav<'a, M: Clone + 'a>(
    look: &Look,
    entries: Vec<NavEntry<M>>,
    icons: bool,
) -> Element<'a, M> {
    let look = *look;
    let chosen = entries.iter().position(|entry| entry.current);
    let mut strip = row![].spacing(SP_H).align_y(Vertical::Center);
    for entry in entries {
        let current = entry.current;
        let words = !icons || current;
        let ink = if current {
            look.p.on_accent
        } else {
            look.p.text2
        };
        let face: Element<'a, M> = if words {
            container(plain(Role::Label, entry.label))
                .height(Length::Fill)
                .align_y(Vertical::Center)
                .into()
        } else {
            container(super::icon_sized(entry.icon, ICON_MD, ink))
                .center(Length::Fill)
                .into()
        };
        let button = super::press::press(face)
            .height(Length::Fixed(30.0))
            .width(if words {
                Length::Shrink
            } else {
                Length::Fixed(H_LG)
            })
            .padding(Padding::from([0.0, if words { SP3 } else { 0.0 }]))
            .on_press(entry.on_press)
            .style(move |_, status| {
                let (bg, ink) = match (current, status) {
                    // The sliding pill under the strip paints the current view's fill.
                    (true, _) => (Color::TRANSPARENT, look.p.on_accent),
                    (false, iced::widget::button::Status::Hovered) => (look.hover, look.p.text),
                    (false, iced::widget::button::Status::Pressed) => (look.press, look.p.text),
                    _ => (Color::TRANSPARENT, look.p.text2),
                };
                iced::widget::button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: ink,
                    border: Border {
                        radius: R_PILL.into(),
                        ..Border::default()
                    },
                    ..iced::widget::button::Style::default()
                }
            });
        strip = strip.push(if words {
            Element::from(button)
        } else {
            super::tip_on(&look, button, entry.label)
        });
    }
    let pill = super::slide::Mark::Pill {
        fill: look.p.accent,
        edge: Color::TRANSPARENT,
        radius: R_PILL,
    };
    let strip = super::slide::slide(strip, chosen, pill);
    container(strip)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::TRANSPARENT)),
            ..container::Style::default()
        })
        .into()
}
