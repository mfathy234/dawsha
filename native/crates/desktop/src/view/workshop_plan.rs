//! The panel beside the Workshop while a run has a planning room: the plan to agree to, the question a task asks and
//! the result. Its buttons send what the Orchestrator's own page sends, so the same checks and questions follow.

use crate::app::workshop::WorkshopMsg;
use crate::app::{App, Msg};
use crate::orch::words::{self, GOAL_SHOWN, NAME_SHOWN};
use crate::orch::OrchUiMsg;
use crate::ui::tokens::{SP1, SP2, SP3};
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::workshop::planning::{Board, Column, BOARDS};
use dawsha_orchestrator::{plan as plans, questions, Question, Run, RunState, MAX_AT_ONCE};
use iced::widget::{column, container, row, Column as Rows, Row};
use iced::{Element, Length};

/// How wide the panel is.
const PANEL: f32 = 320.0;
/// The most of a project's name on the switch between two runs.
const SWITCH: f32 = 84.0;

fn send(message: OrchUiMsg) -> Msg {
    Msg::OrchUi(message)
}

fn button<'a>(look: &Look, kind: Kind, words: impl Into<String>, on: Msg) -> Element<'a, Msg> {
    ui::btn(look, kind, words)
        .size(ui::Size::Md)
        .on_press(on)
        .into()
}

/// A title, what it means, and what can be pressed.
fn part<'a>(
    look: &Look,
    title: String,
    asks: bool,
    text: String,
    buttons: Vec<Element<'a, Msg>>,
) -> Rows<'a, Msg> {
    let ink = if asks { Ink::Needs } else { Ink::Text };
    let mut part = column![
        ui::tc(look, Role::CardTitle, ink, title).width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text2, text).width(Length::Fill),
    ]
    .spacing(SP1);
    if !buttons.is_empty() {
        part = part
            .push(iced::widget::Space::new().height(SP1))
            .push(Row::with_children(buttons).spacing(SP2).wrap());
    }
    part
}

fn tasks(count: usize) -> &'static str {
    if count == 1 {
        "task"
    } else {
        "tasks"
    }
}

fn open<'a>(look: &Look, run: &Run) -> Element<'a, Msg> {
    let open = send(OrchUiMsg::Open(run.id.clone()));
    button(look, Kind::Ghost, "Open the run", open)
}

/// The question that waits for the person, with its answers. Only the person's press answers it.
fn asked<'a>(app: &App, look: &Look, run: &Run, question: &Question) -> Element<'a, Msg> {
    let answer = |text: &str, allowed: Option<bool>| {
        send(OrchUiMsg::Answer {
            run: run.id.clone(),
            question: question.id.clone(),
            answer: text.to_owned(),
            allowed,
        })
    };
    let asker = question.task.as_deref().and_then(|id| run.task(id));
    let title = match asker {
        Some(task) => format!("{} has a question", words::cut(&task.title, NAME_SHOWN)),
        None => "The Orchestrator has a question".to_owned(),
    };
    let mut text = words::cut(&question.text, GOAL_SHOWN * 2);
    if !question.why.is_empty() {
        text = format!("{text}\n{}", words::cut(&question.why, GOAL_SHOWN));
    }
    let mut buttons = Vec::new();
    for (at, option) in question.options.iter().take(3).enumerate() {
        let kind = if at == 0 {
            Kind::Primary
        } else {
            Kind::Default
        };
        let short = words::cut(option, NAME_SHOWN);
        let on = answer(option, questions::yes_no(option));
        buttons.push(button(look, kind, short, on));
    }
    if question.options.is_empty() {
        buttons.push(button(
            look,
            Kind::Primary,
            "Yes",
            answer("Yes", Some(true)),
        ));
        buttons.push(button(look, Kind::Default, "No", answer("No", Some(false))));
    }
    buttons.push(open(look, run));
    let remember = ui::check(
        look,
        "Remember it as a project rule",
        app.orch.remember,
        |on| send(OrchUiMsg::Remember(on)),
    );
    part(look, title, true, text, buttons).push(remember).into()
}

/// What the run is at, in the words of the board.
fn state<'a>(look: &Look, run: &Run) -> Element<'a, Msg> {
    let (done, all) = run.progress();
    let count = run.tasks.len();
    let (title, text, buttons) = match run.state {
        RunState::Planning => (
            "Writing the plan",
            "The cards come onto the board when the plan is ready.".to_owned(),
            vec![open(look, run)],
        ),
        RunState::NeedsApproval => {
            let agree = OrchUiMsg::Approve(run.id.clone(), plans::revision(run));
            let agree: Element<'a, Msg> = ui::btn(look, Kind::Primary, "Agree and start")
                .size(ui::Size::Md)
                .on_press_maybe((count > 0).then(|| send(agree)))
                .into();
            let change = send(OrchUiMsg::Open(run.id.clone()));
            (
                "The plan waits for you",
                format!(
                    "{count} {}, at most {MAX_AT_ONCE} at a time. Nothing starts before you agree.",
                    tasks(count)
                ),
                vec![
                    agree,
                    button(look, Kind::Default, "Change the plan", change),
                ],
            )
        }
        RunState::Scheduled => (
            "Planned for later",
            "The cards wait on the board until the run starts.".to_owned(),
            vec![open(look, run)],
        ),
        RunState::Working => (
            "Working on it",
            format!(
                "{done} of {all} done. Each agent takes a card, works on it in its own room, and brings the card back."
            ),
            vec![open(look, run)],
        ),
        RunState::Paused => {
            let resume = send(OrchUiMsg::Resume(run.id.clone()));
            (
                "Paused",
                format!("{done} of {all} done. Nothing new starts while the run is paused."),
                vec![
                    button(look, Kind::Primary, "Resume", resume),
                    open(look, run),
                ],
            )
        }
        RunState::Done => {
            let review = send(OrchUiMsg::Review(run.id.clone()));
            (
                "Everything is done",
                format!(
                    "{done} of {all} {} passed their checks. Nothing is merged until you say so.",
                    tasks(all)
                ),
                vec![button(look, Kind::Primary, "Review the changes", review)],
            )
        }
        RunState::Stopped => (
            "This run was ended",
            "Its branches and worktrees stay.".to_owned(),
            Vec::new(),
        ),
    };
    part(look, title.to_owned(), false, text, buttons).into()
}

/// "2 waiting, 1 working, 1 checking, 2 done".
fn counts<'a>(look: &Look, board: &Board) -> Element<'a, Msg> {
    let of = |column: Column| {
        let count = board.cards.iter().filter(|card| card.column == column);
        format!("{} {}", count.count(), column.name().to_lowercase())
    };
    let all = Column::ALL.map(of).join(", ");
    ui::tc(look, Role::Secondary, Ink::Text3, all)
        .width(Length::Fill)
        .into()
}

/// The two places to stand in the room. Not while everybody is called into the office.
fn stand<'a>(app: &App, look: &Look, board: &Board) -> Element<'a, Msg> {
    let free = app.workshop.review.is_none();
    let go = |words: &'static str, close: bool| {
        let stand = Msg::Workshop(WorkshopMsg::Stand(board.key, close));
        ui::btn(look, Kind::Default, words)
            .size(ui::Size::Md)
            .on_press_maybe(free.then_some(stand))
    };
    column![
        ui::tc(look, Role::Secondary, Ink::Text2, "Stand"),
        row![go("In the room", false), go("At the board", true)]
            .spacing(SP2)
            .wrap(),
    ]
    .spacing(SP1)
    .into()
}

/// The switch between the runs that have a room.
fn switch<'a>(look: &Look, boards: &[Board], chosen: u64) -> Element<'a, Msg> {
    let items = boards.iter().map(|board| {
        let name = ui::fit_width(&board.name, SWITCH, Role::Label, None);
        let choose = Msg::Workshop(WorkshopMsg::Plan(board.key));
        ui::segment(name, board.key == chosen, choose)
    });
    ui::segmented(look, ui::SegStyle::Quiet, true, items.collect())
}

/// The panel of the run whose room the person chose, or of the first one. None while no run has a room.
pub(super) fn panel<'a>(
    app: &'a App,
    look: &Look,
    boards: &[Board],
    more: usize,
) -> Option<Element<'a, Msg>> {
    let picked = app.workshop.plan;
    let board = boards
        .iter()
        .find(|board| Some(board.key) == picked)
        .or(boards.first())?;
    let run = app.orch_run(&board.run)?;
    let mut body = Rows::new().spacing(SP3).width(Length::Fill);
    if boards.len() > 1 {
        body = body.push(switch(look, boards, board.key));
    }
    body = body.push(match run.asks_person().filter(|_| run.is_open()) {
        Some(question) => asked(app, look, run, question),
        None => state(look, run),
    });
    body = body
        .push(counts(look, board))
        .push(ui::seam(look))
        .push(stand(app, look, board));
    let mut notes = vec![
        "Agents never agree to a plan, never answer their own question, and never merge."
            .to_owned(),
    ];
    if more > 0 {
        let runs = if more == 1 { "run waits" } else { "runs wait" };
        notes.push(format!(
            "{BOARDS} runs have a room. {more} more {runs} for one to end."
        ));
    }
    for note in notes {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Text3, note).width(Length::Fill));
    }
    let title = format!("Plan: {}", words::cut(&board.name, 28));
    let card = ui::card_headed(look, title, Vec::new(), body).width(Length::Fixed(PANEL));
    Some(container(card).into())
}
