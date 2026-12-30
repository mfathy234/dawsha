//! The Knowledge part of the Notes page: the facts of one project, and what it says when there are none or it is off.

use super::fact::{self, kind_word};
use super::project_name;
use crate::app::knowledge::KnowledgeMsg;
use crate::app::notebook::{NotebookMsg, ADD_FIELD};
use crate::app::{notebook, App, Msg};
use crate::knowledge_work::{Row, View};
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP5, SP_H};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Severity, Size};
use dawsha_knowledge::{Kind as FactKind, State};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Id, Space};
use iced::{Element, Length, Padding};

const LIST: f32 = 326.0;
/// The search field and the kinds appear once there are more facts than this.
const MANY: usize = 12;
/// Rows drawn at most; the search finds the rest.
const LISTED_MAX: usize = 150;
const OLD: &str = "Not confirmed for 90 days";
const PIN: f32 = 14.0;

fn know(message: KnowledgeMsg) -> Msg {
    Msg::Knowledge(message)
}

/// Where a fact stands in the list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Suggested,
    Check,
    Kept,
    Old,
}

impl Group {
    const ALL: [Group; 4] = [Group::Suggested, Group::Check, Group::Kept, Group::Old];

    fn of(row: &Row) -> Group {
        match (&row.fact.state, row.doubt.as_deref()) {
            (State::Waiting, _) => Group::Suggested,
            (_, Some(OLD)) => Group::Old,
            (_, Some(_)) => Group::Check,
            _ => Group::Kept,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Group::Suggested => "Suggested by agents",
            Group::Check => "Check these",
            Group::Kept => "Kept",
            Group::Old => "Not used for 90 days",
        }
    }
}

fn times(count: i64) -> String {
    match count {
        0 => "not found yet".into(),
        1 => "found once".into(),
        count => format!("found {count} times"),
    }
}

/// The grey line under a fact's title.
fn meta(row: &Row) -> String {
    let fact = &row.fact;
    if fact.state == State::Waiting {
        return format!(
            "{} suggests · {}",
            fact::who(&fact.source),
            fact::ago(fact.created_at)
        );
    }
    format!(
        "{} · from {} · {}",
        kind_word(fact.kind),
        fact::from_short(&fact.source),
        times(fact.found)
    )
}

fn fact_row(look: &Look, row: &Row, chosen: bool, quiet: bool) -> Element<'static, Msg> {
    let fact = &row.fact;
    let waiting = fact.state == State::Waiting;
    let ink = if quiet { Ink::Text2 } else { Ink::Text };
    let mut title =
        row![ui::tc(look, Role::CardTitle, ink, ui::isolate(&fact.title)).width(Length::Fill)]
            .spacing(SP2);
    if fact.pinned && fact.state == State::Kept {
        title = title.push(
            container(ui::icon_sized(icons::PIN, PIN, look.p.text3)).padding(Padding::ZERO.top(3)),
        );
    }
    let mut words = column![title].spacing(SP_H);
    if let Some(doubt) = row.doubt.as_deref().filter(|_| !waiting) {
        words = words.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Needs,
            ui::fit_text(doubt, 80),
        ));
    }
    words = words.push(ui::line(look, Role::Secondary, Ink::Text3, meta(row)));
    ui::note_card(
        look,
        chosen,
        words,
        know(KnowledgeMsg::Select(Some(fact.id))),
    )
}

fn group_line(look: &Look, words: String) -> Element<'static, Msg> {
    container(ui::line(look, Role::Secondary, Ink::Text3, words))
        .padding(Padding {
            top: SP2,
            bottom: SP1,
            left: 14.0,
            right: 0.0,
        })
        .into()
}

/// The heading of the suggested facts with a button that keeps all of them.
fn keep_all(look: &Look, head: Element<'static, Msg>, rows: &[&&Row]) -> Element<'static, Msg> {
    let ids = rows.iter().map(|row| row.fact.id).collect();
    let keep = ui::btn(look, Kind::Default, format!("Keep all {}", rows.len()))
        .size(Size::Sm)
        .on_press(know(KnowledgeMsg::KeepAll(ids)));
    // The heading stands a little low in its line; the button stands level with it.
    let keep = container(keep).padding(Padding::ZERO.top(SP1));
    row![container(head).width(Length::Fill), keep]
        .align_y(Vertical::Center)
        .into()
}

fn bin(app: &App, look: &Look, view: &View, shown: Option<i64>) -> Column<'static, Msg> {
    let open = app.knowledge.bin_open;
    let toggle = ui::btn(look, Kind::Ghost, format!("Deleted · {}", view.bin.len()))
        .size(Size::Sm)
        .on_press(know(KnowledgeMsg::OpenBin(!open)));
    let mut list = column![container(toggle).padding(Padding::from([SP2, SP1]))].spacing(SP_H);
    if !open {
        return list;
    }
    for row in view.bin.iter().take(LISTED_MAX) {
        list = list.push(fact_row(look, row, shown == Some(row.fact.id), true));
    }
    list.push(
        container(
            ui::btn(look, Kind::DangerQuiet, "Delete these for good")
                .size(Size::Sm)
                .on_press(know(KnowledgeMsg::AskEmptyBin)),
        )
        .padding(Padding::from([SP2, SP1])),
    )
}

fn list(
    app: &App,
    look: &Look,
    view: &View,
    shown: Option<i64>,
    quiet: bool,
) -> Element<'static, Msg> {
    let listed = app.knowledge.listed();
    let many = view.rows.len() > MANY;
    let mut list = Column::new().spacing(SP_H);
    if listed.is_empty() && !view.rows.is_empty() {
        list = list.push(group_line(
            look,
            "Nothing matches. Try another word.".into(),
        ));
    }
    let mut left = LISTED_MAX;
    for group in Group::ALL {
        let rows: Vec<&&Row> = listed
            .iter()
            .filter(|row| Group::of(row) == group)
            .collect();
        if rows.is_empty() {
            continue;
        }
        let words = match many || group != Group::Kept {
            true => format!("{} · {}", group.words(), rows.len()),
            false => group.words().to_string(),
        };
        let head = group_line(look, words);
        list = list.push(
            match group == Group::Suggested && rows.len() > 1 && !quiet {
                true => keep_all(look, head, &rows),
                false => head,
            },
        );
        for row in rows.into_iter().take(left) {
            list = list.push(fact_row(look, row, shown == Some(row.fact.id), quiet));
            left -= 1;
        }
    }
    if listed.len() > LISTED_MAX {
        let more = listed.len() - LISTED_MAX;
        list = list.push(group_line(
            look,
            format!("{more} more. Search to find them."),
        ));
    }
    if !view.bin.is_empty() && !quiet {
        list = list.push(bin(app, look, view, shown));
    }
    container(ui::scroll(look, list)).width(LIST).into()
}

fn add_line(app: &App, look: &Look, name: &str, main: bool) -> Element<'static, Msg> {
    let kind = if main { Kind::Primary } else { Kind::Default };
    let send = |message: NotebookMsg| Msg::Notebook(message);
    let line = row![
        ui::field(
            look,
            format!("Add a fact about {name}"),
            app.notebook.draft.clone()
        )
        .id(Id::new(ADD_FIELD))
        .on_input(move |words| send(NotebookMsg::Draft(words)))
        .on_submit(send(NotebookMsg::Add)),
        ui::btn(look, kind, "Add").on_press(send(NotebookMsg::Add)),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    // The form says its own refusals.
    let refused = app
        .knowledge
        .error
        .as_ref()
        .filter(|_| app.knowledge.form.is_none());
    match refused {
        Some(why) => column![
            line,
            ui::line(look, Role::Secondary, Ink::Danger, ui::fit_text(why, 140))
        ]
        .spacing(SP1)
        .into(),
        None => line.into(),
    }
}

fn kinds(app: &App, look: &Look) -> Element<'static, Msg> {
    let chosen = app.knowledge.filter.kind;
    let choice = |label: &'static str, kind: Option<FactKind>| {
        ui::segment(label, chosen == kind, know(KnowledgeMsg::Filter(kind)))
    };
    ui::segmented(
        look,
        ui::SegStyle::Soft,
        true,
        vec![
            choice("All", None),
            choice("Rules", Some(FactKind::Rule)),
            choice("Decisions", Some(FactKind::Decision)),
            choice("Traps", Some(FactKind::Gotcha)),
            choice("How to", Some(FactKind::Howto)),
        ],
    )
}

fn tools(app: &App, look: &Look, count: usize) -> Element<'static, Msg> {
    row![
        ui::field(
            look,
            format!("Search {count} facts"),
            app.knowledge.filter.query.clone()
        )
        .search()
        .on_input(|words| know(KnowledgeMsg::Search(words))),
        kinds(app, look),
    ]
    .spacing(SP3)
    .align_y(Vertical::Center)
    .into()
}

/// What new sessions are given, in one grey line.
fn start_line(app: &App, look: &Look, view: &View, name: &str) -> Element<'static, Msg> {
    let kept = |row: &&Row| row.fact.state == State::Kept;
    let given = view.rows.iter().filter(|row| row.at_start).count();
    let marked = view
        .rows
        .iter()
        .filter(kept)
        .filter(|row| row.fact.pinned)
        .count();
    if !app.settings.knowledge.give_at_start || given == 0 {
        let words = format!("Sessions of {name} find these facts when they need them.");
        return ui::line(look, Role::Body, Ink::Text3, words).into();
    }
    let facts = if marked == 1 { "fact" } else { "facts" };
    let words = match given < marked {
        true => format!("Every new session of {name} starts with {given} of the {marked} marked"),
        false => format!("Every new session of {name} starts with the {given} {facts} marked"),
    };
    // The pin and the full stop stand together, with no gap before the stop.
    let end = row![
        ui::icon_sized(icons::PIN, PIN, look.p.text3),
        ui::line(
            look,
            Role::Body,
            Ink::Text3,
            ". It finds the others when it needs them."
        ),
    ]
    .align_y(Vertical::Center);
    row![ui::line(look, Role::Body, Ink::Text3, words), end]
        .spacing(SP1)
        .align_y(Vertical::Center)
        .wrap()
        .into()
}

fn first_visit(app: &App, look: &Look, name: &str) -> Element<'static, Msg> {
    let say =
        |words: String| container(ui::tc(look, Role::Body, Ink::Text2, words)).max_width(520.0);
    let words = column![
        ui::tc(
            look,
            Role::PageTitle,
            Ink::Text,
            "Notes are for you. Knowledge is for every session."
        ),
        say(format!(
            "A fact kept here is given to each new Claude and Codex session of {name}, so you say it once."
        )),
        say("Agents suggest facts as they work, and you choose which to keep.".into()),
    ]
    .spacing(SP2);
    column![
        add_line(app, look, name, true),
        container(words).padding(Padding::ZERO.top(SP5 * 2.0)),
    ]
    .into()
}

/// The fact the right side shows: the chosen one, else the first of the list.
fn shown_row(app: &App) -> Option<&Row> {
    app.knowledge
        .selected
        .and_then(|id| app.knowledge.row(id))
        .or_else(|| app.knowledge.listed().first().copied())
}

fn split<'a>(app: &'a App, look: &Look, view: &'a View, on: bool) -> Element<'a, Msg> {
    let shown = shown_row(app);
    let side = match shown {
        Some(row) => fact::sheet(look, view, row, on),
        None => ui::note_sheet(look, ui::empty_line(look, "Pick a fact to read it.")),
    };
    row![
        list(app, look, view, shown.map(|row| row.fact.id), !on),
        side
    ]
    .spacing(SP5)
    .height(Length::Fill)
    .into()
}

fn switched_off<'a>(look: &Look, folder: &str, name: &str) -> Element<'a, Msg> {
    let turn_on = ui::btn(look, Kind::Primary, "Turn on")
        .on_press(know(KnowledgeMsg::Enabled(folder.to_owned(), true)));
    ui::callout(
        look,
        Severity::Info,
        format!(
            "Knowledge is off for {name}. No session reads these facts or adds to them. Nothing is deleted."
        ),
        Some(turn_on.into()),
    )
}

pub(super) fn body<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let Some(folder) = notebook::facts_folder(app) else {
        return ui::empty_line(look, "Add a project first. Knowledge belongs to a project.");
    };
    let name = project_name(app, Some(&folder));
    let held = &app.knowledge;
    let key = held.key_of(&folder);
    let loaded = held.project.as_deref() == Some(folder.as_str());
    let Some(view) = held.view.as_ref().filter(|view| loaded && view.key == key) else {
        return match &held.error {
            Some(error) => ui::empty_line(look, error.clone()),
            None => ui::loading(look, format!("Reading the facts of {name}")),
        };
    };
    let on = app.settings.knowledge.is_on(&view.key);
    let top = Padding::ZERO.top(18);
    if !on {
        return column![
            container(switched_off(look, &folder, &name)).padding(top),
            container(split(app, look, view, false))
                .padding(Padding::ZERO.top(SP4))
                .height(Length::Fill),
        ]
        .height(Length::Fill)
        .into();
    }
    if view.rows.is_empty() && view.bin.is_empty() {
        return container(first_visit(app, look, &name)).padding(top).into();
    }
    let mut head = column![add_line(app, look, &name, false)].spacing(SP3);
    if view.rows.len() > MANY {
        head = head.push(tools(app, look, view.rows.len()));
    }
    head = head.push(start_line(app, look, view, &name));
    column![
        container(head).padding(top),
        Space::new().height(SP4),
        container(split(app, look, view, true)).height(Length::Fill),
    ]
    .height(Length::Fill)
    .into()
}
