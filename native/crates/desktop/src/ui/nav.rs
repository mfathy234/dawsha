//! The top bar's switches. Views: words in pills, or icons on a narrow window with the current
//! view still in words. Layouts: icons with tooltips.

use super::chip::{counter, Tone};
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
    /// What waits in the view; shown while another view is open.
    pub count: usize,
}

/// The role of a page's name; the open page's is handwritten on Notebook.
pub fn word(current: bool) -> Role {
    if super::paper::sharp() {
        Role::Action
    } else if current && super::paper::on() {
        Role::Name
    } else {
        Role::Label
    }
}

/// The most room a page's number takes, with the gap before it.
pub const COUNT_ROOM: f32 = 30.0;

/// The number beside a page's name: a small round badge on the word's own middle line.
pub fn page_count<'a, M: 'a>(look: &Look, tone: Tone, count: usize) -> Element<'a, M> {
    counter(look, tone, count.min(99).to_string())
}

/// The view switch. `icons` shows every view but the current one as its icon, with a tooltip.
///
/// `wrap` takes each view's pill and its place in `entries`; `after` stands at the end of the strip.
pub fn nav<'a, M: Clone + 'a>(
    look: &Look,
    entries: Vec<NavEntry<M>>,
    icons: bool,
    mut wrap: impl FnMut(usize, Element<'a, M>) -> Element<'a, M>,
    after: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    let chosen = entries.iter().position(|entry| entry.current);
    let mut strip = row![].spacing(SP_H).align_y(Vertical::Center);
    for (at, entry) in entries.into_iter().enumerate() {
        let current = entry.current;
        let words = !icons || current;
        let ink = if current {
            look.chosen_colors().1
        } else {
            look.p.text2
        };
        let count =
            (!current && entry.count > 0).then(|| page_count(&look, Tone::Neutral, entry.count));
        let counted = count.is_some();
        let lead: Element<'a, M> = if words {
            plain(word(current), entry.label).into()
        } else {
            super::icon_sized(entry.icon, ICON_MD, ink)
        };
        let gap = if counted || (current && look.pixel()) {
            SP2
        } else {
            SP1
        };
        let mut inside = row![].spacing(gap).align_y(Vertical::Center);
        if current && look.pixel() {
            inside = inside.push(super::paper::arrow(ink));
        }
        inside = inside.push(lead);
        if let Some(count) = count {
            inside = inside.push(count);
        }
        let face: Element<'a, M> = container(inside)
            .height(Length::Fill)
            .center_x(if words { Length::Shrink } else { Length::Fill })
            .align_y(Vertical::Center)
            .into();
        let button = super::press::press(face)
            .height(Length::Fixed(30.0))
            .width(match (words, counted) {
                (true, _) => Length::Shrink,
                (false, true) => Length::Fixed(H_LG + COUNT_ROOM),
                (false, false) => Length::Fixed(H_LG),
            })
            .padding(Padding::from([0.0, if words { SP3 } else { 0.0 }]))
            .on_press(entry.on_press)
            .style(move |_, status| {
                let (bg, ink) = match (current, status) {
                    // The sliding pill under the strip paints the current view's fill.
                    (true, _) => (Color::TRANSPARENT, look.chosen_colors().1),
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
        strip = strip.push(wrap(at, super::spotlight::mark_view(entry.label, face)));
    }
    if let Some(after) = after {
        strip = strip.push(after);
    }
    use super::paper::Stuff;
    let pill = match look.stuff {
        Some(Stuff::Slate) => super::slide::Mark::Line {
            color: look.accent_ink,
        },
        stuff => super::slide::Mark::Pill {
            // Soft, so the solid accent is left to the page's main button.
            fill: look.chosen_colors().0,
            edge: match stuff {
                Some(Stuff::Paper) => look.edge().0,
                _ => Color::TRANSPARENT,
            },
            // A note stuck on Cork board's bar has corners.
            radius: if stuff == Some(Stuff::Cork) {
                2.0.into()
            } else {
                look.corners(R_PILL)
            },
        },
    };
    let strip = super::slide::slide(strip, chosen, pill);
    container(strip)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::TRANSPARENT)),
            ..container::Style::default()
        })
        .into()
}

/// The width of [`layout_switch`] over `count` layouts.
pub fn layout_switch_width(count: usize) -> f32 {
    count as f32 * (H_MD + SP_H)
}

/// The layout switch: an icon per layout with its tooltip. The open one is a neutral chip, so the accent marks only the
/// page.
pub fn layout_switch<'a, M: Clone + 'a>(
    look: &Look,
    entries: Vec<(NavEntry<M>, &'static str)>,
) -> Element<'a, M> {
    let mut strip = row![].spacing(SP_H).align_y(Vertical::Center);
    for (entry, tip) in entries {
        let press = Some(entry.on_press);
        strip = strip.push(super::icon_toggle(
            look,
            entry.icon,
            tip,
            entry.current,
            press,
        ));
    }
    strip.into()
}
