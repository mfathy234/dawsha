//! The Orchestrator's page: the goal, what it did, what it asks, and the message box.

use super::{agent_name, chip, cut_text, mark, says, send};
use crate::app::sessions::SessionsMsg;
use crate::app::{App, Msg};
use crate::orch::words::{self, GOAL_SHOWN, MAX_LISTED, NAME_SHOWN};
use crate::orch::{Confirm, OrchUiMsg, Pick, Pr};
use crate::ui::tokens::{SP1, SP2, SP3, SP4};
use crate::ui::{self, icons, IconSize, Ink, Kind as Button, Look, Role, Tone};
use dawsha_orchestrator::{
    plan as plans, questions, Agent, AnsweredBy, Question, Run, RunState, Task, TaskState,
};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length};

/// The widest the conversation gets on a wide window.
const COLUMN: f32 = 760.0;
/// Answered questions and finished tasks the chat lists at most.
const LISTED: usize = 12;

/// The page for a session of the Orchestrator, in place of its terminal.
pub(in crate::view) fn session_page<'a>(app: &'a App, session: u64) -> Option<Element<'a, Msg>> {
    let run = app.orch_page_of(session)?;
    let look = Look::new(crate::theme::palette_of(&app.settings));
    Some(body(app, &look, run))
}

pub(super) fn body<'a>(app: &'a App, look: &Look, run: &'a Run) -> Element<'a, Msg> {
    let talk = conversation(app, look, run);
    let talk = container(container(talk).max_width(COLUMN))
        .center_x(Length::Fill)
        .padding([SP4, 20.0]);
    column![
        head(look, run),
        ui::seam(look),
        container(ui::scroll_talk(look, talk)).height(Length::Fill),
    ]
    .push(run.is_open().then(|| {
        container(container(composer(app, look, run)).max_width(COLUMN))
            .center_x(Length::Fill)
            .padding([SP2, SP4])
    }))
    .height(Length::Fill)
    .into()
}

fn head<'a>(look: &Look, run: &Run) -> Element<'a, Msg> {
    let project = crate::recent::label(&run.project);
    let mut head = row![
        container(cut_text(look, Role::Body, Ink::Text2, &project, NAME_SHOWN)).width(Length::Fill),
        chip(look, &words::run_badge(run)),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center);
    match run.state {
        RunState::Working => {
            head = head.push(
                ui::btn(look, Button::Default, "Pause")
                    .size(ui::Size::Sm)
                    .on_press(send(OrchUiMsg::Pause(run.id.clone()))),
            );
        }
        RunState::Paused => {
            head = head.push(
                ui::btn(look, Button::Primary, "Carry on")
                    .size(ui::Size::Sm)
                    .on_press(send(OrchUiMsg::Resume(run.id.clone()))),
            );
        }
        _ => {}
    }
    head = head.push(
        ui::btn(look, Button::Ghost, "See the line")
            .size(ui::Size::Sm)
            .on_press(Msg::Factory(crate::app::factory::FactoryMsg::Show(
                run.id.clone(),
            ))),
    );
    if run.state == RunState::Done && run.when == dawsha_orchestrator::When::Tonight {
        head = head.push(
            ui::btn(look, Button::Ghost, "Morning report")
                .size(ui::Size::Sm)
                .on_press(send(OrchUiMsg::Morning(run.id.clone()))),
        );
    }
    container(head)
        .height(Length::Fixed(44.0))
        .padding([0.0, SP4])
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

fn bubble<'a>(look: &Look, text: &str) -> Element<'a, Msg> {
    let words = cut_text(look, Role::Body, Ink::Text, text, GOAL_SHOWN * 4);
    container(ui::orch::bubble(look, COLUMN * 0.72, words))
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .into()
}

fn said<'a>(look: &Look, text: String) -> Element<'a, Msg> {
    cut_text(look, Role::Body, Ink::Text, &text, GOAL_SHOWN * 4)
}

fn conversation<'a>(app: &'a App, look: &Look, run: &'a Run) -> Element<'a, Msg> {
    let mut talk = Column::new().spacing(18).push(bubble(look, &run.goal));
    match run.state {
        RunState::Planning => {
            let words = said(look, "Reading the project and writing the plan.".into());
            talk = talk.push(says(app, look, run, words, None));
        }
        RunState::NeedsApproval => talk = talk.push(plan(app, look, run)),
        RunState::Scheduled => {
            let words = said(
                look,
                "Planned. I start at 23:00, work until 07:00 and carry on after a usage limit. The report waits here in the morning.".into(),
            );
            talk = talk.push(says(app, look, run, words, None));
        }
        _ => talk = history(app, look, run, talk),
    }
    for (id, text) in &app.orch.sent {
        if *id != run.id {
            continue;
        }
        talk = talk.push(bubble(look, text)).push(says(
            app,
            look,
            run,
            said(
                look,
                "Noted. I use it for the tasks that have not started yet.".into(),
            ),
            None,
        ));
    }
    if let Some(session) = app.orch_terminal_asks(&run.id).filter(|_| run.is_open()) {
        talk = talk.push(terminal_asks(app, look, run, session));
    }
    if let Some(question) = run.asks_person().filter(|_| run.is_open()) {
        talk = talk.push(ask_card(app, look, run, question));
    }
    match run.state {
        RunState::Done => talk = talk.push(finished(app, look, run)),
        RunState::Stopped => {
            let words = said(
                look,
                "You ended this run. The branches and worktrees stay.".into(),
            );
            talk = talk.push(says(app, look, run, words, None));
        }
        _ => {}
    }
    talk.width(Length::Fill).into()
}

fn history<'a>(
    app: &'a App,
    look: &Look,
    run: &'a Run,
    mut talk: Column<'a, Msg>,
) -> Column<'a, Msg> {
    let working = run
        .tasks
        .iter()
        .filter(|t| matches!(t.state, TaskState::Working | TaskState::Checking))
        .count();
    // The plan's own tasks: fixes and the agents that try to break it came later.
    let (_, count) = run.progress();
    if count == 0 {
        return talk;
    }
    let mut intro = format!("{count} {}.", if count == 1 { "task" } else { "tasks" });
    if run.small.kind == "local" {
        intro.push_str(crate::system_words::on(
            " The small ones go to the free model on this PC.",
            " The small ones go to the free model on this Mac.",
        ));
    }
    if working > 1 {
        intro.push_str(&format!(
            " {working} run now, because they touch different files."
        ));
    }
    let answered: Vec<&Question> = run
        .questions
        .iter()
        .filter(|q| q.answered_by == Some(AnsweredBy::Orchestrator))
        .collect();
    let under = (!answered.is_empty()).then(|| {
        let mut list = Column::new();
        for question in answered.iter().rev().take(LISTED).rev() {
            list = list
                .push(ui::seam(look))
                .push(asked(app, look, run, question));
        }
        list.push(ui::seam(look)).into()
    });
    talk = talk.push(says(app, look, run, said(look, intro), under));
    let done: Vec<&Task> = run
        .tasks
        .iter()
        .filter(|t| t.state == TaskState::Done)
        .collect();
    if !done.is_empty() {
        let mut lines = Column::new().spacing(SP1);
        for task in done.iter().rev().take(LISTED).rev() {
            let summary = task.summary.as_deref().unwrap_or("The checks pass.");
            let title = words::cut(&task.title, NAME_SHOWN);
            lines = lines.push(said(look, format!("“{title}” is done. {summary}")));
        }
        talk = talk.push(says(app, look, run, lines, None));
    }
    for task in run.tasks.iter().take(MAX_LISTED) {
        match task.state {
            TaskState::Failed => talk = talk.push(failed(app, look, run, task)),
            TaskState::Limited { .. } => talk = talk.push(limited(app, look, run, task)),
            _ => {}
        }
    }
    let mine = run
        .questions
        .iter()
        .filter(|q| q.answered_by == Some(AnsweredBy::Person));
    for question in mine
        .rev()
        .take(LISTED)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let answer = question.answer.as_deref().unwrap_or_default();
        talk = talk.push(bubble(look, answer)).push(says(
            app,
            look,
            run,
            said(look, "Good, the task can go on.".into()),
            None,
        ));
    }
    talk
}

/// One question a worker asked and the Orchestrator answered.
fn asked<'a>(app: &App, look: &Look, run: &Run, question: &Question) -> Element<'a, Msg> {
    let agent = question
        .task
        .as_deref()
        .and_then(|id| run.task(id))
        .map_or_else(|| run.planner.clone(), |t| t.agent.clone());
    let who = format!("{} asked: ", agent_name(app, &agent));
    let mut top = row![ui::orch::question(
        look,
        who,
        words::cut(&question.text, GOAL_SHOWN)
    )]
    .spacing(SP2)
    .align_y(Alignment::Center);
    if let Some(allowed) = question.allowed {
        let (word, tone) = if allowed {
            ("Yes", Tone::Done)
        } else {
            ("No", Tone::Error)
        };
        top = top.push(ui::chip::<Msg>(look, tone, word).size(ui::ChipSize::Sm));
    }
    let answer = question.answer.as_deref().unwrap_or_default();
    let words = column![
        top,
        cut_text(look, Role::Secondary, Ink::Text3, answer, GOAL_SHOWN * 2)
    ]
    .spacing(2)
    .width(Length::Fill);
    container(row![mark(app, look, &agent), words].spacing(SP2))
        .padding([10.0, 0.0])
        .into()
}

fn plan<'a>(app: &'a App, look: &Look, run: &'a Run) -> Element<'a, Msg> {
    let count = run.tasks.len();
    let intro = format!(
        "I split it into {count} {}. Nothing starts until you agree.",
        if count == 1 { "task" } else { "tasks" }
    );
    let mut rows = Column::new();
    for (at, task) in run.tasks.iter().enumerate().take(MAX_LISTED) {
        rows = rows
            .push(ui::seam(look))
            .push(plan_row(app, look, run, at, task));
    }
    let start = ui::btn(look, Button::Primary, "Start the work").on_press_maybe(
        (count > 0).then(|| send(OrchUiMsg::Approve(run.id.clone(), plans::revision(run)))),
    );
    let change =
        ui::btn(look, Button::Default, "Change the plan").on_press(send(OrchUiMsg::ChangePlan));
    let under = column![rows, row![start, change].spacing(SP2),]
        .spacing(SP3)
        .into();
    says(app, look, run, said(look, intro), Some(under))
}

fn plan_row<'a>(
    app: &'a App,
    look: &Look,
    run: &'a Run,
    at: usize,
    task: &'a Task,
) -> Element<'a, Msg> {
    let pick = Pick::Task(run.id.clone(), task.id.clone());
    let open = app.orch.menu.as_ref() == Some(&pick);
    let agent = ui::content_button(
        look,
        Button::Ghost,
        container(mark(app, look, &task.agent)).padding(2),
        send(OrchUiMsg::Menu(pick)),
    );
    let agent = ui::tip_on(
        look,
        agent,
        format!("Done by {}. Change", agent_name(app, &task.agent)),
    );
    let line = row![
        container(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{}", at + 1)
        ))
        .width(Length::Fixed(18.0)),
        agent,
        container(cut_text(
            look,
            Role::Secondary,
            Ink::Text,
            &task.title,
            NAME_SHOWN
        ))
        .width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, words::order(run, at)),
    ]
    .spacing(SP2)
    .height(Length::Fixed(34.0))
    .align_y(Alignment::Center);
    if !open {
        return line.into();
    }
    column![line, agent_choices(app, look, run, task)].into()
}

/// The agents a task may go to: the three of the run.
pub(super) fn agent_choices<'a>(
    app: &App,
    look: &Look,
    run: &Run,
    task: &Task,
) -> Element<'a, Msg> {
    let mut agents: Vec<&Agent> = vec![&run.planner];
    for agent in [&run.small, &run.hard] {
        if !agents.contains(&agent) {
            agents.push(agent);
        }
    }
    let mut list = row![].spacing(SP2);
    for agent in agents {
        let selected = *agent == task.agent;
        let mut button = ui::btn(look, Button::Default, agent_name(app, agent))
            .size(ui::Size::Sm)
            .pressed(selected)
            .on_press(send(OrchUiMsg::SetAgent {
                run: run.id.clone(),
                task: task.id.clone(),
                agent: agent.clone(),
            }));
        if selected {
            button = button.icon(icons::CHECK);
        }
        list = list.push(button);
    }
    container(list.wrap()).padding([SP1, 26.0]).into()
}

/// The agent waits at a question of its own, which only its terminal can answer.
fn terminal_asks<'a>(app: &'a App, look: &Look, run: &'a Run, session: u64) -> Element<'a, Msg> {
    let session = dawsha_core::ids::SessionId(session);
    let words = format!(
        "{} asks for your permission in its terminal.",
        agent_name(app, &run.planner)
    );
    let show = ui::btn(look, Button::Primary, "Show the terminal")
        .size(ui::Size::Sm)
        .on_press(Msg::FromPane(
            session,
            Box::new(Msg::Dock(crate::app::DockMsg::ShowTerminal)),
        ));
    says(app, look, run, said(look, words), Some(show.into()))
}

/// An answer too long for a button: a full row that shows all of it.
fn long_answer<'a>(look: &Look, text: &str, on_press: Msg) -> Element<'a, Msg> {
    let words = ui::t(look, Role::Label, text.to_owned()).width(Length::Fill);
    let body = container(words).padding([SP2, SP3]).width(Length::Fill);
    ui::wide_button(look, Button::Default, body, on_press)
}

fn ask_card<'a>(
    app: &'a App,
    look: &Look,
    run: &'a Run,
    question: &'a Question,
) -> Element<'a, Msg> {
    let answer = |text: &str, allowed: Option<bool>| {
        send(OrchUiMsg::Answer {
            run: run.id.clone(),
            question: question.id.clone(),
            answer: text.to_owned(),
            allowed,
        })
    };
    let mut card = column![
        ui::tc(look, Role::Secondary, Ink::Needs, "Needs your answer"),
        cut_text(
            look,
            Role::CardTitle,
            Ink::Text,
            &question.text,
            GOAL_SHOWN * 3
        ),
    ]
    .spacing(SP1);
    if !question.why.is_empty() {
        card = card.push(cut_text(
            look,
            Role::Secondary,
            Ink::Text2,
            &question.why,
            GOAL_SHOWN * 2,
        ));
    }
    card = card.push(Space::new().height(SP2));
    if let Some(own) = &app.orch.own {
        let send_own = send(OrchUiMsg::SendOwn {
            run: run.id.clone(),
            question: question.id.clone(),
        });
        let field = ui::field(look, "Your answer", own.clone())
            .id(iced::widget::Id::new(crate::orch::ANSWER_ID))
            .on_input(|text| send(OrchUiMsg::OwnText(text)))
            .on_submit(send_own.clone());
        let go = ui::btn(look, Button::Primary, "Send")
            .on_press_maybe((!own.trim().is_empty()).then_some(send_own));
        let cancel = ui::btn(look, Button::Ghost, "Cancel").on_press(send(OrchUiMsg::Cancel));
        card = card.push(
            row![container(field).width(Length::Fill), go, cancel]
                .spacing(SP2)
                .align_y(Alignment::Center),
        );
    } else {
        let mut buttons = row![].spacing(SP2);
        let long = question
            .options
            .iter()
            .any(|option| option.chars().count() > NAME_SHOWN);
        if long {
            let rows =
                question.options.iter().take(3).map(|option| {
                    long_answer(look, option, answer(option, questions::yes_no(option)))
                });
            card = card
                .push(column(rows).spacing(SP2))
                .push(Space::new().height(SP1));
        }
        let short = question.options.iter().filter(|_| !long).take(3);
        for (at, option) in short.enumerate() {
            let kind = if at == 0 {
                Button::Primary
            } else {
                Button::Default
            };
            let button = ui::btn(look, kind, option.clone())
                .on_press(answer(option, questions::yes_no(option)));
            buttons = buttons.push(button);
        }
        if question.options.is_empty() {
            buttons = buttons
                .push(ui::btn(look, Button::Primary, "Yes").on_press(answer("Yes", Some(true))))
                .push(ui::btn(look, Button::Default, "No").on_press(answer("No", Some(false))));
        }
        buttons = buttons.push(
            ui::btn(look, Button::Default, "Write an answer").on_press(send(OrchUiMsg::Write)),
        );
        card = card.push(buttons.wrap());
    }
    card = card.push(Space::new().height(SP1)).push(ui::check(
        look,
        "Remember it as a project rule",
        app.orch.remember,
        |on| send(OrchUiMsg::Remember(on)),
    ));
    container(ui::orch::block(look, look.needs_soft, card))
        .padding(iced::Padding::ZERO.left(34))
        .into()
}

/// A task whose checks failed after the retry.
fn failed<'a>(app: &App, look: &Look, run: &Run, task: &Task) -> Element<'a, Msg> {
    let mut card = column![row![
        mark(app, look, &task.agent),
        container(cut_text(
            look,
            Role::CardTitle,
            Ink::Text,
            &task.title,
            NAME_SHOWN
        ))
        .width(Length::Fill),
        chip(look, &words::task_badge(run, task)),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center)]
    .spacing(SP2);
    for check in task.checks.iter().filter(|c| !c.passed).take(3) {
        let output = last_lines(&check.output, 4);
        let text = if output.is_empty() {
            format!("{} failed", check.name)
        } else {
            format!("{}: {output}", check.name)
        };
        card = card.push(
            ui::tile(
                look,
                ui::Tile::Well,
                ui::tc(look, Role::Mono, Ink::Text, text),
            )
            .width(Length::Fill),
        );
    }
    let other = if task.agent == run.hard {
        &run.planner
    } else {
        &run.hard
    };
    let give = ui::btn(
        look,
        Button::Primary,
        format!("Give it to {}", agent_name(app, other)),
    )
    .on_press(send(OrchUiMsg::GiveTo {
        run: run.id.clone(),
        task: task.id.clone(),
        agent: other.clone(),
    }));
    let again = ui::btn(look, Button::Default, "Try again").on_press(send(OrchUiMsg::Retry {
        run: run.id.clone(),
        task: task.id.clone(),
    }));
    let open = ui::btn(look, Button::Ghost, "Open the task").on_press(send(OrchUiMsg::ShowTask(
        run.id.clone(),
        Some(task.id.clone()),
    )));
    card = card.push(row![give, again, open].spacing(SP2).wrap());
    container(ui::orch::block(look, look.fill_neutral, card))
        .padding(iced::Padding::ZERO.left(34))
        .into()
}

/// A task whose agent reached a usage limit.
fn limited<'a>(app: &App, look: &Look, run: &Run, task: &Task) -> Element<'a, Msg> {
    let badge = words::task_badge(run, task);
    let until = match task.state {
        TaskState::Limited { until: Some(until) } => format!(" at {}", words::clock(until)),
        _ => String::new(),
    };
    let text = format!(
        "“{}” carries on{until}. The other tasks keep running.",
        words::cut(&task.title, NAME_SHOWN)
    );
    let top = row![
        mark(app, look, &task.agent),
        container(ui::tc(
            look,
            Role::CardTitle,
            Ink::Text,
            format!("{} reached its limit", super::agent_product(&task.agent))
        ))
        .width(Length::Fill),
        chip(look, &badge),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let mut card = column![top, ui::tc(look, Role::Secondary, Ink::Text2, text)].spacing(SP2);
    if task.agent.kind != run.planner.kind {
        card = card.push(
            ui::btn(
                look,
                Button::Default,
                format!("Give it to {}", agent_name(app, &run.planner)),
            )
            .size(ui::Size::Sm)
            .on_press(send(OrchUiMsg::GiveTo {
                run: run.id.clone(),
                task: task.id.clone(),
                agent: run.planner.clone(),
            })),
        );
    }
    container(ui::orch::block(look, look.fill_neutral, card))
        .padding(iced::Padding::ZERO.left(34))
        .into()
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let from = lines.len().saturating_sub(count);
    lines[from..]
        .iter()
        .map(|line| words::cut(line, 120))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Opens one after a confirmation; once it is open, the same place goes to it.
fn pull_request<'a>(app: &App, look: &Look, run: &Run) -> Element<'a, Msg> {
    let (label, press) = match app.orch.prs.get(&run.id) {
        Some(Pr::Opening) => ("Opening a pull request…", None),
        Some(Pr::Open(url)) => (
            "Pull request is open",
            url.clone()
                .map(|url| Msg::Sessions(SessionsMsg::OpenLink(url))),
        ),
        _ => (
            "Open a pull request",
            Some(send(OrchUiMsg::Ask(Confirm::PullRequest {
                run: run.id.clone(),
            }))),
        ),
    };
    ui::btn(look, Button::Default, label)
        .on_press_maybe(press)
        .into()
}

fn pr_problem<'a>(app: &App, look: &Look, run: &Run) -> Option<Element<'a, Msg>> {
    match app.orch.prs.get(&run.id) {
        Some(Pr::Failed(error)) => {
            Some(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()).into())
        }
        _ => None,
    }
}

fn finished<'a>(app: &App, look: &Look, run: &Run) -> Element<'a, Msg> {
    let (done, all) = run.progress();
    let title = format!(
        "{}, {done} of {all} done",
        words::cut(&run.goal, NAME_SHOWN)
    );
    let checks = if run.checks.is_empty() {
        "The work is in one branch.".to_owned()
    } else {
        format!(
            "{} passed after every task. The work is in one branch.",
            run.checks.join(" and ")
        )
    };
    let text = format!("{checks} Nothing is merged until you say so.");
    let top = row![
        ui::icon_ink(look, icons::CIRCLE_CHECK, 20.0, Ink::Accent),
        cut_text(look, Role::CardTitle, Ink::Text, &title, GOAL_SHOWN),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let review = ui::btn(look, Button::Primary, "Review the changes")
        .on_press(send(OrchUiMsg::Review(run.id.clone())));
    let card = column![
        top,
        ui::tc(look, Role::Secondary, Ink::Text2, text),
        row![review, pull_request(app, look, run)]
            .spacing(SP2)
            .wrap(),
        pr_problem(app, look, run)
    ]
    .spacing(SP2);
    container(ui::orch::block(look, look.fill_neutral, card))
        .padding(iced::Padding::ZERO.left(34))
        .into()
}

fn composer<'a>(app: &'a App, look: &Look, run: &'a Run) -> Element<'a, Msg> {
    let open = run.is_open();
    let go = send(OrchUiMsg::Send(run.id.clone()));
    let mut field = ui::field(
        look,
        "Change the plan, add a rule, or ask how it is going",
        app.orch.draft.clone(),
    )
    .id(iced::widget::Id::new(crate::orch::COMPOSER_ID))
    .seamless();
    if open {
        field = field
            .on_input(|text| send(OrchUiMsg::Draft(text)))
            .on_submit(go.clone());
    }
    let model = row![
        mark(app, look, &run.planner),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            agent_name(app, &run.planner)
        )
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let send_button = ui::btn(look, Button::Primary, "Send")
        .size(ui::Size::Sm)
        .on_press_maybe(
            (open && !(app.orch.draft.trim().is_empty() && app.orch.files.is_empty()))
                .then_some(go),
        );
    let attach = ui::icon_btn(
        look,
        icons::PLUS,
        "Attach a file",
        IconSize::Sm,
        false,
        open.then(|| send(OrchUiMsg::Attach)),
    );
    let card = column![
        attached(app, look),
        field,
        row![attach, model, Space::new().width(Length::Fill), send_button]
            .spacing(SP2)
            .align_y(Alignment::Center)
    ]
    .spacing(SP2)
    .push(
        app.orch
            .file_error
            .clone()
            .map(|error| ui::tc(look, Role::Secondary, Ink::Danger, error)),
    );
    ui::orch::composer(look, card)
}

/// The files the next message names, each with its remove button.
fn attached<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    if app.orch.files.is_empty() {
        return None;
    }
    let chips = app.orch.files.iter().map(|path| {
        let name = words::cut(words::leaf(path), 28);
        let remove = ui::icon_btn(
            look,
            icons::CLOSE_SMALL,
            "Remove this file",
            IconSize::Sm,
            false,
            Some(send(OrchUiMsg::Detach(path.clone()))),
        );
        let chip = row![
            ui::icon(icons::FILE, look.p.text3),
            ui::tc(look, Role::Secondary, Ink::Text2, name),
            remove
        ]
        .spacing(SP2)
        .align_y(Alignment::Center);
        ui::tile(look, ui::Tile::Raised, chip).padding(SP1).into()
    });
    Some(row(chips).spacing(SP2).wrap().into())
}
/// What stands where a run would, before there is one.
pub(super) fn before_the_first<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let folder = app
        .settings
        .folder
        .clone()
        .or_else(|| app.settings.project_folders().into_iter().next());
    let back =
        ui::btn(look, Button::Ghost, "Back to the sessions").on_press(send(OrchUiMsg::Leave));
    container(ui::sessions::plain_card(
        look,
        container(first_card(look, folder, Some(back.into())))
            .center(Length::Fill)
            .padding(SP4),
    ))
    .padding(crate::theme::GAP)
    .height(Length::Fill)
    .into()
}

/// The Work tab of a project that has no run.
pub(in crate::view) fn no_run<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let folder = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone());
    container(first_card(look, folder, None))
        .padding(SP4)
        .into()
}

fn first_card<'a>(
    look: &Look,
    folder: Option<String>,
    back: Option<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let start = ui::btn(look, Button::Primary, "Start an Orchestrator")
        .icon(icons::RELAY)
        .on_press_maybe(folder.map(|folder| send(OrchUiMsg::SetupOpen(folder))));
    column![
        ui::tc(look, Role::CardTitle, Ink::Text, "Give a project one goal"),
        ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            "An Orchestrator splits it into tasks, hands them to the right model, checks the results and asks you only when there is no rule."
        ),
        row![Element::from(start)].push(back).spacing(SP2).wrap(),
    ]
    .spacing(SP3)
    .max_width(480.0)
    .into()
}
