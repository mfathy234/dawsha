//! The Orchestrator's rows: one for the run of a project, and one under it for each task that runs or needs a look.

use super::rows::send;
use crate::app::sidebar::SidebarMsg;
use crate::app::{App, Msg};
use crate::frame::rows::Row;
use crate::orch::words::{self, NAME_SHOWN};
use crate::orch::OrchUiMsg;
use crate::ui::frame::{cut_line, row_shell, RowSpec};
use crate::ui::{self, Ink, Look, Role};
use dawsha_orchestrator::{Run, TaskState};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};

/// Task rows listed under one Orchestrator.
const TASK_ROWS: usize = 8;

fn listed(state: &TaskState) -> bool {
    !matches!(state, TaskState::Waiting | TaskState::Done)
}

/// The session ids of the runs, which the ordinary session rows leave out.
pub(super) fn sessions_of(runs: &[Run]) -> std::collections::HashSet<String> {
    runs.iter()
        .flat_map(|run| {
            run.session
                .iter()
                .cloned()
                .chain(run.tasks.iter().filter_map(|t| t.session.clone()))
        })
        .collect()
}

/// Puts each open project's runs right under its row, in place of "No sessions".
pub(super) fn add(
    rows: &mut Vec<Row>,
    runs: &[Run],
    project_of: impl Fn(&Run) -> Option<String>,
    folded: &[String],
    filter: &str,
) {
    let filter = filter.trim().to_lowercase();
    for run in runs.iter().rev() {
        let Some(project) = project_of(run) else {
            continue;
        };
        let matches = filter.is_empty()
            || "orchestrator".contains(&filter)
            || run.goal.to_lowercase().contains(&filter);
        let Some(at) = rows
            .iter()
            .position(|r| matches!(r, Row::Project { id, quiet: false } if *id == project))
        else {
            continue;
        };
        if !matches || (filter.is_empty() && folded.contains(&project)) {
            continue;
        }
        if matches!(rows.get(at + 1), Some(Row::NoSessions(_))) {
            rows.remove(at + 1);
        }
        let tasks = run
            .tasks
            .iter()
            .filter(|t| listed(&t.state) && run.is_open())
            .take(TASK_ROWS)
            .map(|t| Row::RunTask(run.id.clone(), t.id.clone()));
        let new: Vec<Row> = std::iter::once(Row::Run(run.id.clone()))
            .chain(tasks)
            .collect();
        rows.splice(at + 1..at + 1, new);
    }
}

/// The number of a session of a run, when its pane is open.
fn open_session(app: &App, session: Option<&str>) -> Option<u64> {
    let id: u64 = session?.parse().ok()?;
    app.panes
        .iter()
        .any(|p| p.snapshot.session.0 == id)
        .then_some(id)
}

fn face<'a>(
    app: &App,
    look: &Look,
    agent: &dawsha_orchestrator::Agent,
    title: String,
    time: String,
    second: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let mut top = row![cut_line(look, Role::Body, Ink::Text, title)]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if !time.is_empty() {
        top = top.push(ui::line(look, Role::Caption, Ink::Text3, time));
    }
    let words = container(column![top, second].spacing(2).width(Length::Fill))
        .width(Length::Fill)
        .clip(true);
    row![super::super::orch::mark(app, look, agent), words]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Start)
        .padding(Padding::from([6.0, 0.0]))
        .into()
}

fn shell<'a>(
    look: &Look,
    face: Element<'a, Msg>,
    indent: f32,
    selected: bool,
    press: Msg,
) -> Element<'a, Msg> {
    let card = row_shell(
        look,
        face,
        None,
        RowSpec {
            foot: ui::tokens::R_CONTROL,
            height: 52.0,
            indent,
            selected,
            on_press: press,
            on_enter: send(SidebarMsg::Cancel),
            on_exit: send(SidebarMsg::Cancel),
            on_context: None,
        },
    );
    container(card)
        .padding(Padding {
            left: ui::tokens::SP4,
            ..Padding::ZERO
        })
        .into()
}

pub(super) fn run_row<'a>(app: &'a App, look: &Look, id: &str) -> Element<'a, Msg> {
    let Some(run) = app.orch_run(id) else {
        return Space::new().into();
    };
    let badge = words::run_badge(run);
    let second = row![
        super::super::orch::chip(look, &badge),
        ui::line(look, Role::Caption, Ink::Text3, words::run_sub(run))
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let face = face(
        app,
        look,
        &run.planner,
        "Orchestrator".to_owned(),
        String::new(),
        second.into(),
    );
    let pane = open_session(app, run.session.as_deref());
    let selected = app.orch.open.as_deref() == Some(id)
        || pane.is_some_and(|session| {
            app.panes
                .get(app.focused)
                .is_some_and(|p| p.snapshot.session.0 == session)
        });
    let press = match pane {
        Some(session) => Msg::OrchUi(OrchUiMsg::OpenSession(session)),
        None => Msg::OrchUi(OrchUiMsg::Open(run.id.clone())),
    };
    let card = shell(look, face, ui::tokens::SP2, selected, press);
    ui::tip_on(look, card, words::cut(&run.goal, words::GOAL_SHOWN))
}

pub(super) fn task_row<'a>(app: &'a App, look: &Look, run: &str, task: &str) -> Element<'a, Msg> {
    let Some((run, task)) = app
        .orch_run(run)
        .and_then(|run| Some((run, run.task(task)?)))
    else {
        return Space::new().into();
    };
    let time = task.started.map_or_else(String::new, |from| {
        words::span(crate::services::now_millis() - from)
    });
    let second = super::super::orch::chip(look, &words::task_badge(run, task));
    let title = words::cut(&task.title, NAME_SHOWN);
    let face = face(app, look, &task.agent, title, time, second);
    let pane = open_session(app, task.session.as_deref());
    let selected = pane.is_some_and(|session| {
        app.panes
            .get(app.focused)
            .is_some_and(|p| p.snapshot.session.0 == session)
    }) || app.orch.task.as_ref().is_some_and(|(_, id)| *id == task.id);
    let press = match pane {
        Some(session) => send(SidebarMsg::Open(session)),
        None => Msg::OrchUi(OrchUiMsg::OpenTask(run.id.clone(), task.id.clone())),
    };
    shell(look, face, ui::tokens::SP6 + ui::tokens::SP2, selected, press)
}
