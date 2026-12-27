//! The Notes tab of a session's panel: what is linked to it, its project's items and the general ones.

use super::item::{heading, rows};
use super::{project_name, send};
use crate::app::notebook::{NotebookMsg, TAB_FIELD};
use crate::app::{notebook_links as links, App, Msg};
use crate::home_todos::HomeTodo;
use crate::theme::Palette;
use crate::ui::tokens::{SP2, SP3};
use crate::ui::{self, Kind, Look, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Id};
use iced::Element;

fn add_form(app: &App, look: &Look) -> Element<'static, Msg> {
    let note = app.notebook.tab_note;
    let facts = app.notebook.tab_facts;
    let hint = if note { "Add a note" } else { "Add a task" };
    let kind = |label: &'static str, which: bool| {
        ui::segment(
            label,
            !facts && note == which,
            send(NotebookMsg::TabNote(which)),
        )
    };
    let knowledge = ui::segment("Knowledge", facts, send(NotebookMsg::TabFacts(true)));
    let choices = row![ui::segmented(
        look,
        ui::SegStyle::Soft,
        false,
        vec![kind("Task", false), kind("Note", true), knowledge],
    )]
    .align_y(Vertical::Center);
    if facts {
        return facts_form(app, look, choices.into());
    }
    let mut form = column![
        row![
            ui::field(look, hint, app.notebook.tab_draft.clone())
                .id(Id::new(TAB_FIELD))
                .on_input(|words| send(NotebookMsg::TabDraft(words)))
                .on_submit(send(NotebookMsg::TabAdd)),
            ui::btn(look, Kind::Primary, "Add").on_press(send(NotebookMsg::TabAdd)),
        ]
        .spacing(SP2)
        .align_y(Vertical::Center),
        choices,
    ]
    .spacing(SP2);
    if let Some(link) = links::session_link(app, app.focused) {
        let check = ui::check(
            look,
            format!("Link to {}", ui::fit_text(&link.name, 32)),
            !app.notebook.tab_unlinked,
            |on| send(NotebookMsg::TabLink(on)),
        );
        form = form.push(container(check).padding(iced::Padding::ZERO.top(2)));
    }
    form.into()
}

/// The add line of Knowledge over the switch: what is typed is kept at once as a fact of the session's project.
fn facts_form<'a>(app: &App, look: &Look, choices: Element<'a, Msg>) -> Element<'a, Msg> {
    let project = app
        .panes
        .get(app.focused)
        .and_then(|pane| links::pane_project(app, pane.snapshot.session));
    let Some(folder) = project else {
        return choices;
    };
    let name = crate::knowledge_work::name_of(&folder);
    let mut form = column![row![
        ui::field(
            look,
            format!("Add a fact about {name}"),
            app.notebook.tab_draft.clone()
        )
        .id(Id::new(TAB_FIELD))
        .on_input(|words| send(NotebookMsg::TabDraft(words)))
        .on_submit(send(NotebookMsg::TabAdd)),
        ui::btn(look, Kind::Default, "Add").on_press(send(NotebookMsg::TabAdd)),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)]
    .spacing(10);
    let refused = app
        .knowledge
        .error
        .as_ref()
        .filter(|_| app.knowledge.form.is_none());
    if let Some(why) = refused {
        form = form.push(ui::tc(
            look,
            crate::ui::Role::Secondary,
            crate::ui::Ink::Danger,
            ui::fit_text(why, 140),
        ));
    }
    form.push(choices).into()
}

/// Which items a group of the tab holds.
type Group<'a> = &'a dyn Fn(&HomeTodo) -> bool;

pub(in crate::view) fn tab_body<'a>(app: &'a App, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let index = app.focused;
    let project = app
        .panes
        .get(index)
        .and_then(|pane| links::pane_project(app, pane.snapshot.session));
    let here = |item: &HomeTodo| links::links_pane(app, item, index);
    let in_project = |item: &HomeTodo| {
        !here(item)
            && item.project.as_deref().is_some_and(|folder| {
                project
                    .as_deref()
                    .is_some_and(|own| crate::recent::same(folder, own))
            })
    };
    let general = |item: &HomeTodo| !here(item) && item.project.is_none();
    let groups: [(String, Group); 3] = [
        ("This session".into(), &here),
        (project_name(app, project.as_deref()), &in_project),
        ("General".into(), &general),
    ];
    if app.notebook.tab_facts {
        return column![
            add_form(app, &look),
            super::tab_facts::body(app, &look, project.as_deref())
        ]
        .spacing(SP3)
        .into();
    }
    let mut body = Column::new().spacing(SP2).push(add_form(app, &look));
    for (title, keep) in groups {
        // Open items first, the finished ones at the end of their group.
        let mut items: Vec<&HomeTodo> = app
            .settings
            .home_todos
            .iter()
            .filter(|item| keep(item))
            .collect();
        if items.is_empty() {
            continue;
        }
        items.sort_by_key(|item| item.done);
        body = body.push(column![
            heading(&look, title),
            rows(app, &look, items.into_iter(), false)
        ]);
    }
    body.push(
        container(
            ui::btn(&look, Kind::Ghost, "Open all notes")
                .size(Size::Sm)
                .on_press(send(NotebookMsg::AllNotes)),
        )
        .padding([SP3, 0.0]),
    )
    .into()
}
