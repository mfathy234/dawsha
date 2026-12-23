//! The Tasks tab: the project's tasks beside the open task's goal, linked sessions and history.

use crate::app::pages::{current, session_key, Ask, PageMsg, TasksMsg};
use crate::app::{App, Msg};
use crate::project_tasks::Task;
use crate::projects_page;
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4};
use crate::ui::{self, Ground, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length, Padding};

const LIST: f32 = 280.0;
const LINK_PICKER: f32 = 200.0;
const GOAL: f32 = 96.0;

fn agent_label(agent: dawsha_agents::scan::Agent) -> &'static str {
    match agent {
        dawsha_agents::scan::Agent::Claude => "Claude",
        dawsha_agents::scan::Agent::Codex => "Codex",
        dawsha_agents::scan::Agent::Agy => "Antigravity",
    }
}

fn send(message: TasksMsg) -> Msg {
    Msg::Page(PageMsg::Tasks(message))
}

pub(super) fn tab<'a>(app: &'a App, look: &Look, narrow: bool) -> Element<'a, Msg> {
    let lede = ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        "Keep related sessions, notes and commits together across days.",
    );
    let projects = crate::app::sidebar::projects(app);
    if projects.is_empty() {
        return column![lede, ui::empty_line(look, "Add a project to create tasks.")]
            .spacing(SP3)
            .into();
    }
    let state = &app.pages.tasks;
    let choices = projects
        .iter()
        .map(|p| ui::Choice::new(p.id.clone(), ui::ltr(&p.name)))
        .collect();
    let chosen = state.project.clone().unwrap_or_default();
    let pick = column![
        ui::select_field(
            look,
            choices,
            &chosen,
            super::content_width(app),
            |id| send(TasksMsg::Project(id))
        ),
        ui::btn(look, Kind::Primary, "New task").on_press(send(TasksMsg::Ask(Ask::Name))),
    ]
    .spacing(SP2);
    let tasks = list(app, look, &chosen);
    let detail = detail(app, look);
    let columns: Element<'a, Msg> = if narrow {
        column![tasks, detail].spacing(SP4).into()
    } else {
        row![container(tasks).width(Length::Fixed(LIST)), detail]
            .spacing(SP4)
            .into()
    };
    column![lede, pick, columns].spacing(SP3).into()
}

fn list(app: &App, look: &Look, project: &str) -> Element<'static, Msg> {
    let mut rows = Column::new().spacing(SP1);
    let mut any = false;
    for task in app
        .settings
        .tasks
        .iter()
        .filter(|t| t.project_id == project)
    {
        any = true;
        let linked = task.session_keys.len();
        let words = if linked == 1 { "session" } else { "sessions" };
        rows = rows.push(
            ui::list_row(look, ui::ltr(&task.title))
                .secondary(format!("{linked} linked {words}"))
                .selected(app.pages.tasks.task.as_ref() == Some(&task.id))
                .on_press(send(TasksMsg::Select(task.id.clone()))),
        );
    }
    if !any {
        rows = rows.push(ui::empty_line(look, "No tasks in this project yet."));
    }
    ui::flat_card(look, rows).padding(SP2).into()
}

fn detail<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let Some(task) = current(app) else {
        return ui::flat_card(
            look,
            ui::t(look, Role::Body, "Create a task to start its history."),
        )
        .width(Length::Fill)
        .into();
    };
    let head = row![
        container(ui::fill_line(
            look,
            Role::SectionTitle,
            Ink::Text,
            ui::ltr(&task.title)
        ))
        .width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Rename")
            .size(Size::Sm)
            .on_press(send(TasksMsg::Ask(Ask::Rename))),
        ui::btn(look, Kind::DangerQuiet, "Delete").on_press(send(TasksMsg::AskDelete)),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let goal = column![
        ui::tc(look, Role::Secondary, Ink::Text2, "Goal"),
        ui::area(
            look,
            &app.pages.tasks.goal,
            "What is this task trying to achieve?",
            |action| send(TasksMsg::Goal(action)),
            GOAL,
            Ground::Well,
        ),
    ]
    .spacing(SP1);
    ui::flat_card(
        look,
        column![
            head,
            goal,
            linker(app, look, task),
            history(app, look, task)
        ]
        .spacing(SP3),
    )
    .width(Length::Fill)
    .into()
}

fn linker(app: &App, look: &Look, task: &Task) -> Element<'static, Msg> {
    let choices = app
        .pages
        .tasks
        .sessions
        .iter()
        .filter_map(|entry| {
            let key = session_key(entry)?;
            (!task.session_keys.contains(&key)).then(|| {
                let title = ui::fit_text(&entry.session.title, 40);
                let agent = agent_label(entry.session.agent);
                ui::Choice::new(key, ui::ltr(&format!("{agent} · {title}")))
            })
        })
        .collect();
    let chosen = app.pages.tasks.choice.clone().unwrap_or_default();
    row![
        ui::select_field(look, choices, &chosen, LINK_PICKER, |key| send(
            TasksMsg::Choose(key)
        )),
        ui::btn(look, Kind::Default, "Link session").on_press_maybe(
            app.pages
                .tasks
                .choice
                .is_some()
                .then(|| send(TasksMsg::Link))
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

fn entry_row(
    look: &Look,
    words: String,
    time: Option<i64>,
    actions: Vec<Element<'static, Msg>>,
) -> Element<'static, Msg> {
    let mut line = row![
        container(ui::fill_line(look, Role::Body, Ink::Text, ui::ltr(&words))).width(Length::Fill)
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if let Some(at) = time {
        line = line.push(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            projects_page::when(at),
        ));
    }
    for action in actions {
        line = line.push(action);
    }
    column![
        ui::seam(look),
        container(line).padding(Padding::from([SP2, 0.0]))
    ]
    .into()
}

fn history(app: &App, look: &Look, task: &Task) -> Element<'static, Msg> {
    let small = |label: &'static str, message: TasksMsg| -> Element<'static, Msg> {
        ui::btn(look, Kind::Ghost, label)
            .size(Size::Sm)
            .on_press(send(message))
            .into()
    };
    let head = row![
        ui::line(look, Role::CardTitle, Ink::Text, "History"),
        Space::new().width(Length::Fill),
        small("Add note", TasksMsg::Ask(Ask::Note)),
        small("Link commit", TasksMsg::Ask(Ask::Commit)),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let mut rows = column![head];
    for event in task.events.iter().rev() {
        let kind = if event.commit { "Commit" } else { "Note" };
        rows = rows.push(entry_row(
            look,
            format!("{kind} · {}", event.text),
            Some(event.at),
            vec![small("Remove", TasksMsg::RemoveEvent(event.id.clone()))],
        ));
    }
    for key in &task.session_keys {
        let found = app
            .pages
            .tasks
            .sessions
            .iter()
            .find(|entry| session_key(entry).as_ref() == Some(key));
        let mut actions = Vec::new();
        let words = match found {
            Some(entry) => {
                actions.push(small("Resume", TasksMsg::Resume(key.clone())));
                format!(
                    "{} · {}",
                    agent_label(entry.session.agent),
                    entry.session.title
                )
            }
            None => format!("{} (transcript unavailable)", ui::fit_text(key, 20)),
        };
        actions.push(small("Unlink", TasksMsg::Unlink(key.clone())));
        rows = rows.push(entry_row(look, words, None, actions));
    }
    rows.push(entry_row(
        look,
        "Task created".to_string(),
        Some(task.created_at),
        Vec::new(),
    ))
    .into()
}

/// The dialog that takes a task's name or a history entry, or asks before a task is deleted.
pub(super) fn dialog<'a>(app: &'a App, p: Palette) -> Option<Element<'a, Msg>> {
    let look = Look::new(p);
    let state = &app.pages.tasks;
    if let Some(task) = state
        .deleting
        .as_ref()
        .and_then(|id| app.settings.tasks.iter().find(|t| &t.id == id))
    {
        return Some(ui::dialog_layer(
            &look,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "task",
                &ui::ltr(&ui::fit_text(&task.title, 30)),
                "and its history are removed from Dawsha. Linked agent transcripts and project files stay on disk.",
                send(TasksMsg::Delete),
                send(TasksMsg::Cancel),
            ),
        ));
    }
    let (ask, text) = state.asking.as_ref()?;
    let (title, label, verb) = match ask {
        Ask::Name => ("New task", "Task name", "Create task"),
        Ask::Rename => ("Rename task", "Task name", "Rename"),
        Ask::Note => ("Add a task note", "What happened?", "Add to history"),
        Ask::Commit => ("Link a commit", "Commit hash or URL", "Add to history"),
    };
    let field = column![
        ui::tc(&look, Role::Secondary, Ink::Text2, label),
        ui::field(&look, "", text.clone())
            .on_input(|text| send(TasksMsg::Text(text)))
            .on_submit(send(TasksMsg::Confirm)),
    ]
    .spacing(SP1);
    Some(ui::dialog_layer(
        &look,
        ui::dialog_frame(
            &look,
            title,
            field.into(),
            vec![
                ui::btn(&look, Kind::Ghost, "Cancel")
                    .on_press(send(TasksMsg::Cancel))
                    .into(),
                ui::btn(&look, Kind::Primary, verb)
                    .on_press_maybe((!text.trim().is_empty()).then(|| send(TasksMsg::Confirm)))
                    .into(),
            ],
        ),
    ))
}
