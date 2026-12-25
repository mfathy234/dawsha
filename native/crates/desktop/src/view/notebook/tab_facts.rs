//! Knowledge in the Notes tab of a session's panel: what this session suggested and what it started with.

use super::fact::{ago, kind_word, waiting_hint, who};
use super::item::heading;
use super::send;
use crate::app::knowledge::{source_of, KnowledgeMsg};
use crate::app::notebook::NotebookMsg;
use crate::app::{knowledge_started, App, Msg};
use crate::knowledge_work::{name_of, Row, View};
use crate::ui::tokens::{SP1, SP2, SP3, SP_H};
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use dawsha_knowledge::State;
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// Lines of the start list drawn at most.
const START_MAX: usize = 40;
/// Letters of a suggestion's text shown before it is opened.
const BODY_SHORT: usize = 120;

fn know(message: KnowledgeMsg) -> Msg {
    Msg::Knowledge(message)
}

/// The body of a suggestion: short, and whole once asked for.
fn body_of(look: &Look, row: &Row, open: bool) -> Option<Element<'static, Msg>> {
    let body = row.fact.body.trim();
    if body.is_empty() {
        return None;
    }
    let long = body.chars().count() > BODY_SHORT || body.contains('\n');
    let shown = match long && !open {
        true => ui::fit_text(body.lines().next().unwrap_or_default(), BODY_SHORT),
        false => body.to_owned(),
    };
    let mut text = column![ui::tc(look, Role::Secondary, Ink::Text2, shown).width(Length::Fill)];
    if long {
        let (label, next) = match open {
            true => ("Less", None),
            false => ("All of it", Some(row.fact.id)),
        };
        text = text.push(
            ui::btn(look, Kind::Ghost, label)
                .size(Size::Sm)
                .on_press(send(NotebookMsg::FactOpen(next))),
        );
    }
    Some(text.into())
}

/// Everything the person agrees to by keeping: the words, the reason, what it retires, and whether it holds a command.
fn suggestion(look: &Look, row: &Row, first: bool, open: bool) -> Element<'static, Msg> {
    let keep = if first { Kind::Primary } else { Kind::Default };
    let fact = &row.fact;
    let id = fact.id;
    let small = |kind: Kind, label: &'static str, message: KnowledgeMsg| {
        ui::btn(look, kind, label)
            .size(Size::Sm)
            .on_press(know(message))
    };
    let meta = format!(
        "{} · {} · {}",
        who(&fact.source),
        ago(fact.created_at),
        kind_word(fact.kind)
    );
    let grey = |words: String| ui::tc(look, Role::Secondary, Ink::Text3, words).width(Length::Fill);
    let mut words = column![
        ui::tc(look, Role::Body, Ink::Text, ui::isolate(&fact.title)).width(Length::Fill),
        ui::line(look, Role::Secondary, Ink::Text3, meta),
    ]
    .spacing(SP_H);
    if let Some(body) = body_of(look, row, open) {
        words = words.push(body);
    }
    if !fact.why.is_empty() {
        words = words.push(grey(format!("Why: {}", fact.why)));
    }
    if let Some(old) = &row.replaces {
        let old = format!("Replaces “{}”. Keeping this retires it.", ui::isolate(old));
        words = words.push(ui::tc(look, Role::Secondary, Ink::Needs, old).width(Length::Fill));
    }
    for file in &fact.files {
        words = words.push(ui::tc(look, Role::MonoSm, Ink::Text3, ui::ltr(&file.path)));
    }
    if fact.runnable {
        words = words.push(grey(waiting_hint(fact).to_owned()));
    }
    let buttons = row![
        small(keep, "Keep", KnowledgeMsg::Keep(id)),
        small(Kind::Ghost, "Edit", KnowledgeMsg::EditOpen(id)),
        small(Kind::Ghost, "Dismiss", KnowledgeMsg::Decline(id)),
    ]
    .spacing(SP1)
    .align_y(Vertical::Center);
    ui::note_item(
        look,
        false,
        words.push(container(buttons).padding([SP1, 0.0])),
    )
}

fn start_line(look: &Look, row: &Row) -> Element<'static, Msg> {
    row![
        container(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            kind_word(row.fact.kind)
        ))
        .width(64),
        ui::tc(look, Role::Body, Ink::Text, ui::isolate(&row.fact.title)).width(Length::Fill),
    ]
    .spacing(SP2)
    .into()
}

fn lists(app: &App, look: &Look, view: &View, folder: &str) -> Column<'static, Msg> {
    let session = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    let me = session.and_then(|session| source_of(app, session));
    let mine = |row: &&Row| {
        row.fact.state == State::Waiting && me.as_ref().is_some_and(|me| row.fact.source.is(me))
    };
    // The oldest first: a new one goes under the others, so nothing moves under the pointer.
    let mut suggested: Vec<&Row> = view.rows.iter().filter(mine).collect();
    suggested.sort_by_key(|row| (row.fact.created_at, row.fact.id));
    let mut body = Column::new().spacing(SP1);
    if !suggested.is_empty() {
        body = body.push(heading(look, "Suggested in this session".into()));
        for (at, row) in suggested.into_iter().enumerate() {
            body = body.push(suggestion(
                look,
                row,
                at == 0,
                app.notebook.fact_open == Some(row.fact.id),
            ));
        }
    }
    let started = session.and_then(|session| knowledge_started::started(app, session));
    let given: Vec<&Row> = match started {
        Some(started) => {
            let had = |row: &&Row| started.ids.contains(&row.fact.id);
            view.rows.iter().chain(&view.bin).filter(had).collect()
        }
        None => view.rows.iter().filter(|row| row.at_start).collect(),
    };
    let title = match started {
        Some(started) => format!("This session started with {}", started.ids.len()),
        None => "New sessions start with".to_string(),
    };
    body = body.push(heading(look, title));
    if given.is_empty() {
        body = body.push(ui::empty_line(
            look,
            "Nothing yet. Mark a fact to give it to every session.",
        ));
    }
    for row in given.iter().take(START_MAX) {
        body = body.push(start_line(look, row));
    }
    let kept = view.rows.len();
    let all = match kept {
        1 => format!("The 1 fact of {}", view.name),
        kept => format!("All {kept} facts of {}", view.name),
    };
    body.push(
        container(
            ui::btn(look, Kind::Ghost, all)
                .size(Size::Sm)
                .on_press(send(NotebookMsg::AllFacts(folder.to_owned()))),
        )
        .padding([SP3, 0.0]),
    )
}

pub(super) fn body<'a>(app: &'a App, look: &Look, project: Option<&str>) -> Element<'a, Msg> {
    let Some(folder) = project else {
        return ui::empty_line(look, "This session has no project, so it has no knowledge.");
    };
    let name = name_of(folder);
    let held = &app.knowledge;
    let key = held.key_of(folder);
    if !app.settings.knowledge.is_on(&key) {
        return ui::empty_line(
            look,
            format!("Knowledge is off for {name}. No session reads its facts."),
        );
    }
    let loaded = held.project.as_deref() == Some(folder);
    match held.view.as_ref().filter(|view| loaded && view.key == key) {
        Some(view) => lists(app, look, view, folder).into(),
        None if loaded && held.error.is_none() => {
            ui::loading(look, format!("Reading the facts of {name}"))
        }
        None => ui::btn(look, Kind::Default, format!("Show the facts of {name}"))
            .size(Size::Sm)
            .on_press(know(KnowledgeMsg::Show(folder.to_owned())))
            .into(),
    }
}
