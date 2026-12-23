//! The variables in the request address: one chip each, and a card with the value and where it comes from.

use crate::app::http::variables::{self, Found};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row, text::Wrapping};
use iced::{Element, Length};

fn input<'a>(look: &Look, found: &Found, typed: &str) -> Element<'a, Msg> {
    let mut field = ui::field(
        look,
        if found.secret { "New value" } else { "Value" },
        typed.to_owned(),
    )
    .mono()
    .compact()
    .id(variables::input_id())
    .on_input(|text| Msg::Http(HttpMsg::VariableText(text)));
    let ready = !(found.secret && typed.is_empty());
    let save = Msg::Http(HttpMsg::SaveVariable);
    if found.secret {
        field = field.secure();
    }
    if ready {
        field = field.on_submit(save.clone());
    }
    row![
        field,
        ui::btn(
            look,
            Kind::Default,
            if found.value.is_some() { "Save" } else { "Add" }
        )
        .size(Size::Sm)
        .on_press_maybe(ready.then_some(save)),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center)
    .into()
}

pub(super) fn card<'a>(state: &HttpState, look: &Look, name: &str) -> Element<'a, Msg> {
    let found = variables::find(state, name);
    let shown = match &found.value {
        _ if found.built_in => "Filled in when the request is sent.".to_owned(),
        None => "No value in this environment.".to_owned(),
        Some(_) if found.secret => "\u{2022}".repeat(8),
        Some(value) if value.is_empty() => "(empty)".to_owned(),
        Some(value) => value.clone(),
    };
    let mut head = row![ui::line(
        look,
        Role::Label,
        Ink::Text,
        format!("{{{{{name}}}}}")
    )]
    .spacing(ui::tokens::SP2)
    .align_y(iced::alignment::Vertical::Center);
    if found.secret && found.value.is_some() {
        head = head.push(ui::line(look, Role::Caption, Ink::Text3, "secret"));
    }
    let mut body = column![head].spacing(ui::tokens::SP1);
    body = match &state.variable_text {
        Some(typed) => body.push(input(look, &found, typed)),
        None => body.push(
            ui::tc(look, Role::MonoSm, Ink::Text2, shown)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
        ),
    };
    body = body.push(
        ui::tc(look, Role::Caption, Ink::Text3, found.source.clone())
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
    );
    if !found.built_in && state.variable_text.is_none() {
        let words = if found.value.is_some() {
            "Edit".to_owned()
        } else {
            format!("Add to {}", ui::fit_text(&found.target, 24))
        };
        body = body.push(
            ui::btn(look, Kind::Default, words)
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::EditVariable)),
        );
    }
    ui::menu(look, 280.0, vec![body.padding(ui::tokens::SP2).into()])
}

/// The chips under the address, for every variable the request uses.
pub(super) fn chips<'a>(state: &HttpState, look: &Look) -> Option<Element<'a, Msg>> {
    if state.request_variables.is_empty() {
        return None;
    }
    let mut line = row![ui::line(look, Role::Caption, Ink::Text3, "Variables")]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
    for name in &state.request_variables {
        let open =
            state.code.card_at.is_none() && state.variable_card.as_deref() == Some(name.as_str());
        let anchor = ui::btn(look, Kind::Ghost, ui::fit_text(name, 20))
            .size(Size::Sm)
            .on_press(Msg::Http(HttpMsg::VariableCard(
                (!open).then(|| name.clone()),
            )));
        line = line.push(ui::hung_menu(
            anchor,
            open.then(|| card(state, look, name)),
            Msg::Http(HttpMsg::VariableCard(None)),
        ));
    }
    Some(line.wrap().into())
}
