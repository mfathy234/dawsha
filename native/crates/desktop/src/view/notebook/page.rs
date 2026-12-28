//! The "Notes and tasks" page: the tasks with their Done group, or the notes beside the one being read and written.

use super::diagram_card;
use super::drawing_card::{self, held_words};
use super::item::{
    delete_button, heading, keep_button, link_line, may_read, project_menu, rows, send_button,
};
use super::{folders, project_name, send};
use crate::app::notebook::diagrams::{self, DiagramMsg, Goal};
use crate::app::notebook::{Editing, Menu, NotebookMsg, Scope, Shown, ADD_FIELD};
use crate::app::{notebook, App, Msg};
use crate::home_todos::HomeTodo;
use crate::note_blocks::{self, Block};
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP5, SP6, SP_H};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Id, Space};
use iced::{Element, Length, Padding};

const WIDTH: f32 = 1060.0;
const PAD: f32 = 28.0;
/// The room of the title, its two tabs and the gap before the projects.
const TITLE: f32 = 390.0;
const LIST: f32 = 300.0;
const SCOPES: usize = 5;

/// The first that fit, with `chosen` always among them.
fn fitting(folders: Vec<String>, chosen: Option<&str>) -> Vec<String> {
    let is_chosen = |folder: &String| chosen.is_some_and(|c| crate::recent::same(c, folder));
    let late = folders.iter().skip(SCOPES).find(|f| is_chosen(f)).cloned();
    let mut shown: Vec<String> = folders.into_iter().take(SCOPES).collect();
    if let Some(late) = late {
        shown.pop();
        shown.push(late);
    }
    shown
}

/// The projects the switch offers: those with items, and the one picked.
fn scopes(app: &App) -> Vec<String> {
    let used = |folder: &str| {
        app.settings.home_todos.iter().any(|item| {
            item.project
                .as_deref()
                .is_some_and(|project| crate::recent::same(project, folder))
        }) || app.notebook.scope == Scope::Project(folder.to_string())
    };
    let chosen = match &app.notebook.scope {
        Scope::Project(folder) => Some(folder.as_str()),
        _ => None,
    };
    let used = folders(app).into_iter().filter(|folder| used(folder));
    fitting(used.collect(), chosen)
}

/// Knowledge, with how many suggestions wait.
fn facts_choice(app: &App) -> ui::SegItem<Msg> {
    let label = match app.knowledge.waiting {
        0 => "Knowledge".to_string(),
        waiting => format!("Knowledge · {waiting}"),
    };
    // The number counts every project, so where the shown one has none a press goes to one that has.
    let here = notebook::facts_folder(app).map_or(0, |folder| app.knowledge.waits_in(&folder));
    let press = if app.knowledge.waiting > 0 && here == 0 {
        NotebookMsg::WaitingFacts
    } else {
        NotebookMsg::Show(Shown::Knowledge)
    };
    ui::segment(label, app.notebook.shown == Shown::Knowledge, send(press))
}

/// The projects Knowledge offers: the shown one first, then the added ones.
fn fact_scopes(app: &App) -> Vec<String> {
    let shown = notebook::facts_folder(app);
    let others = folders(app)
        .into_iter()
        .filter(|folder| Some(folder) != shown.as_ref());
    shown.iter().cloned().chain(others).take(SCOPES).collect()
}

/// The way to the projects the switch leaves out.
fn more(app: &App, look: &Look) -> Element<'static, Msg> {
    let shown = app.notebook.menu == Some(Menu::Scopes);
    let anchor = ui::btn(look, Kind::Ghost, "More")
        .size(Size::Sm)
        .trailing(icons::CHEVRON_DOWN)
        .on_press(send(NotebookMsg::Menu((!shown).then_some(Menu::Scopes))));
    let general = app.notebook.shown != Shown::Knowledge;
    ui::dropdown(
        anchor,
        shown.then(|| {
            project_menu(app, look, general, |folder| {
                let scope = folder.map_or(Scope::General, Scope::Project);
                send(NotebookMsg::Narrow(scope))
            })
        }),
        send(NotebookMsg::Menu(None)),
    )
}

fn head(app: &App, look: &Look) -> Element<'static, Msg> {
    let shown = |label: &'static str, which: Shown| {
        ui::segment(
            label,
            app.notebook.shown == which,
            send(NotebookMsg::Show(which)),
        )
    };
    let scope = |label: String, which: Scope| {
        let selected = app.notebook.scope == which;
        ui::segment(label, selected, send(NotebookMsg::Narrow(which)))
    };
    let facts = app.notebook.shown == Shown::Knowledge;
    let mut choices = Vec::new();
    let mut wide = TITLE;
    if !facts {
        choices.push(scope("Everything".into(), Scope::Everything));
        wide += choice_width("Everything") + choice_width("General");
    }
    let projects = if facts { fact_scopes(app) } else { scopes(app) };
    let left_out = folders(app).len() > projects.len();
    for folder in projects {
        let name = project_name(app, Some(&folder));
        wide += choice_width(&name);
        let chosen = facts && notebook::facts_folder(app).as_deref() == Some(folder.as_str());
        let which = Scope::Project(folder);
        let selected = chosen || app.notebook.scope == which;
        choices.push(ui::segment(
            name,
            selected,
            send(NotebookMsg::Narrow(which)),
        ));
    }
    if !facts {
        choices.push(scope("General".into(), Scope::General));
    }
    let title = row![
        ui::note_heading(look, "Notes and tasks"),
        ui::segmented(
            look,
            ui::SegStyle::Soft,
            false,
            vec![
                shown("Tasks", Shown::Tasks),
                shown("Notes", Shown::Notes),
                facts_choice(app),
            ],
        ),
    ]
    .spacing(SP4)
    .align_y(Vertical::Center);
    // The projects stand at the end of the title's line, and under it when they do not fit.
    let mut choices = row![ui::segmented(look, ui::SegStyle::Soft, false, choices)]
        .spacing(SP1)
        .align_y(Vertical::Center);
    if left_out {
        choices = choices.push(more(app, look));
        wide += choice_width("More") + SP5;
    }
    let room = (app.grid_area().w + 2.0 * crate::theme::GAP).min(WIDTH) - 2.0 * PAD;
    if wide <= room {
        return row![title, Space::new().width(Length::Fill), choices]
            .align_y(Vertical::Center)
            .into();
    }
    column![title, choices].spacing(SP4).into()
}

/// The most room one choice of the project switch takes.
fn choice_width(label: &str) -> f32 {
    ui::text_width(label, Role::Label, None) + 32.0
}

fn add_line(app: &App, look: &Look) -> Element<'static, Msg> {
    let hint = match app.notebook.shown {
        Shown::Tasks | Shown::Knowledge => "Add a task",
        Shown::Notes => "Add a note",
    };
    let shown = app.notebook.menu == Some(Menu::DraftProject);
    let picked = notebook::draft_project(app);
    let anchor = ui::btn(look, Kind::Default, project_name(app, picked.as_deref()))
        .icon(icons::FOLDER)
        .trailing(icons::CHEVRON_DOWN)
        .on_press(send(NotebookMsg::Menu(
            (!shown).then_some(Menu::DraftProject),
        )));
    let mut line = row![
        ui::field(look, hint, app.notebook.draft.clone())
            .id(Id::new(ADD_FIELD))
            .on_input(|words| send(NotebookMsg::Draft(words)))
            .on_submit(send(NotebookMsg::Add)),
        ui::dropdown(
            anchor,
            shown.then(|| {
                project_menu(app, look, true, |folder| {
                    send(NotebookMsg::DraftProject(folder))
                })
            }),
            send(NotebookMsg::Menu(None)),
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if app.notebook.shown == Shown::Notes {
        let choose = send(NotebookMsg::Diagram(DiagramMsg::Choose(Goal::Fresh)));
        line = line.push(
            ui::btn(look, Kind::Default, "Diagram")
                .icon(icons::DIAGRAM)
                .on_press(choose),
        );
    }
    line.push(ui::btn(look, Kind::Primary, "Add").on_press(send(NotebookMsg::Add)))
        .into()
}

fn tasks<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mine = |done: bool| {
        app.settings
            .home_todos
            .iter()
            .filter(move |item| !item.note && item.done == done)
            .filter(|item| app.notebook.scope.holds(item))
    };
    let mut list = Column::new();
    if mine(false).next().is_none() {
        list = list.push(ui::empty_line(look, "Nothing to do here."));
    }
    list = list.push(rows(app, look, mine(false), true));
    if mine(true).next().is_some() {
        list = list
            .push(heading(look, "Done".into()))
            .push(rows(app, look, mine(true), true));
    }
    ui::scroll(look, list)
}

/// "Today", "Yesterday", the weekday within a week, else "3 Dec".
pub(super) fn when(at: i64) -> String {
    use chrono::TimeZone;
    let Some(then) = chrono::Local.timestamp_millis_opt(at).single() else {
        return String::new();
    };
    match (chrono::Local::now().date_naive() - then.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => then.format("%A").to_string(),
        _ => then.format("%-d %b").to_string(),
    }
}

fn note_card(app: &App, look: &Look, item: &HomeTodo, chosen: bool) -> Element<'static, Msg> {
    let look = *look;
    // Only the start is shown, and a note can be long.
    let held = held_words(&item.body);
    let start: String = note_blocks::words(&item.body).chars().take(200).collect();
    let preview = start.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut words = column![row![
        ui::fill_line(&look, Role::CardTitle, Ink::Text, item.text.clone()),
        ui::line(&look, Role::Secondary, Ink::Text3, when(item.changed_at)),
    ]
    .spacing(10)]
    .spacing(SP_H);
    if !preview.is_empty() {
        words = words.push(ui::tc(
            &look,
            Role::Secondary,
            Ink::Text3,
            ui::fit_text(&preview, 90),
        ));
    }
    let quiet = |text: String| ui::line(&look, Role::Secondary, Ink::Text3, text);
    let mut under = row![quiet(project_name(app, item.project.as_deref()))]
        .spacing(SP1 + SP_H)
        .align_y(Vertical::Center);
    if let Some(held) = held {
        under = under
            .push(quiet("·".into()))
            .push(ui::icon_sized(icons::DIAGRAM, 12.0, look.p.text3))
            .push(quiet(held));
    }
    words = words.push(under);
    ui::note_card(
        &look,
        chosen,
        words,
        send(NotebookMsg::Open(item.id.clone())),
    )
}

/// The most height of a picture inside a note.
const PICTURE: f32 = 366.0;

/// The words of the note alone, or its blocks one under another when it holds pictures.
fn body_of<'a>(app: &'a App, look: &Look, editing: &'a Editing) -> Element<'a, Msg> {
    let typed = |at: usize| move |action| send(NotebookMsg::Body(at, action));
    if let [only] = editing.parts.as_slice() {
        return ui::sheet_body(look, &only.content, typed(0));
    }
    let mut body = Column::new().spacing(SP3);
    let mut nth = 0;
    for (at, part) in editing.parts.iter().enumerate() {
        body = body.push(match &part.block {
            Block::Text(_) => ui::sheet_words(look, &part.content, at == 0, typed(at)),
            Block::Diagram(fence) => {
                let place = (editing.id.clone(), nth);
                nth += 1;
                diagram_card::card(app, look, place, fence.text(), PICTURE)
            }
            Block::Drawing(sketch) => {
                drawing_card::card(app, look, &editing.id, &sketch.named, PICTURE)
            }
        });
    }
    let body = container(body).padding(Padding::ZERO.right(SP3).bottom(SP2));
    ui::scroll_named(look, diagrams::SHEET, body)
}

/// The note being read and written.
fn editor<'a>(app: &'a App, look: &Look, item: &'a HomeTodo) -> Element<'a, Msg> {
    let look = *look;
    let Some(editing) = app.notebook.editing.as_ref().filter(|e| e.id == item.id) else {
        return Space::new().width(Length::Fill).into();
    };
    let title = ui::sheet_title(&look, &editing.title, |action| {
        send(NotebookMsg::Title(action))
    });
    let body = body_of(app, &look, editing);
    let mut meta = row![ui::line(
        &look,
        Role::Secondary,
        Ink::Text3,
        when(item.changed_at)
    )]
    .spacing(SP2);
    if let Some(author) = &item.author {
        meta = meta.push(ui::line(
            &look,
            Role::Secondary,
            Ink::Text3,
            format!("Added by {author}"),
        ));
    }
    let actions = row![
        send_button(app, &look, item),
        container(may_read(&look, item)).padding(Padding::ZERO.left(SP2)),
        keep_button(&look, item),
        Space::new().width(Length::Fill),
        delete_button(&look, item),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let card = column![
        title,
        container(meta).padding(Padding {
            top: SP1,
            bottom: 14.0,
            ..Padding::ZERO
        }),
        body,
        link_line(app, &look, item, true),
        container(ui::rule(&look)).padding(Padding::from([14.0, 0.0])),
        actions,
    ];
    ui::note_sheet(&look, card)
}

fn notes<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let Some(shown) = notebook::page_note(app) else {
        return ui::empty_line(look, "No notes here yet. Write the first one above.");
    };
    let list = app
        .settings
        .home_todos
        .iter()
        .filter(|item| item.note && app.notebook.scope.holds(item))
        .fold(Column::new().spacing(SP_H), |list, item| {
            list.push(note_card(app, look, item, item.id == shown.id))
        });
    row![
        container(ui::scroll(look, list)).width(LIST),
        editor(app, look, shown)
    ]
    .spacing(SP5)
    .height(Length::Fill)
    .into()
}

pub(in crate::view) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let content = match app.notebook.shown {
        Shown::Tasks => tasks(app, &look),
        Shown::Notes => notes(app, &look),
        Shown::Knowledge => super::facts::body(app, &look),
    };
    let mut body = column![head(app, &look)].height(Length::Fill);
    if app.notebook.shown != Shown::Knowledge {
        body = body.push(container(add_line(app, &look)).padding(Padding {
            top: 18.0,
            bottom: SP6,
            ..Padding::ZERO
        }));
    }
    let body = body.push(container(content).height(Length::Fill));
    container(container(body).max_width(WIDTH).padding(PAD))
        .center_x(Length::Fill)
        .height(Length::Fill)
        .into()
}
