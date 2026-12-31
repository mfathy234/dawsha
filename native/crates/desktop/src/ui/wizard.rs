//! The parts of a step-by-step page: its head with the step marks, its scrolling body and foot, and the fields, choice rows
//! and lists the steps are made of.

use super::look::{alpha, mix, Look};
use super::tokens::*;
use super::typo::Role;
use super::{fonts, Ink};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::LineHeight;
use iced::widget::{
    checkbox, column, container, overlay::menu, pick_list, row, scrollable, stack, text,
    text_editor, Space,
};
use iced::{Background, Border, Element, Length, Padding, Pixels};

/// The widest the content of a page grows.
const CONTENT: f32 = 960.0;
/// One step mark's column: the longest name with its number.
const STEP: f32 = 92.0;
/// The narrowest the page's title gets before the steps go under it.
const TITLE_MIN: f32 = 260.0;
/// The number circle of a step.
const MARK: f32 = 18.0;
/// The height of a drop-down.
const DROPDOWN: f32 = 40.0;
/// The line of text in a field.
const LINE: f32 = 20.0;

/// The side padding of a page `width` wide.
pub fn pad(width: f32) -> f32 {
    ((width - CONTENT) / 2.0).max(SP6)
}

/// The step marks: passed steps from `first` on go back when pressed.
pub fn steps<'a, M: Clone + 'a>(
    look: &Look,
    names: &[&'static str],
    current: usize,
    first: usize,
    on_back: impl Fn(usize) -> M,
) -> Element<'a, M> {
    // Each step takes its own words' width, so the gaps between them are equal.
    let mut list = row![].spacing(SP4);
    for (i, name) in names.iter().enumerate() {
        let ink = if i == current {
            look.accent_ink
        } else if i < current {
            look.p.text
        } else {
            look.p.text2
        };
        let look_of = *look;
        let number = container(
            text((i + 1).to_string())
                .size(FS0)
                .line_height(LineHeight::Absolute(Pixels(FS0)))
                .font(fonts::ui())
                .color(if i == current { look.p.on_accent } else { ink }),
        )
        .center_x(Length::Fixed(MARK))
        .center_y(Length::Fixed(MARK))
        .style(move |_| {
            let (fill, edge) = if i == current {
                (Some(look_of.p.accent), 0.0)
            } else if i < current {
                (Some(look_of.accent_soft), 0.0)
            } else {
                (None, 1.0)
            };
            container::Style {
                background: fill.map(Background::Color),
                border: Border {
                    color: look_of.line_strong,
                    width: edge,
                    radius: R_PILL.into(),
                },
                ..container::Style::default()
            }
        });
        let face = row![
            number,
            text(*name)
                .size(FS1)
                .line_height(LineHeight::Absolute(Pixels(MARK)))
                .font(fonts::ui())
                .color(ink)
        ]
        .spacing(6)
        .align_y(Vertical::Center);
        let item: Element<'a, M> = if i < current && i >= first {
            super::press::press(face)
                .padding(0)
                .on_press(on_back(i))
                .style(|_, _| iced::widget::button::Style::default())
                .into()
        } else {
            face.into()
        };
        list = list.push(container(item).padding(Padding {
            bottom: SP2,
            ..Padding::ZERO
        }));
    }
    list.wrap().into()
}

/// The page's head: the title with the steps at its end, or over them when the two do not fit side by side.
pub fn head<'a, M: 'a>(
    look: &Look,
    title: &'static str,
    steps: Element<'a, M>,
    width: f32,
) -> Element<'a, M> {
    let side = pad(width);
    let title = text(title)
        .size(24)
        .line_height(LineHeight::Absolute(Pixels(29.0)))
        .font(fonts::ui_semi())
        .color(look.p.text);
    let needed = TITLE_MIN + SP4 + 6.0 * STEP + 5.0 * SP2;
    let content: Element<'a, M> = if width - 2.0 * side >= needed {
        row![container(title).width(Length::Fill), steps]
            .spacing(SP4)
            .align_y(Vertical::Center)
            .into()
    } else {
        column![title, steps].spacing(SP4).into()
    };
    column![
        container(content).width(Length::Fill).padding(Padding {
            top: SP4,
            left: side,
            right: side,
            bottom: SP3,
        }),
        super::card::seam(look)
    ]
    .into()
}

/// The page: its head, the step's content scrolling under it, and the foot.
pub fn page<'a, M: 'a>(
    look: &Look,
    id: &'static str,
    width: f32,
    head: Element<'a, M>,
    body: Vec<Element<'a, M>>,
    foot: Element<'a, M>,
) -> Element<'a, M> {
    let side = pad(width);
    let inner = container(column(body).spacing(SP3))
        .width(Length::Fill)
        .padding(Padding::from([SP4, side]));
    column![head, super::scroll_named(look, id, inner), foot]
        .height(Length::Fill)
        .into()
}

/// The foot: the first action at the start, the rest at the end, with an optional note beside them.
pub fn foot<'a, M: 'a>(
    look: &Look,
    width: f32,
    note: Option<Element<'a, M>>,
    start: Element<'a, M>,
    end: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let between: Element<'a, M> = match note {
        Some(note) => container(note)
            .width(Length::Fill)
            .max_height(36.0)
            .align_x(Horizontal::Right)
            .clip(true)
            .into(),
        None => Space::new().width(Length::Fill).into(),
    };
    let mut actions = row![start, between].spacing(10).align_y(Vertical::Center);
    for item in end {
        actions = actions.push(item);
    }
    let fill = look.p.surface;
    column![
        super::card::seam(look),
        super::card::region(fill, actions)
            .width(Length::Fill)
            .padding(Padding::from([SP3, pad(width)]))
    ]
    .into()
}

/// A bar across the top of a page: a tick box with its help beside it, on the pane colour over a seam.
pub fn access_bar<'a, M: Clone + 'a>(
    look: &Look,
    label: &'static str,
    help: &'static str,
    on: bool,
    on_toggle: impl Fn(bool) -> M + 'a,
) -> Element<'a, M> {
    let content = row![
        super::check(look, label, on, on_toggle),
        text(help)
            .size(FS1)
            .line_height(LineHeight::Absolute(Pixels(18.0)))
            .font(fonts::ui())
            .color(look.p.text2)
            .width(Length::Fill)
    ]
    .spacing(SP4)
    .align_y(Vertical::Center);
    column![
        super::card::region(look.p.surface, content)
            .width(Length::Fill)
            .padding(Padding::from([SP2, SP4])),
        super::card::seam(look)
    ]
    .into()
}

/// A step's section heading.
pub fn heading<'a, M: 'a>(look: &Look, words: impl Into<String>) -> Element<'a, M> {
    super::typo::tc(look, Role::DialogTitle, Ink::Text, words.into()).into()
}

/// A paragraph of help or facts, muted.
pub fn hint<'a, M: 'a>(look: &Look, words: impl Into<String>) -> Element<'a, M> {
    super::typo::tc(
        look,
        Role::Body,
        Ink::Text2,
        format!("\u{200E}{}", words.into()),
    )
    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
    .width(Length::Fill)
    .into()
}

/// A field: its name over its control.
pub fn labelled<'a, M: 'a>(
    look: &Look,
    name: &'static str,
    control: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    column![super::typo::t(look, Role::Body, name), control.into()]
        .spacing(6)
        .width(Length::Fill)
        .into()
}

/// A field of several lines in the interface face, `rows` lines high.
pub fn area<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    rows: u16,
) -> Element<'a, M> {
    let look = *look;
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .on_action(on_action)
        .font(fonts::ui())
        .size(FS2)
        .line_height(LineHeight::Absolute(Pixels(LINE)))
        .height(Length::Fixed(f32::from(rows) * LINE + 18.0))
        .padding(Padding::from([SP2, 11.0]))
        .style(move |_, status| {
            let focused = matches!(status, text_editor::Status::Focused { .. });
            text_editor::Style {
                background: Background::Color(look.p.well),
                border: Border {
                    color: if focused { look.field_focus } else { look.seam },
                    width: if focused { 2.0 } else { 1.0 },
                    radius: R_TILE.into(),
                },
                placeholder: look.p.text3,
                value: look.p.text,
                selection: alpha(look.p.accent, 35.0),
            }
        })
        .into()
}

/// A round-ended drop-down as wide as its place.
pub fn dropdown<'a, M: Clone + 'a>(
    look: &Look,
    choices: Vec<super::Choice>,
    selected: &str,
    on_pick: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let current = choices.iter().find(|item| item.value == selected).cloned();
    let values = choices.iter().map(|item| item.value.clone()).collect();
    let on_pick: std::rc::Rc<dyn Fn(String) -> M + 'a> = std::rc::Rc::new(on_pick);
    let by_key = on_pick.clone();
    let list = pick_list(choices, current, move |choice: super::Choice| {
        on_pick(choice.value)
    })
    .width(Length::Fill)
    .handle(pick_list::Handle::None)
    .padding(Padding {
        top: (DROPDOWN - LINE) / 2.0,
        bottom: (DROPDOWN - LINE) / 2.0,
        left: SP3,
        right: SP7,
    })
    .text_size(Pixels(FS2))
    .text_line_height(LineHeight::Absolute(Pixels(LINE)))
    .font(fonts::ui())
    .style(move |_, status| pick_list::Style {
        text_color: look.p.text,
        placeholder_color: look.p.text3,
        handle_color: look.p.text2,
        background: Background::Color(match status {
            pick_list::Status::Active => look.p.well,
            _ => mix(look.p.text, look.p.well, 7.0),
        }),
        border: Border {
            color: look.field_ring,
            width: 1.0,
            radius: R_PILL.into(),
        },
    })
    .menu_style(move |_| menu::Style {
        text_color: look.p.text,
        background: Background::Color(look.p.pop),
        border: Border {
            color: look.line_strong,
            width: 1.0,
            radius: R_CONTROL.into(),
        },
        selected_text_color: look.p.text,
        selected_background: Background::Color(look.accent_soft),
        shadow: iced::Shadow::default(),
    });
    let chevron = container(super::icon_sized(
        super::icons::CHEVRON_DOWN,
        ICON_SM,
        look.p.text2,
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Horizontal::Right)
    .align_y(Vertical::Center)
    .padding(Padding {
        right: SP4,
        ..Padding::ZERO
    });
    stack![
        super::picker::keyed(list, values, selected, by_key),
        chevron
    ]
    .into()
}

/// A ticked choice with an optional second line; pressing anywhere on it toggles. `listed` pads it as a list's row.
pub fn choice_row<'a, M: Clone + 'a>(
    look: &Look,
    name: impl Into<String>,
    detail: Option<String>,
    on: bool,
    message: M,
    listed: bool,
) -> Element<'a, M> {
    let look_of = *look;
    let toggled = message.clone();
    let mark = checkbox(on)
        .size(if look_of.pixel() { 18.0 } else { 14.0 })
        .on_toggle(move |_| toggled.clone())
        .style(move |_, _| checkbox::Style {
            background: Background::Color(if on {
                look_of.p.accent
            } else {
                look_of.p.surface
            }),
            icon_color: look_of.p.on_accent,
            border: Border {
                color: if on {
                    look_of.p.accent
                } else {
                    look_of.line_strong
                },
                width: if look_of.pixel() {
                    look_of.edge().1
                } else {
                    1.0
                },
                radius: if look_of.sharp() { 0.0 } else { R_MICRO }.into(),
            },
            text_color: None,
        });
    let mut words = column![super::typo::t(look, Role::Body, name.into())];
    if let Some(detail) = detail {
        words = words.push(super::typo::tc(look, Role::Secondary, Ink::Text2, detail));
    }
    let face = row![mark, words.width(Length::Fill)]
        .spacing(SP2)
        .align_y(Vertical::Center);
    let hover = look.hover;
    super::press::press(face)
        .width(Length::Fill)
        .padding(if listed {
            Padding::from([SP2, SP3])
        } else {
            Padding::ZERO
        })
        .on_press(message)
        .style(move |_, status| iced::widget::button::Style {
            background: (listed && matches!(status, iced::widget::button::Status::Hovered))
                .then_some(Background::Color(hover)),
            text_color: look_of.p.text,
            ..iced::widget::button::Style::default()
        })
        .into()
}

/// A bordered list that scrolls inside itself past `height`.
pub fn list_box<'a, M: 'a>(look: &Look, rows: Vec<Element<'a, M>>, height: f32) -> Element<'a, M> {
    let look = *look;
    container(
        scrollable(column(rows))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(6).scroller_width(6),
            ))
            .style(move |theme, status| super::layout::scroll_style(&look, theme, status)),
    )
    .width(Length::Fill)
    .max_height(height)
    .padding(1)
    .style(move |_| container::Style {
        border: Border {
            color: look.seam,
            width: 1.0,
            radius: R_TILE.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// A scroll region no taller than `height`, with the thin scrollbar.
pub fn capped<'a, M: 'a>(
    look: &Look,
    content: impl Into<Element<'a, M>>,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    container(
        scrollable(content)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(6).scroller_width(6),
            ))
            .style(move |theme, status| super::layout::scroll_style(&look, theme, status)),
    )
    .max_height(height)
    .into()
}

/// The preview of an import: a ringed note on the pane colour.
pub fn note_box<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(SP3)
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.surface)),
            border: Border {
                color: look.ring,
                width: 1.0,
                radius: R_CARD.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A task in the plan's list: its id, its name on one line and what it still needs.
pub fn task_item<'a, M: Clone + 'a>(
    look: &Look,
    id: String,
    name: String,
    detail: String,
    selected: bool,
    message: M,
) -> Element<'a, M> {
    let look_of = *look;
    let ink = if selected {
        look.accent_ink
    } else {
        look.p.text
    };
    let face = row![
        super::typo::tc(look, Role::MonoSm, Ink::Text2, id),
        column![
            super::typo::fitted(look, Role::Body, ink, name),
            super::typo::tc(look, Role::Secondary, Ink::Text2, detail)
        ]
        .width(Length::Fill)
    ]
    .spacing(SP2);
    super::press::press(face)
        .width(Length::Fill)
        .padding(Padding::from([SP2, 11.0]))
        .on_press(message)
        .style(move |_, status| {
            let fill = if selected {
                Some(alpha(look_of.accent_ink, 10.0))
            } else {
                matches!(status, iced::widget::button::Status::Hovered).then_some(look_of.hover)
            };
            iced::widget::button::Style {
                background: fill.map(Background::Color),
                text_color: look_of.p.text,
                border: Border {
                    radius: R_PILL.into(),
                    ..Border::default()
                },
                ..iced::widget::button::Style::default()
            }
        })
        .into()
}
