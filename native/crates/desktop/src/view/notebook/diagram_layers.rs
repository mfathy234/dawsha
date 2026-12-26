//! What diagrams put over the window: the chooser, the editor and the questions before something is lost.

use super::{diagram_choose, diagram_editor};
use crate::app::notebook::diagrams::{DiagramMsg, Draft, Place};
use crate::app::notebook::{self, NotebookMsg};
use crate::app::{App, Msg};
use crate::diagram_edit::{self as edit, RowChange};
use crate::diagram_rows::Rows;
use crate::theme::Palette;
use crate::ui::{self, Look, Verb};
use iced::Element;

fn send(message: DiagramMsg) -> Msg {
    Msg::Notebook(NotebookMsg::Diagram(message))
}

/// The question before the diagram of a note is removed, naming it.
fn remove(app: &App, look: &Look, place: &Place) -> Option<Element<'static, Msg>> {
    let item = notebook::find(app, &place.0)?;
    let source = crate::note_blocks::diagrams(&item.body)
        .into_iter()
        .nth(place.1)?;
    let name = format!("{} {}", edit::title(&source), place.1 + 1);
    let note = ui::fit_text(&item.text, 60);
    Some(ui::dialog_layer(
        look,
        ui::confirm(
            look,
            Verb::Remove,
            "diagram",
            &name,
            &format!("is removed from the note “{note}”."),
            send(DiagramMsg::Remove(place.clone())),
            send(DiagramMsg::KeepDiagram),
        ),
    ))
}

fn discard(look: &Look, draft: &Draft) -> Element<'static, Msg> {
    ui::dialog_layer(
        look,
        ui::confirm(
            look,
            Verb::Discard,
            "edit",
            edit::title(&draft.source()),
            "has changes that are not in the note. They are lost.",
            send(DiagramMsg::Discard),
            send(DiagramMsg::KeepEditing),
        ),
    )
}

/// The question before a box that arrows point at is removed.
fn remove_box(look: &Look, draft: &Draft, at: usize) -> Option<Element<'static, Msg>> {
    let Ok(Rows::Flow(flow)) = &draft.rows else {
        return None;
    };
    let node = flow.nodes.get(at)?;
    let arrows = match edit::pointing_at(flow, at) {
        1 => "the arrow that points to it".to_string(),
        count => format!("the {count} arrows that point to it"),
    };
    let name = if node.text.is_empty() {
        "Step"
    } else {
        &node.text
    };
    Some(ui::dialog_layer(
        look,
        ui::confirm(
            look,
            Verb::Remove,
            "box",
            &ui::fit_text(name, 60),
            &format!("is removed, with {arrows}."),
            send(DiagramMsg::Row(RowChange::NodeRemove(at))),
            send(DiagramMsg::AskBox(None)),
        ),
    ))
}

pub(in crate::view) fn layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let look = Look::new(p);
    let held = &app.notebook.diagrams;
    let mut layers = Vec::new();
    if let Some(goal) = &held.chooser {
        layers.push(diagram_choose::dialog(app, &look, goal));
    }
    if let Some(draft) = &held.editor {
        layers.push(diagram_editor::dialog(app, look, draft));
        if draft.leaving {
            layers.push(discard(&look, draft));
        }
        if let Some(at) = draft.removing {
            layers.extend(remove_box(&look, draft, at));
        }
    }
    if let Some(place) = &held.removing {
        layers.extend(remove(app, &look, place));
    }
    layers.extend(super::drawing_card::remove(app, &look));
    layers
}
