//! The Scheduled view's forms and questions.

use super::scheduled::{act, agent_select, project_select};
use crate::app::automation::{Ask, AutomationMsg as Am, ScheduleDraft, TaskDraft};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role, Verb};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const HALF: f32 = (DIALOG - SP6 * 2.0 - SP3) / 2.0;
const PROMPT_HEIGHT: f32 = 96.0;
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

fn labelled<'a>(
    look: &Look,
    label: &'static str,
    control: impl Into<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    column![ui::t(look, Role::Label, label), control.into()]
        .spacing(6)
        .into()
}

fn actions<'a>(look: &Look, save: &'static str, on_save: Am) -> Vec<Element<'a, Msg>> {
    vec![
        ui::btn(look, Kind::Default, "Cancel")
            .on_press(act(Am::Dismiss))
            .into(),
        ui::btn(look, Kind::Primary, save)
            .on_press(act(on_save))
            .into(),
    ]
}

fn schedule_form<'a>(app: &'a App, look: &Look, draft: &'a ScheduleDraft) -> Element<'a, Msg> {
    let form = &draft.form;
    let kinds = vec![
        ui::Choice::new("weekly", "On weekdays"),
        ui::Choice::new("once", "Once"),
    ];
    let mut body = column![
        ui::t(
            look,
            Role::Secondary,
            "Starts an agent on a prompt at the time you choose. It only runs while Dawsha is open."
        ),
        ui::field(look, "Defaults to the start of the prompt", form.name.clone())
            .label("Name")
            .on_input(|v| act(Am::Name(v))),
        row![
            labelled(
                look,
                "Project",
                project_select(app, look, &form.project, HALF, |v| act(Am::Project(v)))
            ),
            labelled(
                look,
                "Agent",
                agent_select(look, form.agent, HALF, |v| act(Am::Agent(v)))
            ),
        ]
        .spacing(SP3),
        labelled(
            look,
            "Prompt",
            ui::area(
                look,
                &draft.prompt,
                "Run the test suite and fix what fails",
                |a| act(Am::Prompt(a)),
                PROMPT_HEIGHT,
                ui::Ground::Well,
            )
        ),
        labelled(
            look,
            "When",
            ui::select_field(
                look,
                kinds,
                if form.once { "once" } else { "weekly" },
                HALF,
                |v| act(Am::Kind(v)),
            )
        ),
    ]
    .spacing(SP3);
    if form.once {
        body = body.push(
            ui::field(look, "YYYY-MM-DD HH:mm", form.date.clone())
                .label("Date and time")
                .mono()
                .width(Length::Fixed(HALF))
                .on_input(|v| act(Am::Date(v))),
        );
    } else {
        let days = DAYS.iter().zip(0_u8..).map(|(name, day)| {
            ui::check(look, *name, form.days.contains(&day), move |on| {
                act(Am::Day(day, on))
            })
        });
        body = body.push(row(days).spacing(SP3)).push(
            ui::field(look, "HH:mm", form.time.clone())
                .label("Time")
                .mono()
                .width(Length::Fixed(HALF))
                .on_input(|v| act(Am::Time(v))),
        );
    }
    body = body.push(ui::check(
        look,
        "Start in a new git worktree, away from your checkout",
        form.worktree,
        |on| act(Am::Worktree(on)),
    ));
    if let Some(error) = &draft.error {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    let (title, save) = if draft.editing.is_some() {
        ("Edit scheduled run", "Save schedule")
    } else {
        ("Add scheduled run", "Add schedule")
    };
    ui::dialog_frame(look, title, body.into(), actions(look, save, Am::Save))
}

fn task_form<'a>(app: &'a App, look: &Look, draft: &'a TaskDraft) -> Element<'a, Msg> {
    let project = app
        .settings
        .sidebar
        .projects
        .iter()
        .find(|p| p.id == draft.project)
        .map_or_else(String::new, |p| p.name.clone());
    let title = ui::fit_width(
        &format!("Add a task to {project}"),
        DIALOG - SP6 * 2.0,
        Role::DialogTitle,
        None,
    )
    .to_string();
    let mut body = column![
        ui::t(
            look,
            Role::Secondary,
            "It runs in its own git worktree when the queue reaches it."
        ),
        labelled(
            look,
            "Prompt",
            ui::area(
                look,
                &draft.prompt,
                "Add tests for the date helpers",
                |a| act(Am::TaskPrompt(a)),
                PROMPT_HEIGHT,
                ui::Ground::Well,
            )
        ),
        labelled(
            look,
            "Agent",
            agent_select(look, draft.agent, HALF, |v| act(Am::TaskAgent(v)))
        ),
    ]
    .spacing(SP3);
    if let Some(error) = &draft.error {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    ui::dialog_frame(
        look,
        title,
        body.into(),
        actions(look, "Add to queue", Am::SaveTask),
    )
}

fn question<'a>(app: &'a App, look: &Look, ask: &Ask) -> Option<Element<'a, Msg>> {
    let held = &app.settings.automation;
    let (verb, kind, name, consequence) = match ask {
        Ask::Schedule(id) => (
            Verb::Delete,
            "schedule",
            held.schedule(id)?.name.as_str(),
            "will no longer run. Sessions it already started are not closed.",
        ),
        Ask::Task(id) => (
            Verb::Remove,
            "task",
            held.task(id)?.name.as_str(),
            "will be taken off the queue. A session it already started is not closed.",
        ),
    };
    Some(ui::confirm(
        look,
        verb,
        kind,
        name,
        consequence,
        act(Am::Confirm),
        act(Am::Dismiss),
    ))
}

/// The layers over the window while a form or question is open.
pub(super) fn layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let look = Look::new(p);
    let mut layers = Vec::new();
    let held = &app.automation;
    // A click beside a form keeps what was typed; beside a question it is a Cancel.
    if let Some(draft) = &held.form {
        layers.push(ui::dialog_layer(&look, schedule_form(app, &look, draft)));
    }
    if let Some(draft) = &held.add {
        layers.push(ui::dialog_layer(&look, task_form(app, &look, draft)));
    }
    if let Some(dialog) = held.ask.as_ref().and_then(|ask| question(app, &look, ask)) {
        layers.push(ui::modal(&look, Space::new(), dialog, act(Am::Dismiss)));
    }
    layers
}
