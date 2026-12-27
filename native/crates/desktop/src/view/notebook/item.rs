//! One task or note in a list: closed as a line with its links, or open for editing; and the chips and lists both use.

use super::diagram_card;
use super::drawing_card::{self, held_words};
use super::{folders, project_name, send, send_target};
use crate::app::notebook::diagrams::{DiagramMsg, Goal};
use crate::app::notebook::{Editing, Menu, NotebookMsg};
use crate::app::{notebook_links as links, App, Msg};
use crate::home_todos::HomeTodo;
use crate::note_blocks::{self, Block};
use crate::notebook::Linked;
use crate::theme::mark;
use crate::ui::tokens::{SP1, SP2, SP3, SP_H};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Color, Element, Length, Padding};

const MENU_WIDTH: f32 = 250.0;
const PROJECT_MENU: f32 = 170.0;

fn agent_mark(app: &App, kind: Option<crate::pane::Kind>) -> (&'static str, Color, Color) {
    mark(kind.unwrap_or(crate::pane::Kind::Shell), app.settings.theme)
}

/// A link: it opens what it names, and while the item is open it can be taken off.
fn link_chip(
    app: &App,
    look: &Look,
    item: &HomeTodo,
    link: &Linked,
    removable: bool,
) -> Element<'static, Msg> {
    let target = links::resolve(app, link);
    let gone = target.open.is_none();
    // A link to something that is gone can always be taken off.
    let remove =
        (removable || gone).then(|| send(NotebookMsg::Unlink(item.id.clone(), link.to.clone())));
    ui::link_chip(
        look,
        agent_mark(app, target.kind),
        ui::fit_text(&target.link.name, 34),
        gone,
        target.open,
        remove,
    )
}

fn link_menu(app: &App, look: &Look, item: &HomeTodo) -> Element<'static, Msg> {
    let mut rows: Vec<Element<'static, Msg>> = links::targets(app)
        .into_iter()
        .filter(|target| !item.links.iter().any(|held| held.to == target.link.to))
        .map(|target| {
            let hint = match target.link.to {
                crate::notebook::Link::Session { .. } => "Session",
                crate::notebook::Link::Task { .. } => "Task",
            };
            ui::note_menu_row(
                look,
                Some(agent_mark(app, target.kind)),
                target.link.name.clone(),
                hint,
                send(NotebookMsg::Link(item.id.clone(), target.link)),
            )
        })
        .collect();
    if rows.is_empty() {
        rows.push(ui::empty_line(look, "No other session is open."));
    }
    ui::dropdown_panel(look, MENU_WIDTH, rows)
}

/// The list of projects, "General" last.
pub(super) fn project_menu(
    app: &App,
    look: &Look,
    general: bool,
    pick: impl Fn(Option<String>) -> Msg,
) -> Element<'static, Msg> {
    let rows = folders(app)
        .into_iter()
        .map(Some)
        .chain(general.then_some(None))
        .map(|folder| {
            let name = project_name(app, folder.as_deref());
            ui::note_menu_row(look, None, name, "", pick(folder))
        })
        .collect();
    ui::dropdown_panel(look, PROJECT_MENU, rows)
}

/// The link chips, and with `open` the "Link" and project pills and their lists.
pub(super) fn link_line(
    app: &App,
    look: &Look,
    item: &HomeTodo,
    open: bool,
) -> Element<'static, Msg> {
    let mut line = row![].spacing(SP1 + SP_H).align_y(Vertical::Center);
    for link in &item.links {
        line = line.push(link_chip(app, look, item, link, open));
    }
    if open {
        let links_menu = Menu::Links(item.id.clone());
        let shown = app.notebook.menu.as_ref() == Some(&links_menu);
        let anchor = ui::note_pill(
            look,
            icons::LINK,
            "Link".into(),
            send(NotebookMsg::Menu((!shown).then_some(links_menu))),
        );
        line = line.push(ui::dropdown(
            anchor,
            shown.then(|| link_menu(app, look, item)),
            send(NotebookMsg::Menu(None)),
        ));
        let projects = Menu::Project(item.id.clone());
        let shown = app.notebook.menu.as_ref() == Some(&projects);
        let anchor = ui::note_pill(
            look,
            icons::FOLDER,
            project_name(app, item.project.as_deref()),
            send(NotebookMsg::Menu((!shown).then_some(projects))),
        );
        let id = item.id.clone();
        line = line.push(ui::dropdown(
            anchor,
            shown.then(|| {
                project_menu(app, look, true, |folder| {
                    send(NotebookMsg::Project(id.clone(), folder))
                })
            }),
            send(NotebookMsg::Menu(None)),
        ));
        if item.note {
            let choose = DiagramMsg::Choose(Goal::Into(item.id.clone()));
            line = line.push(ui::note_pill(
                look,
                icons::DIAGRAM,
                "Diagram".into(),
                send(NotebookMsg::Diagram(choose)),
            ));
        }
    }
    line.wrap().into()
}

/// The most height of a picture beside a session.
const PICTURE: f32 = 480.0;

fn editors<'a>(
    app: &'a App,
    look: &Look,
    item: &HomeTodo,
    editing: &'a Editing,
) -> Column<'a, Msg> {
    let title = ui::title_box(look, &editing.title, !item.note, |action| {
        send(NotebookMsg::Title(action))
    });
    let mut fields = column![title].spacing(SP1 + SP_H);
    if !item.note {
        return fields;
    }
    let typed = |at: usize| move |action| send(NotebookMsg::Body(at, action));
    if let [only] = editing.parts.as_slice() {
        return fields.push(ui::body_box(look, &only.content, typed(0)));
    }
    let mut nth = 0;
    for (at, part) in editing.parts.iter().enumerate() {
        fields = fields.push(match &part.block {
            Block::Text(_) => ui::sheet_words(look, &part.content, at == 0, typed(at)),
            Block::Diagram(fence) => {
                let place = (item.id.clone(), nth);
                nth += 1;
                diagram_card::card(app, look, place, fence.text(), PICTURE)
            }
            Block::Drawing(sketch) => {
                drawing_card::card(app, look, &item.id, &sketch.named, PICTURE)
            }
        });
    }
    fields
}

pub(super) fn may_read(look: &Look, item: &HomeTodo) -> Element<'static, Msg> {
    let id = item.id.clone();
    ui::check(look, "Agents may read it", !item.hidden, move |on| {
        send(NotebookMsg::Hide(id.clone(), !on))
    })
}

/// Opens the form for a fact, filled with the note.
pub(super) fn keep_button(look: &Look, item: &HomeTodo) -> Element<'static, Msg> {
    let keep = crate::app::knowledge::KnowledgeMsg::AddFromNote(item.id.clone());
    ui::btn(look, Kind::Ghost, "Keep as knowledge")
        .size(Size::Sm)
        .on_press(Msg::Knowledge(keep))
        .into()
}

pub(super) fn send_button(app: &App, look: &Look, item: &HomeTodo) -> Element<'static, Msg> {
    let target = send_target(app, item);
    let words = target.as_ref().map_or_else(
        || "Send to a session".to_string(),
        |(_, name)| format!("Send to {}", ui::fit_text(name, 28)),
    );
    ui::btn(look, Kind::Default, words)
        .size(Size::Sm)
        .on_press_maybe(target.map(|(index, _)| send(NotebookMsg::Send(item.id.clone(), index))))
        .into()
}

pub(super) fn delete_button(look: &Look, item: &HomeTodo) -> Element<'static, Msg> {
    ui::btn(look, Kind::DangerQuiet, "Delete")
        .size(Size::Sm)
        .on_press(send(NotebookMsg::Ask(item.id.clone())))
        .into()
}

/// What a closed row says besides the chips.
fn words_after(
    app: &App,
    look: &Look,
    item: &HomeTodo,
    with_project: bool,
) -> Vec<Element<'static, Msg>> {
    let mut words = Vec::new();
    let quiet = |text: String| -> Element<'static, Msg> {
        ui::line(look, Role::Secondary, Ink::Text3, text).into()
    };
    if with_project {
        words.push(quiet(project_name(app, item.project.as_deref())));
    }
    if let Some(author) = &item.author {
        words.push(quiet(format!("Added by {author}")));
    }
    if item.hidden {
        words.push(
            row![
                ui::icon_sized(icons::LOCK, 12.0, look.p.text3),
                quiet("Only you".into())
            ]
            .spacing(SP1)
            .align_y(Vertical::Center)
            .into(),
        );
    }
    words
}

/// A note can be kept as knowledge; a task has nothing in this place.
fn note_keep(look: &Look, item: &HomeTodo) -> Element<'static, Msg> {
    match item.note {
        true => keep_button(look, item),
        false => Space::new().into(),
    }
}

fn title_words(look: &Look, item: &HomeTodo) -> Element<'static, Msg> {
    if item.done {
        ui::struck(look, item.text.clone())
    } else {
        ui::tc(look, Role::Body, Ink::Text, item.text.clone())
            .width(Length::Fill)
            .into()
    }
}

/// One row. `page` rows name their project; the tab's rows show the start of a note instead.
pub(super) fn item_row<'a>(
    app: &'a App,
    look: &Look,
    item: &'a HomeTodo,
    page: bool,
) -> Element<'a, Msg> {
    let look = *look;
    let editing = app
        .notebook
        .editing
        .as_ref()
        .filter(|editing| editing.id == item.id);
    let lead: Element<'a, Msg> = if item.note {
        container(ui::icon_sized(icons::NAV_NOTES, 16.0, look.p.text2))
            .center_x(ui::NOTE_LEAD)
            .into()
    } else {
        ui::round_check(&look, item.done, send(NotebookMsg::Check(item.id.clone())))
    };
    let mut body = Column::new().spacing(SP1 + SP_H).width(Length::Fill);
    match editing {
        Some(editing) => {
            body = body
                .push(editors(app, &look, item, editing))
                .push(link_line(app, &look, item, true))
                .push(may_read(&look, item))
                .push(note_keep(&look, item))
                .push(
                    row![
                        send_button(app, &look, item),
                        ui::btn(&look, Kind::Ghost, "Close")
                            .size(Size::Sm)
                            .on_press(send(NotebookMsg::Close)),
                        Space::new().width(Length::Fill),
                        delete_button(&look, item),
                    ]
                    .spacing(SP1 + SP_H)
                    .align_y(Vertical::Center),
                );
        }
        None => {
            let mut words = Column::new().spacing(SP_H).push(title_words(&look, item));
            let written = note_blocks::words(&item.body);
            if !page && !written.trim().is_empty() {
                let preview: String = written.lines().take(2).collect::<Vec<_>>().join("\n");
                words = words.push(ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::Text3,
                    ui::fit_text(&preview, 110),
                ));
            }
            body = body.push(ui::opens(words, send(NotebookMsg::Open(item.id.clone()))));
            // The session's own notes show their pictures; the others say how many they hold.
            let held = held_words(&item.body);
            let shown = !page && links::links_pane(app, item, app.focused);
            if shown {
                for picture in pictures(app, &look, item) {
                    body = body.push(picture);
                }
            }
            let mut after = words_after(app, &look, item, page);
            if let Some(count) = held.filter(|_| !shown) {
                let mark = ui::icon_sized(icons::DIAGRAM, 12.0, look.p.text3);
                let count = ui::line(&look, Role::Secondary, Ink::Text3, count);
                let held = row![mark, count].spacing(SP1).align_y(Vertical::Center);
                after.push(held.into());
            }
            if !item.links.is_empty() || !after.is_empty() {
                let mut line = row![].spacing(SP2).align_y(Vertical::Center);
                if !item.links.is_empty() {
                    line = line.push(link_line(app, &look, item, false));
                }
                for word in after {
                    line = line.push(word);
                }
                body = body.push(line.wrap());
            }
        }
    }
    ui::note_item(&look, editing.is_some(), row![lead, body].spacing(10))
}

/// The diagrams and drawings of a note, in the order it holds them.
fn pictures(app: &App, look: &Look, item: &HomeTodo) -> Vec<Element<'static, Msg>> {
    let mut nth = 0;
    note_blocks::split(&item.body)
        .into_iter()
        .filter_map(|block| match block {
            Block::Text(_) => None,
            Block::Diagram(fence) => {
                let place = (item.id.clone(), nth);
                nth += 1;
                let source = fence.text();
                Some(diagram_card::picture(app, look, &place, source, PICTURE))
            }
            Block::Drawing(sketch) => {
                let id = &sketch.named.id;
                Some(drawing_card::picture(app, look, &item.id, id, PICTURE))
            }
        })
        .collect()
}

/// The rows of `items` in a column.
pub(super) fn rows<'a>(
    app: &'a App,
    look: &Look,
    items: impl Iterator<Item = &'a HomeTodo>,
    page: bool,
) -> Column<'a, Msg> {
    items.fold(Column::new().spacing(SP_H), |list, item| {
        list.push(item_row(app, look, item, page))
    })
}

/// A heading over a group of rows.
pub(super) fn heading(look: &Look, words: String) -> Element<'static, Msg> {
    container(ui::tc(look, Role::SectionTitle, Ink::Text, words))
        .padding(Padding {
            top: SP3,
            bottom: SP1,
            ..Padding::ZERO
        })
        .into()
}
