//! The "Notes and tasks" page, the delete question, and what the page shares with the Notes tab.

mod diagram_card;
mod diagram_choose;
mod diagram_editor;
mod diagram_fields;
mod diagram_layers;
mod drawing_card;
mod fact;
mod fact_form;
mod facts;
mod item;
mod page;
mod tab;
mod tab_facts;

pub(super) use diagram_layers::layers as diagram_layers;
pub(super) use fact_form::dialog as fact_dialog;

pub(super) use page::page;
pub(super) use tab::tab_body;

use crate::app::notebook::NotebookMsg;
use crate::app::{notebook, notebook_links as links, App, Msg};
use crate::home_todos::HomeTodo;
use crate::theme::Palette;
use crate::ui::{self, Look, Verb};
use iced::Element;

fn send(message: NotebookMsg) -> Msg {
    Msg::Notebook(message)
}

fn project_name(app: &App, folder: Option<&str>) -> String {
    folder.map_or_else(
        || "General".to_string(),
        |folder| crate::cli::project_name(app, folder),
    )
}

/// The added projects, then any other folder an item belongs to.
fn folders(app: &App) -> Vec<String> {
    let mut folders = app.settings.project_folders();
    for project in app
        .settings
        .home_todos
        .iter()
        .filter_map(|item| item.project.as_ref())
    {
        if !folders.iter().any(|f| crate::recent::same(f, project)) {
            folders.push(project.clone());
        }
    }
    folders
}

/// The pane an item would be sent to: the first open session it is linked to, else the focused agent.
fn send_target(app: &App, item: &HomeTodo) -> Option<(usize, String)> {
    let open =
        |index: &usize| app.panes[*index].kind.agent().is_some() && !app.panes[*index].ended();
    (0..app.panes.len())
        .filter(open)
        .find(|index| links::links_pane(app, item, *index))
        .or_else(|| Some(app.focused).filter(|index| *index < app.panes.len() && open(index)))
        .map(|index| (index, app.panes[index].name.clone()))
}

/// The question before an item is deleted, naming it.
pub(super) fn dialog(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let item = notebook::find(app, app.notebook.asking.as_deref()?)?;
    let look = Look::new(p);
    let (kind, from) = if item.note {
        ("note", "your notes")
    } else {
        ("task", "your tasks")
    };
    let name = ui::fit_text(&item.text, 60);
    let dialog = ui::confirm(
        &look,
        Verb::Delete,
        kind,
        &name,
        &format!("is removed from {from} and from the sessions it is linked to."),
        send(NotebookMsg::Delete(item.id.clone())),
        send(NotebookMsg::KeepIt),
    );
    Some(ui::dialog_layer(&look, dialog))
}
