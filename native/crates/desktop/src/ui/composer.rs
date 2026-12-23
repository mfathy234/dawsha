//! The chat's message box: a text field that grows with what is typed, with its tools on a line under it, in one well.

use super::look::{alpha, Look};
use super::tokens::{R_CARD, SP1, SP2, SP3};
use super::Role;
use iced::widget::text_editor::{self, Action, Binding, KeyPress, Status};
use iced::widget::{column, container};
use iced::{Background, Border, Color, Element, Length, Padding};

/// `tools` under a message field that grows up to `max` and then scrolls. `keys` takes a key press the box treats its own way.
#[allow(clippy::too_many_arguments)]
pub fn composer<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    id: iced::widget::Id,
    placeholder: String,
    enabled: bool,
    max: f32,
    on_action: impl Fn(Action) -> M + 'a,
    keys: impl Fn(&KeyPress) -> Option<M> + 'a,
    tools: Element<'a, M>,
) -> Element<'a, M> {
    let look = *look;
    let (size, line, font) = Role::Body.metrics();
    let mut editor = iced::widget::text_editor(content)
        .id(id)
        .placeholder(placeholder)
        .size(size)
        .font(font)
        .line_height(iced::widget::text::LineHeight::Absolute(line.into()))
        .max_height(max)
        .padding(Padding::from([SP2, SP1]))
        .key_binding(move |press| {
            if !matches!(press.status, Status::Focused { .. }) {
                return None;
            }
            match keys(&press) {
                Some(message) => Some(Binding::Custom(message)),
                None => Binding::from_key_press(press),
            }
        })
        .style(move |_, _| text_editor::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: look.p.text3,
            value: look.p.text,
            selection: alpha(look.p.accent, 35.0),
        });
    if enabled {
        editor = editor.on_action(on_action);
    }
    let body = column![editor, tools].spacing(SP1).width(Length::Fill);
    container(body)
        .padding(Padding {
            top: SP2,
            right: SP2,
            bottom: SP2,
            left: SP3,
        })
        .style(move |_| container::Style {
            background: Some(Background::Color(look.p.well)),
            border: Border {
                color: look.field_ring,
                width: 1.0,
                radius: R_CARD.into(),
            },
            ..container::Style::default()
        })
        .into()
}
