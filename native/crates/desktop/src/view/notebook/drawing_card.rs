//! A drawing of a note: its picture on its ground, and what can be done with it.

use crate::app::drawing::{picture_key, DrawingMsg, Place};
use crate::app::notebook::find;
use crate::app::{App, Msg};
use crate::diagram_draw::{self as draw, Colors};
use crate::drawing::block::Block;
use crate::drawing::sample;
use crate::drawing::svg::Colors as Inks;
use crate::note_blocks;
use crate::ui::tokens::{SP2, SP3, SP4};
use crate::ui::{self, chat_rows, diagram_kit, Ink, Look, Role, Verb};
use iced::alignment::Vertical;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

fn send(message: DrawingMsg) -> Msg {
    Msg::Drawing(message)
}

/// "1 diagram", "2 drawings", or both; none when the body holds neither.
pub(super) fn held_words(body: &str) -> Option<String> {
    let counted = |count: usize, kind: &str| match count {
        0 => None,
        1 => Some(format!("1 {kind}")),
        count => Some(format!("{count} {kind}s")),
    };
    let held = [
        counted(note_blocks::diagrams(body).len(), "diagram"),
        counted(note_blocks::drawings(body).len(), "drawing"),
    ];
    let held: Vec<String> = held.into_iter().flatten().collect();
    Some(held.join(", ")).filter(|words| !words.is_empty())
}

/// The sketch of the chooser's card.
pub(super) fn sample(look: &Look, most: f32) -> Element<'static, Msg> {
    let drawn = draw::picture(&sample::document(&Inks::of(&look.p)));
    diagram_kit::picture(drawn.handle, (drawn.width, drawn.height), most)
}

/// The picture of the drawing, or why there is none. A press opens the editor.
pub(super) fn picture(
    app: &App,
    look: &Look,
    note: &str,
    id: &str,
    most: f32,
) -> Element<'static, Msg> {
    let colors = Colors::now(&app.settings);
    let drawn =
        find(app, note).and_then(|item| app.drawing.art.get(colors, &picture_key(item, id)));
    let open = send(DrawingMsg::Open {
        note: note.to_string(),
        id: id.to_string(),
    });
    let (inside, press): (Element<'static, Msg>, _) = match drawn {
        None => (ui::t(look, Role::Secondary, "Loading…").into(), Some(open)),
        Some(Ok(drawn)) => (
            diagram_kit::picture(drawn.handle.clone(), (drawn.width, drawn.height), most),
            Some(open),
        ),
        Some(Err(fault)) => {
            let why = ui::tc(look, Role::Secondary, Ink::Text2, fault.reason.clone());
            (why.into(), None)
        }
    };
    diagram_kit::ground(look, inside, press)
}

/// The drawing as a block of the open note.
pub(super) fn card(
    app: &App,
    look: &Look,
    note: &str,
    named: &Block,
    most: f32,
) -> Element<'static, Msg> {
    let place: Place = (note.to_string(), named.id.clone());
    let colors = Colors::now(&app.settings);
    let failed = find(app, note)
        .and_then(|item| app.drawing.art.get(colors, &picture_key(item, &named.id)))
        .is_some_and(Result::is_err);
    let said = app.drawing.said.as_ref().filter(|(held, _)| *held == place);
    let mut bar = row![].spacing(SP4).align_y(Vertical::Center);
    if let Some((_, words)) = said {
        bar = bar.push(ui::line(look, Role::Secondary, Ink::Text3, words.clone()));
    }
    bar = bar.push(Space::new().width(Length::Fill));
    let link = |label: &str, message: DrawingMsg| {
        chat_rows::text_link(look, label.to_string(), send(message))
    };
    if !failed {
        let (note, id) = place.clone();
        bar = bar
            .push(link("Edit", DrawingMsg::Open { note, id }))
            .push(link("Copy picture", DrawingMsg::CardCopy(place.clone())))
            .push(link("Save", DrawingMsg::CardSave(place.clone())));
    }
    let bar = bar.push(link("Remove", DrawingMsg::AskRemove(place)));
    let mut card = column![picture(app, look, note, &named.id, most)].spacing(SP2);
    // With no picture, the block's own name and words stand in for it.
    if failed {
        let words = [&[named.name.clone()][..], &named.words]
            .concat()
            .join(" · ");
        card = card
            .push(column![ui::tc(look, Role::Secondary, Ink::Text3, words)].padding([0.0, SP3]));
    }
    card.push(bar).into()
}

/// The question before a drawing is removed from its note, naming it.
pub(super) fn remove(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let place = app.drawing.removing.as_ref()?;
    let item = find(app, &place.0)?;
    let drawn = note_blocks::drawings(&item.body)
        .into_iter()
        .find(|drawn| drawn.id == place.1)?;
    let note = ui::fit_text(&item.text, 60);
    let name = ui::fit_text(&drawn.name, 40);
    Some(ui::dialog_layer(
        look,
        ui::confirm(
            look,
            Verb::Remove,
            "drawing",
            &name,
            &format!("is removed from the note “{note}”."),
            send(DrawingMsg::Remove(place.clone())),
            send(DrawingMsg::KeepDrawing),
        ),
    ))
}
