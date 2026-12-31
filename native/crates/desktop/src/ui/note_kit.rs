//! The pieces of the Notes page and tab: the round check, the link chip, its menu rows, rows and cards that open, and
//! the text boxes of an item.

use super::look::Ink;
use super::look::{alpha, Look};
use super::tokens::{R_PILL, R_POP, R_TILE, SP1, SP2, SP_H};
use super::typo::Role;
use iced::widget::{button, container, rich_text, row, span, text_editor, Space};
use iced::{Background, Border, Color, Element, Length, Padding};

/// The side of the round check and the width of an item's lead.
pub const CHECK: f32 = 18.0;
/// The height of a link chip and the pills beside it.
pub const CHIP: f32 = 24.0;
const MARK: f32 = 16.0;
const BODY_HIGH: f32 = 150.0;
const TASK_TITLE_LOW: f32 = 56.0;
const PAGE_TITLE: f32 = 24.0;
const NOTE_TITLE: f32 = 20.0;
const NOTE_BODY: f32 = 14.0;

fn surface(look: &Look, fill: Color, edge: Color, radius: f32) -> button::Style {
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: look.p.text,
        border: Border {
            color: edge,
            width: 1.0,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

fn hovered(look: &Look, status: button::Status, rest: Color) -> Color {
    match status {
        button::Status::Hovered => look.hover,
        button::Status::Pressed => look.press,
        _ => rest,
    }
}

/// The heading of the page.
pub fn title<'a, M: 'a>(look: &Look, words: &'static str) -> Element<'a, M> {
    if look.sharp() {
        return super::typo::t(look, Role::PageTitle, words).into();
    }
    iced::widget::text(words)
        .size(PAGE_TITLE)
        .font(super::fonts::ui_semi())
        .color(look.p.text)
        .into()
}

/// The words of a finished task.
pub fn struck<'a, M: Clone + 'a>(look: &Look, words: String) -> Element<'a, M> {
    let struck: iced::widget::text::Rich<'a, (), M> = rich_text![span(words).strikethrough(true)]
        .size(Role::Body.metrics().0)
        .color(look.p.text3)
        .width(Length::Fill);
    struck.into()
}

/// The round box that checks a task off.
pub fn check<'a, M: Clone + 'a>(look: &Look, done: bool, press: M) -> Element<'a, M> {
    let look = *look;
    let sharp = look.sharp();
    let face: Element<'a, M> = if sharp {
        super::paper::tick(&look, done)
    } else if done {
        super::icon_sized(super::icons::CHECK, 12.0, look.accent_ink)
    } else {
        Space::new().into()
    };
    super::press::press(container(face).center(Length::Fill))
        .width(CHECK)
        .height(CHECK)
        .padding(0)
        .ring(R_PILL)
        .on_press(press)
        .style(move |_, _| button::Style {
            border: if sharp {
                Border::default()
            } else {
                Border {
                    color: look.p.text3,
                    width: 1.5,
                    radius: R_PILL.into(),
                }
            },
            ..Default::default()
        })
        .into()
}

/// A soft filled pill with an icon.
pub fn pill<'a, M: Clone + 'a>(
    look: &Look,
    icon: super::icons::Icon,
    words: String,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    let face = row![
        super::icon_sized(icon, 12.0, look.p.text2),
        super::typo::plain(Role::Secondary, words)
            .font(super::fonts::ui_medium())
            .color(look.p.text),
    ]
    .spacing(SP1 + SP_H)
    .align_y(iced::alignment::Vertical::Center);
    super::press::press(container(face).center_y(Length::Fill))
        .height(CHIP)
        .padding(Padding::from([0.0, 10.0]))
        .ring(R_PILL)
        .on_press(press)
        .style(move |_, status| {
            let fill = hovered(&look, status, look.fill_neutral);
            surface(&look, fill, Color::TRANSPARENT, R_PILL)
        })
        .into()
}

/// A filled chip: its mark and name, which open what it names, and a cross when `remove` is given.
pub fn chip<'a, M: Clone + 'a>(
    look: &Look,
    mark: (&'static str, Color, Color),
    name: String,
    gone: bool,
    open: Option<M>,
    remove: Option<M>,
) -> Element<'a, M> {
    let look = *look;
    let ink = if gone { Ink::Text3 } else { Ink::Text };
    let face = row![
        super::mark(&look, mark.0, mark.1, mark.2, MARK),
        super::line(&look, Role::Caption, ink, name),
    ]
    .spacing(SP1 + SP_H)
    .align_y(iced::alignment::Vertical::Center);
    let right = if remove.is_some() { 0.0 } else { 9.0 };
    let name = super::press::press(container(face).center_y(Length::Fill))
        .height(CHIP)
        .padding(Padding {
            left: SP1,
            right,
            top: 0.0,
            bottom: 0.0,
        })
        .ring(R_PILL)
        .on_press_maybe(open)
        .style(|_, _| button::Style::default());
    let mut chip = row![name].align_y(iced::alignment::Vertical::Center);
    if let Some(remove) = remove {
        let cross = super::icon_sized(super::icons::CLOSE, 10.0, look.p.text2);
        chip = chip.push(
            super::press::press(container(cross).center(Length::Fill))
                .width(CHIP - SP1 + SP_H)
                .height(CHIP)
                .padding(0)
                .ring(R_PILL)
                .on_press(remove)
                .style(|_, _| button::Style::default()),
        );
    }
    container(chip)
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.raised)),
            border: Border {
                radius: R_PILL.into(),
                ..Border::default()
            },
            ..Default::default()
        })
        .into()
}

/// A row of the link and project lists.
pub fn menu_row<'a, M: Clone + 'a>(
    look: &Look,
    mark: Option<(&'static str, Color, Color)>,
    name: String,
    hint: &'static str,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    let mut line = row![]
        .spacing(SP2)
        .align_y(iced::alignment::Vertical::Center);
    if let Some(mark) = mark {
        line = line.push(super::mark(&look, mark.0, mark.1, mark.2, CHECK));
    }
    line = line
        .push(super::fill_line(&look, Role::Body, Ink::Text, name))
        .push(super::line(
            &look,
            Role::Caption,
            Ink::Text3,
            hint.to_string(),
        ));
    super::press::press(line)
        .width(Length::Fill)
        .padding(Padding::from([SP1 + SP_H, SP2]))
        .menu_row()
        .on_press(press)
        .style(move |_, status| {
            let fill = hovered(&look, status, Color::TRANSPARENT);
            surface(&look, fill, Color::TRANSPARENT, SP2)
        })
        .into()
}

/// Words that open their item.
pub fn opens<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>, press: M) -> Element<'a, M> {
    super::press::press(content)
        .width(Length::Fill)
        .padding(0)
        .on_press(press)
        .style(|_, _| button::Style::default())
        .into()
}

/// A note in the page's list, filled while it is the one shown.
pub fn card<'a, M: Clone + 'a>(
    look: &Look,
    chosen: bool,
    content: impl Into<Element<'a, M>>,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    super::press::press(content)
        .width(Length::Fill)
        .padding(Padding::from([11.0, 14.0]))
        .row()
        .on_press(press)
        .style(move |_, status| {
            let fill = if chosen {
                look.p.raised
            } else {
                hovered(&look, status, Color::TRANSPARENT)
            };
            surface(&look, fill, Color::TRANSPARENT, R_TILE)
        })
        .into()
}

fn panel(fill: Option<Color>, radius: f32) -> container::Style {
    container::Style {
        background: fill.map(Background::Color),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..Default::default()
    }
}

/// An item's row, on the surface while it is open.
pub fn item<'a, M: 'a>(
    look: &Look,
    open: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .padding(Padding::from([SP2 + 1.0, 10.0]))
        .style(move |_| panel(open.then_some(look.p.surface), R_TILE))
        .into()
}

/// The card around the note being written.
pub fn sheet<'a, M: 'a>(look: &Look, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 20.0,
            bottom: 16.0,
            left: 24.0,
            right: 24.0,
        })
        .style(move |_| panel(Some(look.p.surface), R_POP))
        .into()
}

/// A hairline across the card.
pub fn rule<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    let line = look.line;
    container(Space::new())
        .width(Length::Fill)
        .height(1.0)
        .style(move |_| container::Style {
            background: Some(Background::Color(line)),
            ..Default::default()
        })
        .into()
}

fn boxed(look: Look, status: text_editor::Status) -> text_editor::Style {
    let focused = matches!(status, text_editor::Status::Focused { .. });
    text_editor::Style {
        background: Background::Color(look.p.well),
        border: Border {
            color: if focused {
                look.field_focus
            } else {
                look.field_ring
            },
            width: 1.0,
            radius: (R_TILE - SP_H).into(),
        },
        placeholder: look.p.text3,
        value: look.p.text,
        selection: alpha(look.p.accent, 35.0),
    }
}

fn bare(look: Look) -> text_editor::Style {
    text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: look.p.text3,
        value: look.p.text,
        selection: alpha(look.p.accent, 35.0),
    }
}

/// The title of the open item, on the sheet or in a row.
pub const TITLE_ID: &str = "note-title";

/// The boxed title of an open row; a task's is two lines high from the start.
pub fn title_box<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    task: bool,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (size, _, font) = Role::Body.metrics();
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .id(iced::widget::Id::new(TITLE_ID))
        .on_action(on_action)
        .size(size)
        .font(font)
        .min_height(if task { TASK_TITLE_LOW } else { 0.0 })
        .padding(Padding::from([SP2, 10.0]))
        .style(move |_, status| boxed(look, status))
        .into()
}

/// The boxed text of an open note row.
pub fn body_box<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    let (size, _, font) = Role::Body.metrics();
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .placeholder("Write the note")
        .on_action(on_action)
        .size(size)
        .font(font)
        .height(Length::Fixed(BODY_HIGH))
        .padding(Padding::from([SP2, 10.0]))
        .style(move |_, status| boxed(look, status))
        .into()
}

/// The title of the note on its sheet.
pub fn sheet_title<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .id(iced::widget::Id::new(TITLE_ID))
        .on_action(on_action)
        .size(NOTE_TITLE)
        .font(super::fonts::ui_semi())
        .padding(0)
        .style(move |_, _| bare(look))
        .into()
}

/// The text of the note on its sheet.
pub fn sheet_body<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .placeholder("Write the note")
        .on_action(on_action)
        .size(NOTE_BODY)
        .line_height(iced::widget::text::LineHeight::Relative(1.7))
        .font(super::fonts::ui())
        .height(Length::Fill)
        .padding(0)
        .style(move |_, _| bare(look))
        .into()
}

/// A block of words of a note that also holds pictures: as tall as its words, so the sheet is what scrolls.
pub fn sheet_words<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    first: bool,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .placeholder(if first { "Write the note" } else { "" })
        .on_action(on_action)
        .size(NOTE_BODY)
        .line_height(iced::widget::text::LineHeight::Relative(1.7))
        .font(super::fonts::ui())
        .padding(0)
        .style(move |_, _| bare(look))
        .into()
}
