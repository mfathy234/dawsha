//! The code editors of the request with their find bar and placeholder, and the variable hover card.

use super::http_variables;
use crate::app::http::code::{self, CardAt, CodeMsg, CodeSlot};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::code_editor::{code_editor, EMBED_INSET, MATCH_LIMIT};
use crate::ui::code_layout::{PAD_TOP, TEXT_LEFT};
use crate::ui::typo::text_width;
use crate::ui::{self, http_field, IconSize, Ink, Look, Role};
use iced::widget::{column, container, mouse_area, opaque, responsive, row, stack};
use iced::{Element, Length, Padding};

pub(super) const FONT: f32 = 12.0;
const CARD_WIDTH: f32 = 280.0;
const CARD_ROOM: f32 = 140.0;
const FIND_HEIGHT: f32 = 38.0;
const NARROW_FIND: f32 = 300.0;

fn send(message: CodeMsg) -> Msg {
    Msg::Http(HttpMsg::Code(message))
}

/// One editor, filling the room it is given.
pub(super) fn editor<'a>(
    state: &'a HttpState,
    look: &Look,
    slot: CodeSlot,
    placeholder: &'static str,
) -> Element<'a, Msg> {
    let look = *look;
    let held = code::field(state, slot);
    let finding = state.code.find == Some(slot);
    let body = responsive(move |size| {
        let editor = code_editor(
            held.editor.buffer(),
            held.editor.selections(),
            &held.view,
            held.language,
            look.p,
            !look.light,
            FONT,
            move |event| send(CodeMsg::Pointer(slot, event)),
        )
        .tab(2)
        .embedded()
        .focused(code::focused(state) == Some(slot))
        .marks(held.marks())
        .variables(&state.known_variables)
        .find(
            finding
                .then_some(state.code.query.as_str())
                .filter(|query| !query.is_empty())
                .map(|query| (query, Default::default())),
        );
        let hint: Element<'a, Msg> = if held.editor.buffer().len_chars() == 0 {
            container(ui::line(&look, Role::MonoSm, Ink::Text3, placeholder))
                .padding(Padding {
                    top: PAD_TOP,
                    left: TEXT_LEFT - EMBED_INSET,
                    ..Padding::ZERO
                })
                .width(Length::Fill)
                .clip(true)
                .into()
        } else {
            iced::widget::Space::new().into()
        };
        let card: Element<'a, Msg> = match (&state.code.card_at, &state.variable_card) {
            (Some(CardAt::Editor { slot: on, at, row }), Some(name)) if *on == slot => {
                let left = (at.x - EMBED_INSET)
                    .min(size.width - CARD_WIDTH - 8.0)
                    .max(0.0);
                let card = hover_card(state, &look, name);
                if at.y + row + CARD_ROOM > size.height && at.y > CARD_ROOM {
                    container(card)
                        .height(Length::Fill)
                        .align_bottom(Length::Fill)
                        .padding(Padding {
                            left,
                            bottom: (size.height - at.y).max(0.0),
                            ..Padding::ZERO
                        })
                        .into()
                } else {
                    container(card)
                        .padding(Padding {
                            left,
                            top: (at.y + row).max(0.0),
                            ..Padding::ZERO
                        })
                        .into()
                }
            }
            _ => iced::widget::Space::new().into(),
        };
        stack![editor, hint, card]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    });
    let bar: Element<'a, Msg> = if finding {
        find_bar(state, &look, slot)
    } else {
        iced::widget::Space::new().into()
    };
    column![bar, body].height(Length::Fill).into()
}

fn hover_card<'a>(state: &HttpState, look: &Look, name: &str) -> Element<'a, Msg> {
    opaque(
        mouse_area(http_variables::card(state, look, name))
            .on_enter(send(CodeMsg::OnCard(true)))
            .on_exit(send(CodeMsg::OnCard(false))),
    )
}

fn find_bar<'a>(state: &'a HttpState, look: &Look, slot: CodeSlot) -> Element<'a, Msg> {
    let held = code::field(state, slot);
    let query = &state.code.query;
    let found = held
        .view
        .matches(held.editor.buffer(), query, Default::default());
    let (count, ink) = match found.as_ref() {
        _ if query.is_empty() => (String::new(), Ink::Text3),
        Ok(found) if !found.is_empty() => {
            let at = held.editor.selections().primary().start();
            let at = found
                .binary_search_by_key(&at, |range| range.start)
                .ok()
                .map_or_else(|| "?".to_owned(), |index| (index + 1).to_string());
            let more = if found.len() >= MATCH_LIMIT { "+" } else { "" };
            (format!("{at} of {}{more}", found.len()), Ink::Text3)
        }
        _ => ("No results".to_owned(), Ink::Danger),
    };
    let look = *look;
    // A narrow editor keeps the room for the words being looked for.
    let bar = responsive(move |size| {
        let width = size.width;
        let step = |icon, tip, message| {
            ui::icon_btn(&look, icon, tip, IconSize::Sm, false, Some(send(message)))
        };
        let counter: Element<'a, Msg> = if width < NARROW_FIND {
            iced::widget::Space::new().into()
        } else {
            container(ui::tc(&look, Role::Caption, ink, count.clone()))
                .width(68.0)
                .into()
        };
        let bar = row![
            ui::field(&look, "Find", query.clone())
                .id(code::find_id())
                .compact()
                .on_input(|value| send(CodeMsg::Find(value)))
                .on_submit(send(CodeMsg::FindStep(true))),
            counter,
            step(
                ui::icons::CHEVRON_UP,
                "Previous match",
                CodeMsg::FindStep(false)
            ),
            step(
                ui::icons::CHEVRON_DOWN,
                "Next match",
                CodeMsg::FindStep(true)
            ),
            step(ui::icons::CLOSE_SMALL, "Close find", CodeMsg::FindClose),
        ]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
        container(bar)
            .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2]))
            .into()
    })
    .height(Length::Fixed(FIND_HEIGHT));
    ui::http_kit::ruled(&look, bar)
}

/// A field whose `{{variables}}` show their card while the pointer rests on them. `side` is the room
/// left of the text in the field.
pub(super) fn hoverable<'a>(
    state: &HttpState,
    look: &Look,
    field: impl Into<Element<'a, Msg>>,
    id: String,
    value: &str,
    role: Role,
    side: f32,
) -> Element<'a, Msg> {
    let mut spots = Vec::new();
    if value.contains("{{") {
        let (_, _, font) = role.metrics();
        let mut before = String::new();
        for (text, variable) in http_field::variable_parts(value, &state.known_variables) {
            let from = side + text_width(&before, role, Some(font));
            before.push_str(&text);
            if variable.is_some() {
                let name = text.trim_start_matches("{{").trim_end_matches("}}").trim();
                let to = side + text_width(&before, role, Some(font));
                spots.push((from, to, name.to_owned()));
            }
        }
    }
    let at = CardAt::Field(id);
    let card = (state.code.card_at.as_ref() == Some(&at))
        .then_some(state.variable_card.as_deref())
        .flatten()
        .map(|name| hover_card(state, look, name));
    let mut area = mouse_area(field);
    if !spots.is_empty() {
        area = area
            .on_move(move |point| {
                let over = spots
                    .iter()
                    .find(|(from, to, _)| point.x >= *from && point.x < *to)
                    .map(|(_, _, name)| (name.clone(), at.clone()));
                send(CodeMsg::Hover(over))
            })
            .on_exit(send(CodeMsg::Hover(None)));
    }
    ui::hung_menu(area, card, Msg::Http(HttpMsg::VariableCard(None)))
}
