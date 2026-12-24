//! The prompt queue of one project.

use super::scheduled::{
    act, agent_select, edge, flat, list, note, one_line, open_pane, padded, project_select, small,
};
use crate::app::automation::{queue_project, AutomationMsg as Am};
use crate::app::{App, Msg};
use crate::automation::saved::{Task, TaskState};
use crate::automation::schedules::agent_label;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{alignment::Vertical, Element, Length};

const STATE_WIDTH: f32 = 56.0;
const ERROR_MAX: f32 = 340.0;
const PROJECT_WIDTH: f32 = 200.0;
const AGENT_WIDTH: f32 = 140.0;
const COUNT_WIDTH: f32 = 72.0;
const PARALLEL_CHOICES: u32 = 5;

fn state_label(state: TaskState) -> (&'static str, Ink) {
    match state {
        TaskState::Queued => ("Queued", Ink::Text3),
        TaskState::Running => ("Running", Ink::Text),
        TaskState::Done => ("Done", Ink::Text3),
        TaskState::Failed => ("Failed", Ink::Danger),
    }
}

fn task_row<'a>(app: &App, look: &Look, task: &Task, first: bool, last: bool) -> Element<'a, Msg> {
    let id = task.id.clone();
    let (label, ink) = state_label(task.state);
    let movable = task.state == TaskState::Queued;
    let mut head = row![
        container(ui::tc(look, Role::Secondary, ink, label)).width(Length::Fixed(STATE_WIDTH)),
        container(one_line(
            look,
            Role::CardTitle,
            Ink::Text,
            task.name.clone()
        ))
        .width(Length::Fill),
    ]
    .spacing(SP2)
    .height(Length::Fixed(H_MD))
    .align_y(Vertical::Center);
    if let Some(open) = open_pane(app, look, task.pane.as_ref()) {
        head = head.push(open);
    }
    if task.state == TaskState::Failed {
        head = head.push(small(
            look,
            Kind::Ghost,
            "Retry",
            Some(Am::Retry(id.clone())),
        ));
    }
    // Only what can be done now: a running or finished task has no place in the order.
    if movable && !(first && last) {
        head = head
            .push(small(
                look,
                Kind::Ghost,
                "Up",
                (!first).then(|| Am::Move(id.clone(), true)),
            ))
            .push(small(
                look,
                Kind::Ghost,
                "Down",
                (!last).then(|| Am::Move(id.clone(), false)),
            ));
    }
    if task.state != TaskState::Running {
        head = head.push(small(look, Kind::Ghost, "Remove", Some(Am::AskRemove(id))));
    }
    let agent = task.agent.unwrap_or(app.settings.automation.agent);
    let asked = flat(&task.prompt);
    let prompt = if asked == task.name {
        agent_label(agent).to_string()
    } else {
        format!("{} · {asked}", agent_label(agent))
    };
    let detail: Element<'a, Msg> = match &task.error {
        Some(error) => {
            let error = flat(error);
            let needed = ui::text_width(&error, Role::Secondary, None).ceil() + 1.0;
            row![
                container(one_line(look, Role::Secondary, Ink::Danger, error))
                    .width(Length::Fixed(needed.min(ERROR_MAX))),
                container(one_line(look, Role::Secondary, Ink::Text3, prompt)).width(Length::Fill),
            ]
            .spacing(SP3)
            .into()
        }
        None => one_line(look, Role::Secondary, Ink::Text3, prompt),
    };
    padded(
        column![
            head,
            row![Space::new().width(Length::Fixed(STATE_WIDTH)), detail].spacing(SP2)
        ]
        .spacing(SP1),
    )
}

fn controls<'a>(app: &App, look: &Look, project: &str, waiting: bool) -> Element<'a, Msg> {
    let held = &app.settings.automation;
    let run = if app.automation.active.contains(project) {
        small(
            look,
            Kind::Default,
            "Stop queue",
            Some(Am::Stop(project.to_string())),
        )
    } else {
        small(
            look,
            Kind::Primary,
            "Start queue",
            waiting.then(|| Am::Start(project.to_string())),
        )
    };
    let counts = (1..=PARALLEL_CHOICES)
        .map(|n| ui::Choice::new(n.to_string(), n.to_string()))
        .collect();
    row![
        small(look, Kind::Default, "Add task", Some(Am::AddTask)),
        run,
        Space::new().width(Length::Fill),
        ui::t(look, Role::Secondary, "Agent"),
        agent_select(look, held.agent, AGENT_WIDTH, |v| act(Am::QueueAgent(v))),
        ui::t(look, Role::Secondary, "At a time"),
        ui::picker::select_field(
            look,
            counts,
            &held.concurrency.to_string(),
            COUNT_WIDTH,
            |v| act(Am::Parallel(v)),
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

pub(super) fn queue_card<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let Some(project) = queue_project(app) else {
        return ui::card_rows(
            look,
            "Task queue",
            vec![],
            padded(ui::empty_line(
                look,
                "Add a project first, then queue prompts for it.",
            )),
        )
        .width(Length::Fill)
        .into();
    };
    let tasks: Vec<&Task> = app
        .settings
        .automation
        .tasks()
        .filter(|t| t.project == project)
        .collect();
    let waiting = tasks.iter().any(|t| t.state == TaskState::Queued);
    let body = if tasks.is_empty() {
        padded(ui::empty_line(
            look,
            "The queue is empty. Add prompts and start the queue to work through them.",
        ))
    } else {
        let count = tasks.len();
        let rows = tasks
            .iter()
            .enumerate()
            .map(|(at, task)| task_row(app, look, task, at == 0, at + 1 == count))
            .collect();
        list(look, rows)
    };
    let select = project_select(app, look, &project, PROJECT_WIDTH, |v| {
        act(Am::QueueProject(v))
    });
    ui::card_rows(
        look,
        "Task queue",
        vec![edge(select)],
        column![
            padded(controls(app, look, &project, waiting)),
            body,
            note(look, "Each task runs in its own worktree. When a session goes idle after working, or exits, the next task starts.")
        ],
    )
    .width(Length::Fill)
    .into()
}
