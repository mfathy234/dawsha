//! Knowledge in the Notes tab of a session's panel: what this session suggested and what it started with.

use super::fact::{kind_word, who};
use super::item::heading;
use super::page::when;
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

fn know(message: KnowledgeMsg) -> Msg {
    Msg::Knowledge(message)
}

/// "2 minutes ago" for today, else the day.
fn ago(at: i64) -> String {
    let minutes = (crate::services::now_millis() - at).max(0) / 60_000;
    match minutes {
        0 => "just now".into(),
        1 => "1 minute ago".into(),
        2..=59 => format!("{minutes} minutes ago"),
        60..=119 => "1 hour ago".into(),
        120..=1439 => format!("{} hours ago", minutes / 60),
        _ => when(at),
    }
}

fn suggestion(look: &Look, row: &Row, first: bool) -> Element<'static, Msg> {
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
    let mut words = column![
        ui::tc(look, Role::Body, Ink::Text, ui::isolate(&fact.title)).width(Length::Fill),
        ui::line(look, Role::Secondary, Ink::Text3, meta),
    ]
    .spacing(SP_H);
    if let Some(file) = fact.files.first() {
        words = words.push(ui::tc(look, Role::MonoSm, Ink::Text3, ui::ltr(&file.path)));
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
    let suggested: Vec<&Row> = view.rows.iter().filter(mine).collect();
    let mut body = Column::new().spacing(SP1);
    if !suggested.is_empty() {
        body = body.push(heading(look, "Suggested in this session".into()));
        for (at, row) in suggested.into_iter().enumerate() {
            body = body.push(suggestion(look, row, at == 0));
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
