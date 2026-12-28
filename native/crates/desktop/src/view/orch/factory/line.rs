//! The Running tab: one run as a line of steps, each task a card in the column it stands in.

use super::{held, nothing, room, run_pills, send};
use crate::app::factory::FactoryMsg;
use crate::app::{App, Msg};
use crate::orch::line::{self, Mood, Station, Target};
use crate::orch::words::{self, NAME_SHOWN};
use crate::orch::{Confirm, OrchUiMsg, Pr};
use crate::ui::tokens::{ICON_MD, SP1, SP2, SP3, SP5, SP6};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use crate::view::orch::{cut_text, mark, send as orch};
use dawsha_orchestrator::factory::Role as Part;
use dawsha_orchestrator::{Run, RunState, Task, TaskState, When};
use iced::widget::{column, container, row, Column, Row};
use iced::{Alignment, Element, Length, Padding};

/// The gap between two columns, and the narrowest a column stands before the line scrolls sideways.
const GAP: f32 = 8.0;
const NARROW: f32 = 168.0;
const COLUMN: f32 = 184.0;
/// A picture on a card.
const SHOT: f32 = 92.0;
/// The most cards one column draws.
const CARDS: usize = 40;

pub(super) fn tab<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let runs = app.factory_runs();
    let Some(run) = app.factory_run() else {
        return nothing(
            look,
            icons::NAV_ORCHESTRATOR,
            "Nothing is running",
            "Start with a goal, or tick what you want done in the inbox.",
        );
    };
    let now = crate::services::now_millis();
    column![head(app, look, run, now)]
        .push(run_pills(app, look, &runs, &run.id))
        .push(crate::view::limit_switch::banner(app, look, run, room(app)))
        .push(belt(app, look, run, now))
        .push(back(look, run))
        .height(Length::Fill)
        .into()
}

/// Where the run stands, after its project and its count of tasks.
fn stands(run: &Run, now: i64) -> String {
    match run.state {
        RunState::Planning => "writing the plan".to_owned(),
        RunState::NeedsApproval => "the plan waits for your yes".to_owned(),
        RunState::Scheduled => "starts tonight at 23:00".to_owned(),
        RunState::Paused => "paused".to_owned(),
        RunState::Stopped => "ended by you".to_owned(),
        RunState::Done => match run.ended {
            Some(ended) => format!("done at {}", words::clock(ended)),
            None => "done".to_owned(),
        },
        RunState::Working => match run.started {
            Some(started) => format!("started {} ago", words::span(now - started)),
            None => "working".to_owned(),
        },
    }
}

fn head<'a>(app: &App, look: &Look, run: &Run, now: i64) -> Element<'a, Msg> {
    let count = match line::planned(run) {
        0 => String::new(),
        1 => "1 task, ".to_owned(),
        count => format!("{count} tasks, "),
    };
    let sub = format!(
        "{}, {count}{}",
        crate::cli::project_name(app, &run.project),
        stands(run, now)
    );
    let names = column![
        cut_text(
            look,
            Role::DialogTitle,
            Ink::Text,
            &run.goal,
            NAME_SHOWN * 2
        ),
        ui::tc(look, Role::Body, Ink::Text3, sub).width(Length::Fill),
    ]
    .width(Length::Fill);
    let mut head = row![names].spacing(SP2).align_y(Alignment::Center);
    // Before the plan is agreed to there is nothing to see there, and the last column asks for the yes.
    let agreed = !matches!(run.state, RunState::Planning | RunState::NeedsApproval);
    if agreed && line::uses_break(run) {
        head = head.push(
            ui::btn(look, Kind::Default, "See Break it").on_press(send(FactoryMsg::Broke(true))),
        );
    }
    let id = run.id.clone();
    let button = match run.state {
        RunState::NeedsApproval => None,
        RunState::Working => {
            Some(ui::btn(look, Kind::Default, "Pause").on_press(orch(OrchUiMsg::Pause(id))))
        }
        RunState::Paused => {
            Some(ui::btn(look, Kind::Default, "Carry on").on_press(orch(OrchUiMsg::Resume(id))))
        }
        RunState::Done | RunState::Stopped => Some(
            ui::btn(look, Kind::Ghost, "Remove")
                .on_press(orch(OrchUiMsg::Ask(Confirm::Dismiss { run: id }))),
        ),
        _ => {
            Some(ui::btn(look, Kind::Default, "Open the plan").on_press(orch(OrchUiMsg::Open(id))))
        }
    };
    if let Some(button) = button {
        head = head.push(button);
    }
    container(head)
        .padding(Padding {
            top: SP1,
            right: SP6,
            bottom: 0.0,
            left: SP6,
        })
        .into()
}

fn belt<'a>(app: &'a App, look: &Look, run: &'a Run, now: i64) -> Element<'a, Msg> {
    let stations = line::stations(run);
    let count = stations.len() as f32;
    let each = (room(app) - 2.0 * SP6 - GAP * (count - 1.0)) / count;
    let narrow = each < NARROW;
    let mut belt = Row::new().spacing(GAP).height(Length::Fill);
    for station in stations {
        let column = ui::factory::station(
            look,
            station == Station::You,
            column![
                station_head(look, run, station),
                ui::scroll(look, slot(app, look, run, station, now)),
            ]
            .spacing(SP3),
        );
        belt = belt.push(if narrow {
            container(column).width(Length::Fixed(COLUMN))
        } else {
            container(column).width(Length::FillPortion(1))
        });
    }
    let pad = Padding {
        top: SP5,
        right: SP6,
        bottom: SP3,
        left: SP6,
    };
    if narrow {
        container(ui::sessions::sideways(look, belt))
            .padding(pad)
            .height(Length::Fill)
            .into()
    } else {
        container(belt).padding(pad).height(Length::Fill).into()
    }
}

fn station_name(station: Station) -> &'static str {
    match station {
        Station::Plan => "Plan",
        Station::Build => "Build",
        Station::Checks => "Checks",
        Station::TryIt => "Try it",
        Station::BreakIt => "Break it",
        Station::You => "You",
    }
}

fn station_head<'a>(look: &Look, run: &Run, station: Station) -> Element<'a, Msg> {
    let colour =
        ui::factory::dot_colour(look, line::reached(run, station), station == Station::You);
    column![
        row![
            ui::factory::dot(colour),
            ui::line(look, Role::SectionTitle, Ink::Text, station_name(station)),
        ]
        .spacing(SP2)
        .align_y(Alignment::Center),
        ui::tc(look, Role::Secondary, Ink::Text3, line::about(run, station)).width(Length::Fill),
    ]
    .into()
}

fn slot<'a>(
    app: &'a App,
    look: &Look,
    run: &'a Run,
    station: Station,
    now: i64,
) -> Element<'a, Msg> {
    let mut slot = Column::new().spacing(SP2).width(Length::Fill);
    if station == Station::Plan {
        slot = slot.push(plan_card(look, run));
    }
    if station == Station::You {
        slot = slot.push(yours(app, look, run));
    }
    let tasks = line::tasks_at(run, station);
    let more = tasks.len().saturating_sub(CARDS);
    for task in tasks.into_iter().take(CARDS) {
        slot = slot.push(ticket(app, look, run, task, station, now));
    }
    if more > 0 {
        slot = slot.push(quiet(look, format!("And {more} more")));
    }
    slot.into()
}

fn quiet<'a>(look: &Look, words: String) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Secondary, Ink::Text3, words).width(Length::Fill))
        .padding(Padding::from([SP1, 0.0]))
        .into()
}

fn plan_card<'a>(look: &Look, run: &Run) -> Element<'a, Msg> {
    let (count, note) = line::plan_card(run);
    let face = column![
        ui::tc(look, Role::Label, Ink::Text, count).width(Length::Fill),
        ui::tc(look, Role::Secondary, Ink::Text3, note).width(Length::Fill),
    ]
    .spacing(6);
    ui::factory::ticket(look, face, Some(orch(OrchUiMsg::Open(run.id.clone()))))
}

fn ticket<'a>(
    app: &App,
    look: &Look,
    run: &Run,
    task: &Task,
    station: Station,
    now: i64,
) -> Element<'a, Msg> {
    let card = line::card(run, task, now);
    let ink = match card.mood {
        Mood::Quiet => Ink::Text3,
        Mood::Asks => Ink::Needs,
        Mood::Failed => Ink::Danger,
    };
    let title = ui::tc(look, Role::Label, Ink::Text, words::cut(&task.title, 80));
    let mut face = column![
        row![mark(app, look, &task.agent), title.width(Length::Fill)]
            .spacing(SP2)
            .align_y(Alignment::Start)
    ]
    .spacing(6);
    let shot = task.shots.last().filter(|_| station == Station::TryIt);
    if let Some(shot) = shot {
        let picture = held(app, &run.id, &shot.picture);
        face = face.push(ui::factory::picture(look, picture, SHOT, None));
    }
    let note = match task.state {
        TaskState::Limited { .. } => format!(
            "{} is at its limit",
            crate::app::limit_switch::short_of(&task.agent)
        ),
        _ => card.note,
    };
    face = face.push(
        row![
            ui::tc(look, Role::Secondary, ink, note).width(Length::Fill),
            ui::line(look, Role::Secondary, Ink::Text3, card.time),
        ]
        .spacing(SP2),
    );
    let open = orch(OrchUiMsg::OpenTask(run.id.clone(), task.id.clone()));
    if !card.again {
        return ui::factory::ticket(look, face, Some(open));
    }
    let again = orch(OrchUiMsg::Retry {
        run: run.id.clone(),
        task: task.id.clone(),
    });
    let small = |kind, name: &'static str| ui::btn(look, kind, name).size(ui::Size::Sm);
    face = face.push(
        row![
            small(Kind::Default, "Try again").on_press_maybe(run.is_open().then_some(again)),
            small(Kind::Ghost, "Open").on_press(open),
        ]
        .spacing(SP1)
        .wrap(),
    );
    ui::factory::ticket(look, face, None)
}

/// The last column: what waits for the person, and at the end the review and the pull request.
fn yours<'a>(app: &App, look: &Look, run: &Run) -> Element<'a, Msg> {
    let open = orch(OrchUiMsg::Open(run.id.clone()));
    let mut parts = Column::new().spacing(SP2).width(Length::Fill);
    if let Some(question) = run.asks_person().filter(|_| run.is_open()) {
        let face = column![
            ui::tc(look, Role::Label, Ink::Needs, "Asks you").width(Length::Fill),
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                words::cut(&question.text, words::GOAL_SHOWN)
            )
            .width(Length::Fill),
        ]
        .spacing(6);
        parts = parts.push(ui::factory::ticket(look, face, Some(open.clone())));
    }
    let weeding = run
        .tasks
        .iter()
        .any(|task| task.role == Part::Weed && task.state == TaskState::Working);
    match run.state {
        RunState::NeedsApproval => {
            parts = parts
                .push(quiet(look, "Nothing starts before you agree.".to_owned()))
                .push(
                    ui::btn(look, Kind::Primary, "See the plan")
                        .fill()
                        .on_press(open),
                );
        }
        RunState::Done => parts = parts.push(finished(app, look, run)),
        RunState::Stopped => {
            parts = parts.push(quiet(
                look,
                "You ended it. The branches and worktrees stay.".to_owned(),
            ));
        }
        _ if weeding => parts = parts.push(quiet(look, "Weeding while it is quiet.".to_owned())),
        _ if line::uses_break(run) => {
            let waits = "The pull request waits here once nobody can break it.";
            parts = parts.push(quiet(look, waits.to_owned()));
        }
        _ => {
            let waits = "The pull request waits here once every task is done.";
            parts = parts.push(quiet(look, waits.to_owned()));
        }
    }
    parts.into()
}

fn finished<'a>(app: &App, look: &Look, run: &Run) -> Element<'a, Msg> {
    let review = ui::btn(look, Kind::Primary, "Review the changes")
        .fill()
        .on_press(orch(OrchUiMsg::Review(run.id.clone())));
    let (label, press) = match app.orch.prs.get(&run.id) {
        Some(Pr::Opening) => ("Opening…", None),
        Some(Pr::Open(url)) => (
            "Pull request is open",
            url.clone()
                .map(|url| Msg::Sessions(crate::app::sessions::SessionsMsg::OpenLink(url))),
        ),
        _ => (
            "Open a pull request",
            Some(orch(OrchUiMsg::Ask(Confirm::PullRequest {
                run: run.id.clone(),
            }))),
        ),
    };
    let request = ui::btn(look, Kind::Default, label)
        .fill()
        .on_press_maybe(press);
    let mut parts = column![review, request].spacing(SP2).width(Length::Fill);
    if let Some(Pr::Failed(why)) = app.orch.prs.get(&run.id) {
        parts =
            parts.push(ui::tc(look, Role::Secondary, Ink::Danger, why.clone()).width(Length::Fill));
    }
    if run.when == When::Tonight {
        let night = send(FactoryMsg::Tab(crate::app::factory::Tab::Night));
        parts = parts.push(
            ui::btn(look, Kind::Ghost, "Last night")
                .fill()
                .on_press(night),
        );
    }
    parts
        .push(quiet(
            look,
            "Nothing is merged until you say so.".to_owned(),
        ))
        .into()
}

/// The line at the foot: the latest round that went back a step.
fn back<'a>(look: &Look, run: &Run) -> Option<Element<'a, Msg>> {
    let back = line::went_back(run)?;
    let show = match back.target {
        Target::Task(task) => orch(OrchUiMsg::OpenTask(run.id.clone(), task)),
        Target::Findings => send(FactoryMsg::Broke(true)),
    };
    let face = row![
        ui::icon_ink(look, icons::TURN_BACK, ICON_MD, Ink::Needs),
        ui::factory::said(look, back.name, back.words),
        ui::btn(look, Kind::Ghost, "Show").on_press(show),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    Some(
        container(ui::factory::strip(look, face))
            .padding(Padding {
                top: 0.0,
                right: SP6,
                bottom: ui::tokens::SP4,
                left: SP6,
            })
            .into(),
    )
}
