//! The morning report: what was done, what waits for the person and who worked in the night.

use super::{agent_name, block, cut_text, mark, send};
use crate::app::{App, Msg};
use crate::orch::words::{self, GOAL_SHOWN, MAX_LISTED, NAME_SHOWN};
use crate::orch::{night, OrchUiMsg};
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP7};
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use dawsha_orchestrator::{Agent, Question, Run, TaskState};
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Alignment, Color, Element, Length};

const COLUMN: f32 = 860.0;
const BAR: f32 = 22.0;

pub(super) fn page<'a>(app: &'a App, look: &Look, run: &'a Run) -> Element<'a, Msg> {
    let mut report = column![heading(look, run)].spacing(SP2);
    if let Some(question) = run.asks_person().filter(|_| run.is_open()) {
        report = report.push(waiting(look, run, question));
    }
    let hours = night::hours(run);
    if !hours.is_empty() {
        report = report
            .push(Space::new().height(SP3))
            .push(ui::tc(look, Role::CardTitle, Ink::Text, "The night"))
            .push(timeline(app, look, run, &hours));
    }
    report = report
        .push(Space::new().height(SP3))
        .push(ui::tc(look, Role::CardTitle, Ink::Text, "What was done"))
        .push(done(app, look, run));
    let buttons = row![
        ui::btn(look, Kind::Primary, "Review the changes")
            .on_press(send(OrchUiMsg::Review(run.id.clone()))),
        ui::btn(look, Kind::Default, "Open the Orchestrator")
            .on_press(send(OrchUiMsg::Open(run.id.clone()))),
    ]
    .spacing(SP2)
    .wrap();
    report = report.push(Space::new().height(SP2)).push(buttons);
    let report = container(container(report).max_width(COLUMN))
        .center_x(Length::Fill)
        .padding([SP7, SP4]);
    container(ui::sessions::plain_card(look, ui::scroll(look, report)))
        .padding(crate::theme::GAP)
        .height(Length::Fill)
        .into()
}

fn number(count: usize) -> String {
    [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ]
    .get(count)
    .map_or_else(|| count.to_string(), |word| (*word).to_owned())
}

/// "Good morning. Five of six tasks are done."
pub(super) fn title(run: &Run) -> String {
    let (done, all) = run.progress();
    let mut first = number(done);
    if let Some(initial) = first.get_mut(0..1) {
        initial.make_ascii_uppercase();
    }
    let verb = if done == 1 { "is" } else { "are" };
    format!(
        "Good morning. {first} of {} tasks {verb} done.",
        number(all)
    )
}

fn heading<'a>(look: &Look, run: &Run) -> Element<'a, Msg> {
    let from = run.worked.iter().map(|w| w.from).min().or(run.started);
    let to = run.worked.iter().map(|w| w.to).max().or(run.ended);
    let mut line = crate::recent::label(&run.project);
    if let (Some(from), Some(to)) = (from, to) {
        line.push_str(&format!(", {} to {}", words::clock(from), words::clock(to)));
    }
    line.push_str(". Nothing is merged.");
    column![
        ui::tc(look, Role::SectionTitle, Ink::Text, title(run)),
        cut_text(look, Role::Body, Ink::Text2, &line, GOAL_SHOWN),
    ]
    .spacing(SP2)
    .into()
}

fn waiting<'a>(look: &Look, run: &Run, question: &Question) -> Element<'a, Msg> {
    let answer = |text: &str| {
        send(OrchUiMsg::Answer {
            run: run.id.clone(),
            question: question.id.clone(),
            answer: text.to_owned(),
            allowed: None,
        })
    };
    let words = column![
        ui::tc(
            look,
            Role::Secondary,
            Ink::Needs,
            format!("Waiting for you since {}", words::clock(question.asked))
        ),
        cut_text(
            look,
            Role::CardTitle,
            Ink::Text,
            &question.text,
            GOAL_SHOWN * 2
        ),
    ]
    .spacing(SP1)
    .width(Length::Fill);
    let mut buttons = row![].spacing(SP2);
    for (at, option) in question.options.iter().take(3).enumerate() {
        let kind = if at == 0 {
            Kind::Primary
        } else {
            Kind::Default
        };
        buttons =
            buttons.push(ui::btn(look, kind, words::cut(option, 32)).on_press(answer(option)));
    }
    if question.options.is_empty() {
        buttons = buttons.push(
            ui::btn(look, Kind::Primary, "Answer").on_press(send(OrchUiMsg::Open(run.id.clone()))),
        );
    }
    block(
        look,
        look.needs_soft,
        row![words, buttons.wrap()]
            .spacing(SP3)
            .align_y(Alignment::Center),
    )
}

fn colour(app: &App, look: &Look, agent: &str) -> Color {
    use dawsha_usage::agent::Agent as Charted;
    let charted = match agent {
        "codex" => Charted::Codex,
        "agy" => Charted::Agy,
        "local" => return look.p.working,
        _ => Charted::Claude,
    };
    crate::ui::agent_color(look, app.settings.theme, charted)
}

fn timeline<'a>(app: &App, look: &Look, run: &Run, hours: &[night::Hour]) -> Element<'a, Msg> {
    let empty = look.fill_neutral;
    let mut bars = Row::new().spacing(SP1);
    for hour in hours {
        let mut bar = Row::new().height(Length::Fixed(BAR));
        let mut used = 0.0;
        for share in &hour.shares {
            used += share.part;
            bar = bar.push(segment(colour(app, look, &share.agent), share.part));
        }
        if used < 0.999 {
            bar = bar.push(segment(empty, 1.0 - used));
        }
        bars = bars.push(
            column![
                container(bar).clip(true),
                ui::tc(look, Role::Caption, Ink::Text3, words::clock(hour.starts)),
            ]
            .spacing(SP1)
            .width(Length::Fill),
        );
    }
    let mut legend = Row::new().spacing(SP3);
    for agent in night::agents(run) {
        let name = agent_name(
            app,
            &[&run.planner, &run.small, &run.hard]
                .into_iter()
                .find(|a| a.kind == agent)
                .cloned()
                .unwrap_or(Agent {
                    kind: agent.clone(),
                    model: None,
                }),
        );
        legend = legend.push(
            ui::chip::<Msg>(look, Tone::Muted, name)
                .size(ui::ChipSize::Sm)
                .dot_of(colour(app, look, &agent)),
        );
    }
    column![bars, legend.wrap()].spacing(SP2).into()
}

fn segment<'a>(colour: Color, part: f32) -> Element<'a, Msg> {
    let weight = (part * 100.0).round().clamp(1.0, 100.0) as u16;
    container(Space::new())
        .width(Length::FillPortion(weight))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(colour.into()),
            border: iced::border::rounded(3.0),
            ..container::Style::default()
        })
        .into()
}

fn done<'a>(app: &App, look: &Look, run: &Run) -> Element<'a, Msg> {
    let mut list = Column::new();
    let finished = run
        .tasks
        .iter()
        .filter(|t| matches!(t.state, TaskState::Done | TaskState::Failed))
        .take(MAX_LISTED);
    for task in finished {
        let decided = run
            .decisions
            .iter()
            .find(|d| d.task.as_deref() == Some(task.id.as_str()));
        let note = match decided {
            Some(decision) => format!("Decided alone: {}", decision.text),
            None => task.summary.clone().unwrap_or_default(),
        };
        let words_of = column![
            cut_text(look, Role::Body, Ink::Text, &task.title, NAME_SHOWN),
            cut_text(look, Role::Secondary, Ink::Text2, &note, GOAL_SHOWN),
        ]
        .spacing(2)
        .width(Length::Fill);
        let mut line = row![mark(app, look, &task.agent), words_of]
            .spacing(SP3)
            .align_y(Alignment::Center)
            .padding([SP3, 0.0]);
        if decided.is_some() && run.is_open() {
            line = line.push(
                ui::btn(look, Kind::Ghost, "Change")
                    .size(ui::Size::Sm)
                    .on_press(send(OrchUiMsg::Change(
                        run.id.clone(),
                        words::cut(&task.title, NAME_SHOWN),
                    ))),
            );
        }
        line = line.push(super::chip(look, &words::task_badge(run, task)));
        list = list.push(ui::seam(look)).push(line);
    }
    if run.decisions.iter().any(|d| d.task.is_none()) {
        for decision in run.decisions.iter().filter(|d| d.task.is_none()).take(12) {
            list = list.push(ui::seam(look)).push(
                container(cut_text(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    &format!("Decided alone: {}", decision.text),
                    GOAL_SHOWN * 2,
                ))
                .padding([SP3, 0.0]),
            );
        }
    }
    list.into()
}
