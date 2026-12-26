//! A Mermaid or PlantUML block drawn as a picture, with its source, copy and save, and the large view.

use super::{msg, Draw};
use crate::app::chat_view::{drawn_diagram, language, ChatViewMsg, Language};
use crate::app::{notebook_links, App, Msg};
use crate::chat_view_state::Diagram;
use crate::ui::{self, chat_rows, Ink, Look, Role};
use iced::widget::{column, row};
use iced::{Element, Size};

const STAGE_WIDTH: f32 = 690.0;
const LARGE_WIDTH: f32 = 1100.0;

/// The picture of a block, or its source with why it could not be drawn; None for ordinary code.
pub(super) fn block(draw: &Draw<'_>, lang: &str, source: &str) -> Option<Element<'static, Msg>> {
    let language = language(lang)?;
    let look = &draw.look;
    match drawn_diagram(draw.app, source)? {
        Diagram::Drawing => None,
        Diagram::Failed(error) => {
            let note = match language {
                Language::Mermaid => format!("Could not draw this diagram: {error}"),
                Language::PlantUml => error.clone(),
            };
            let note = ui::tc(look, Role::Secondary, Ink::Text2, note);
            Some(
                column![source_block(look, source), note, copy(look, source)]
                    .spacing(ui::tokens::SP1)
                    .into(),
            )
        }
        Diagram::Drawn(picture) => {
            let width = picture.width;
            let picture = ui::chat_rows::picture(picture.handle.clone(), width.min(STAGE_WIDTH));
            let notes = (language == Language::Mermaid).then(|| to_notes(draw, source));
            Some(shown(draw, source, picture, notes))
        }
    }
}

fn copy(look: &Look, source: &str) -> Element<'static, Msg> {
    let copy = msg(ChatViewMsg::Copy(source.to_string()));
    chat_rows::text_link(look, "Copy".into(), copy)
}

/// The drawn picture, or the source when it was asked for, over "Source / Copy / Save".
fn shown(
    draw: &Draw<'_>,
    source: &str,
    picture: Element<'static, Msg>,
    notes: Option<Element<'static, Msg>>,
) -> Element<'static, Msg> {
    let look = &draw.look;
    let key = format!("d:{source}");
    let show_source = draw.app.chat.view.open.contains(&key);
    let stage: Element<'static, Msg> = if show_source {
        source_block(look, source)
    } else {
        let open = msg(ChatViewMsg::DiagramOpen(source.to_string()));
        let face = chat_rows::thread_block(look, iced::widget::center_x(picture));
        ui::content_button(look, ui::Kind::Ghost, face, open)
    };
    let toggle = if show_source { "Diagram" } else { "Source" };
    let save = msg(ChatViewMsg::DiagramSave(source.to_string()));
    let mut bar = row![
        iced::widget::space::horizontal(),
        chat_rows::text_link(look, toggle.into(), msg(ChatViewMsg::Toggle(key))),
        copy(look, source),
        chat_rows::text_link(look, "Save".into(), save),
    ]
    .spacing(ui::tokens::SP3);
    if let Some(notes) = notes {
        bar = bar.push(notes);
    }
    column![stage, bar].spacing(ui::tokens::SP1).into()
}

/// "Add to notes", or once it is there, the way to the note.
fn to_notes(draw: &Draw<'_>, source: &str) -> Element<'static, Msg> {
    let look = &draw.look;
    let view = &draw.app.chat.view;
    if let Some(note) = view.noted.get(source) {
        let open = msg(ChatViewMsg::OpenNote(note.clone()));
        return row![
            ui::line(look, Role::Secondary, Ink::Text3, "In your notes"),
            chat_rows::text_link(look, "Open".into(), open),
        ]
        .spacing(ui::tokens::SP3)
        .into();
    }
    let open = view.note_menu.as_deref() == Some(source);
    let toggle = msg(ChatViewMsg::NoteMenu((!open).then(|| source.to_string())));
    let anchor = chat_rows::text_link(look, "Add to notes".into(), toggle);
    let menu = open.then(|| notes_menu(draw, source));
    ui::dropdown(anchor, menu, msg(ChatViewMsg::NoteMenu(None)))
}

fn notes_menu(draw: &Draw<'_>, source: &str) -> Element<'static, Msg> {
    let app = draw.app;
    let selected = app.chat.selected();
    let pane = app
        .panes
        .iter()
        .position(|pane| Some(pane.snapshot.session) == selected);
    let held = pane.and_then(|pane| {
        app.settings
            .home_todos
            .iter()
            .find(|item| item.note && notebook_links::links_pane(app, item, pane))
    });
    let add = |name: String, hint: &'static str, into: Option<String>| {
        let press = msg(ChatViewMsg::ToNotes(source.to_string(), into));
        ui::note_menu_row(&draw.look, None, name, hint, press)
    };
    let mut rows = vec![add("As a new note".into(), "Linked to this session", None)];
    if let Some(item) = held {
        let name = format!("Into {}", ui::fit_text(&item.text, 24));
        rows.push(add(name, "At its end", Some(item.id.clone())));
    }
    ui::dropdown_panel(&draw.look, 380.0, rows)
}

fn source_block(look: &Look, source: &str) -> Element<'static, Msg> {
    let words = ui::t(look, Role::MonoSm, source.to_string());
    chat_rows::thread_block(look, words)
}

/// The diagram large over the window; Esc or a click outside closes it.
pub(super) fn large<'a>(app: &App, look: Look) -> Option<Element<'a, Msg>> {
    let source = app.chat.view.large_diagram.as_ref()?;
    let Some(Diagram::Drawn(picture)) = drawn_diagram(app, source) else {
        return None;
    };
    let (picture, width) = (picture.handle.clone(), picture.width);
    Some(
        iced::widget::responsive(move |window: Size| {
            let wide = (window.width - ui::tokens::SP8 * 2.0).min(LARGE_WIDTH);
            let shown = (width * 2.0).min(wide - ui::tokens::SP6 * 2.0);
            let head = row![
                ui::t(&look, Role::Label, "Diagram"),
                iced::widget::space::horizontal(),
                ui::btn(&look, ui::Kind::Ghost, "Close").on_press(msg(ChatViewMsg::DiagramClose)),
            ];
            let stage = ui::scroll_fit(
                &look,
                ui::chat_rows::picture(picture.clone(), shown),
                window.height - ui::tokens::SP8 * 4.0,
            );
            ui::modal(
                &look,
                iced::widget::space(),
                ui::dialog_card(&look, wide, column![head, stage].spacing(ui::tokens::SP3)),
                msg(ChatViewMsg::DiagramClose),
            )
        })
        .into(),
    )
}
