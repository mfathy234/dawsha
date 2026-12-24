//! The top bar's switches. Views: words in pills, or icons on a narrow window with the current
//! view still in words. Layouts: icon and word, or the icon alone.

use super::icons::Icon;
use super::look::Look;
use super::tokens::*;
use super::typo::{plain, Role};
use iced::alignment::Vertical;
use iced::widget::{button, container, row};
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
            look.accent_ink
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
                    (true, _) => (Color::TRANSPARENT, look.accent_ink),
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
        let face = if words {
            Element::from(button)
        } else {
            super::tip_on(&look, button, entry.label)
        };
        strip = strip.push(super::spotlight::mark_view(entry.label, face));
    }
    let pill = super::slide::Mark::Pill {
        // Soft, so the solid accent is left to the page's main button.
        fill: look.accent_soft,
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

/// The layout icon's size, and the space between it and its word.
const LAYOUT_ICON: f32 = 15.0;
const LAYOUT_GAP: f32 = 6.0;
/// The layout pill's side padding with and without its word.
const LAYOUT_PAD: f32 = 10.0;
const LAYOUT_PAD_BARE: f32 = 8.0;

/// The width of [`layout_switch`] over `labels`.
pub fn layout_switch_width(labels: &[&str], words: bool) -> f32 {
    labels
        .iter()
        .map(|label| {
            if words {
                2.0 * LAYOUT_PAD
                    + LAYOUT_ICON
                    + LAYOUT_GAP
                    + super::typo::text_width(label, Role::Label, None)
            } else {
                2.0 * LAYOUT_PAD_BARE + LAYOUT_ICON
            }
        })
        .sum()
}

/// The layout switch: a pill per layout with no tray round them. The open one has the soft accent
/// fill. Each entry comes with its tooltip; `words` adds the word after the icon.
pub fn layout_switch<'a, M: Clone + 'a>(
    look: &Look,
    entries: Vec<(NavEntry<M>, &'static str)>,
    words: bool,
) -> Element<'a, M> {
    let look = *look;
    let mut strip = row![].align_y(Vertical::Center);
    for (entry, tip) in entries {
        let current = entry.current;
        let ink = if current {
            look.accent_ink
        } else {
            look.p.text2
        };
        let mut face = row![super::icon_sized(entry.icon, LAYOUT_ICON, ink)]
            .spacing(LAYOUT_GAP)
            .align_y(Vertical::Center);
        if words {
            face = face.push(plain(Role::Label, entry.label));
        }
        let pad = if words { LAYOUT_PAD } else { LAYOUT_PAD_BARE };
        let pill = super::press::press(
            container(face)
                .height(Length::Fill)
                .align_y(Vertical::Center),
        )
        .height(Length::Fixed(30.0))
        .padding(Padding::from([0.0, pad]))
        .on_press(entry.on_press)
        .style(move |_, status| {
            let (bg, ink) = match (current, status) {
                (true, _) => (look.accent_soft, look.accent_ink),
                (false, button::Status::Hovered) => (look.hover, look.p.text),
                (false, button::Status::Pressed) => (look.press, look.p.text),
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
        strip = strip.push(super::tip_on(&look, pill, tip));
    }
    strip.into()
}
