//! A diagram of a note: its picture on its ground, and what can be done with it.

use crate::app::notebook::diagrams::{DiagramMsg, Place};
use crate::app::notebook::NotebookMsg;
use crate::app::{App, Msg};
use crate::diagram_draw::Colors;
use crate::ui::tokens::{SP2, SP3, SP4};
use crate::ui::{self, chat_rows, diagram_kit, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, row, Space};
use iced::{Element, Length};

fn send(message: DiagramMsg) -> Msg {
    Msg::Notebook(NotebookMsg::Diagram(message))
}

/// "1 diagram", "3 diagrams".
pub(super) fn count_words(count: usize) -> String {
    match count {
        1 => "1 diagram".to_string(),
        count => format!("{count} diagrams"),
    }
}

/// The picture, or the text and why it is not drawn. A press opens the editor.
pub(super) fn picture(
    app: &App,
    look: &Look,
    place: &Place,
    source: &str,
    most: f32,
) -> Element<'static, Msg> {
    let open = send(DiagramMsg::Edit(place.0.clone(), place.1));
    let colors = Colors::now(&app.settings);
    let inside: Element<'static, Msg> = match app.notebook.diagrams.art.get(colors, source) {
        None => ui::t(look, Role::Secondary, "Drawing…").into(),
        Some(Ok(drawn)) => diagram_kit::picture(drawn.handle.clone(), drawn.height, most),
        Some(Err(fault)) => {
            let line = fault
                .line
                .map_or_else(String::new, |line| format!(" Line {line}:"));
            column![
                ui::t(look, Role::MonoSm, source.to_string()),
                ui::tc(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    format!("Could not draw this diagram.{line} {}", fault.reason),
                ),
            ]
            .spacing(SP3)
            .width(Length::Fill)
            .into()
        }
    };
    diagram_kit::ground(look, inside, Some(open))
}

/// The diagram as a block of the open note.
pub(super) fn card(
    app: &App,
    look: &Look,
    place: Place,
    source: &str,
    most: f32,
) -> Element<'static, Msg> {
    let said = app.notebook.diagrams.said.as_ref();
    let said = said.filter(|(held, _)| *held == place);
    let mut bar = row![].spacing(SP4).align_y(Vertical::Center);
    if let Some((_, words)) = said {
        bar = bar.push(ui::line(look, Role::Secondary, Ink::Text3, words.clone()));
    }
    let link = |label: &str, message: DiagramMsg| {
        chat_rows::text_link(look, label.to_string(), send(message))
    };
    let bar = bar
        .push(Space::new().width(Length::Fill))
        .push(link("Edit", DiagramMsg::Edit(place.0.clone(), place.1)))
        .push(link("Copy picture", DiagramMsg::CardCopy(place.clone())))
        .push(link("Save", DiagramMsg::CardSave(place.clone())))
        .push(link("Remove", DiagramMsg::AskRemove(place.clone())));
    column![picture(app, look, &place, source, most), bar]
        .spacing(SP2)
        .into()
}
