//! Work's Scheduled view: the scheduled runs, then the prompt queue of one project.

use super::scheduled_queue::queue_card;
use crate::app::automation::{pane_of, AutomationMsg as Am};
use crate::app::{App, Msg};
use crate::automation::saved::{Agent, Schedule};
use crate::automation::schedules::{agent_label, describe, next_time, when_text};
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role, Size};
use chrono::Local;
use iced::widget::{column, container, row};
use iced::{alignment::Vertical, Element, Length, Padding};

pub(super) fn act(message: Am) -> Msg {
    Msg::Automation(message)
}

/// The whole Scheduled view.
pub(super) fn scheduled_body<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let mut content = column![].spacing(SP4);
    let unread = app.settings.automation.unread();
    if unread > 0 {
        let what = if unread == 1 {
            "1 saved entry".to_string()
        } else {
            format!("{unread} saved entries")
        };
        content = content.push(ui::callout(
            look,
            ui::Severity::Warning,
            format!("{what} could not be read and is left in settings.json."),
            None,
        ));
    }
    content = content.push(scheduled_card(app, look));
    content = content.push(queue_card(app, look));
    content.into()
}

pub(super) fn small<'a>(
    look: &Look,
    kind: Kind,
    label: &str,
    on_press: Option<Am>,
) -> Element<'a, Msg> {
    ui::btn(look, kind, label)
        .size(Size::Sm)
        .on_press_maybe(on_press.map(act))
        .into()
}

pub(super) fn one_line<'a>(look: &Look, role: Role, ink: Ink, text: String) -> Element<'a, Msg> {
    ui::fit_line(look, role, ink, text)
}

pub(super) fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn project_name(app: &App, id: &str) -> String {
    app.settings
        .sidebar
        .projects
        .iter()
        .find(|p| p.id == id)
        .map_or_else(|| "Missing project".to_string(), |p| p.name.clone())
}

pub(super) fn padded<'a>(content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content)
        .padding(Padding::from([SP3, SP4]))
        .width(Length::Fill)
        .into()
}

pub(super) fn note<'a>(look: &Look, text: &'static str) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Secondary, Ink::Text3, text))
        .padding(Padding {
            top: SP2,
            left: SP4,
            right: SP4,
            bottom: 0.0,
        })
        .into()
}

pub(super) fn list<'a>(look: &Look, rows: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let mut out = column![];
    for item in rows {
        out = out.push(ui::seam(look)).push(item);
    }
    out.push(ui::seam(look)).into()
}

pub(super) fn open_pane<'a>(
    app: &App,
    look: &Look,
    key: Option<&String>,
) -> Option<Element<'a, Msg>> {
    let key = key.filter(|key| pane_of(app, key).is_some())?;
    Some(small(
        look,
        Kind::Ghost,
        "Open pane",
        Some(Am::OpenPane(key.clone())),
    ))
}

/// Under this page width a scheduled run takes its actions to a second line.
const ROW_NARROWEST: f32 = 640.0;

fn schedule_row<'a>(app: &App, look: &Look, s: &Schedule) -> Element<'a, Msg> {
    let clock = crate::home_clock::pattern();
    let id = s.id.clone();
    let toggle_id = id.clone();
    let narrow = app.grid_area().w < ROW_NARROWEST;
    let title = one_line(look, Role::CardTitle, Ink::Text, s.name.clone());
    let owner = one_line(
        look,
        Role::Secondary,
        Ink::Text3,
        format!(
            "{} · {}",
            project_name(app, &s.project),
            agent_label(s.agent)
        ),
    );
    let toggle = ui::toggle(look, s.enabled, move |on| {
        act(Am::Toggle(toggle_id.clone(), on))
    });
    let mut actions = row![].spacing(SP2).align_y(Vertical::Center);
    if let Some(open) = open_pane(app, look, s.runs.first().and_then(|r| r.pane.as_ref())) {
        actions = actions.push(open);
    }
    let idle = !app.automation.starting(&s.id);
    actions = actions
        .push(small(
            look,
            Kind::Ghost,
            "Run now",
            idle.then(|| Am::RunNow(id.clone())),
        ))
        .push(small(look, Kind::Ghost, "Edit", Some(Am::Edit(id.clone()))))
        .push(small(look, Kind::Ghost, "Delete", Some(Am::AskDelete(id))));
    // In a narrow page the name keeps the first line and the actions take one of their own.
    let head: Element<'a, Msg> = if narrow {
        column![
            row![container(title).width(Length::Fill), toggle]
                .spacing(SP2)
                .align_y(Vertical::Center),
            row![container(owner).width(Length::Fill), actions]
                .spacing(SP2)
                .align_y(Vertical::Center),
        ]
        .spacing(SP1)
        .into()
    } else {
        row![
            container(title).width(Length::FillPortion(3)),
            container(owner).width(Length::FillPortion(2)),
            actions,
            toggle,
        ]
        .spacing(SP2)
        .height(Length::Fixed(H_MD))
        .align_y(Vertical::Center)
        .into()
    };
    let next = if s.enabled {
        next_time(s, chrono::Utc::now().timestamp_millis(), &Local)
            .map_or_else(|| "none".to_string(), |at| when_text(at, &Local, clock))
    } else {
        "off".to_string()
    };
    let place = if s.worktree {
        "new worktree"
    } else {
        "in the project folder"
    };
    let when = format!(
        "{} · {place} · Next run: {next}",
        describe(s, &Local, clock)
    );
    let (ink, last) = match s.runs.first() {
        None => (Ink::Text3, "Last run: none yet".to_string()),
        Some(run) => {
            let at = when_text(run.at, &Local, clock);
            if run.failed {
                let why = run.error.as_deref().unwrap_or_default();
                (
                    Ink::Danger,
                    format!("Last run: {at}, failed, {}", flat(why)),
                )
            } else {
                (Ink::Text3, format!("Last run: {at}, started"))
            }
        }
    };
    padded(
        column![
            head,
            (flat(&s.prompt) != s.name).then(|| one_line(
                look,
                Role::Secondary,
                Ink::Text2,
                flat(&s.prompt)
            )),
            one_line(look, Role::Secondary, Ink::Text3, when),
            one_line(look, Role::Secondary, ink, last),
        ]
        .spacing(SP1),
    )
}

/// A control at the end of a card's title row, in line with the controls of the rows under it.
pub(super) fn edge<'a>(control: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(control)
        .padding(Padding {
            right: SP2,
            ..Padding::ZERO
        })
        .into()
}

fn scheduled_card<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let projects = !app.settings.sidebar.projects.is_empty();
    let rows: Vec<_> = app
        .settings
        .automation
        .schedules()
        .map(|s| schedule_row(app, look, s))
        .collect();
    let body = if rows.is_empty() {
        padded(ui::empty_line(
            look,
            if projects {
                "Nothing is scheduled. Add a run to start an agent on a prompt at a set time."
            } else {
                "Add a project first, then schedule runs for it."
            },
        ))
    } else {
        list(look, rows)
    };
    let add = small(
        look,
        Kind::Default,
        "Add scheduled run",
        projects.then_some(Am::Add),
    );
    ui::card_rows(
        look,
        "Scheduled",
        vec![edge(add)],
        column![body, note(look, "Runs only while Dawsha is open.")],
    )
    .width(Length::Fill)
    .into()
}

pub(super) fn choice(value: &str, label: &str, width: f32) -> ui::Choice {
    let room = width - SP3 * 2.0 - ICON_SM - SP2;
    ui::Choice::new(
        value,
        ui::fit_width(label, room, Role::Body, None).to_string(),
    )
}

pub(super) fn project_select<'a>(
    app: &App,
    look: &Look,
    selected: &str,
    width: f32,
    on_pick: impl Fn(String) -> Msg + 'a,
) -> Element<'a, Msg> {
    let choices = app
        .settings
        .sidebar
        .projects
        .iter()
        .map(|p| choice(&p.id, &p.name, width))
        .collect();
    ui::picker::select_field(look, choices, selected, width, on_pick)
}

pub(super) fn agent_select<'a>(
    look: &Look,
    selected: Agent,
    width: f32,
    on_pick: impl Fn(String) -> Msg + 'a,
) -> Element<'a, Msg> {
    let choices = [Agent::Claude, Agent::Codex]
        .iter()
        .map(|agent| choice(agent.id(), agent_label(*agent), width))
        .collect();
    ui::picker::select_field(look, choices, selected.id(), width, on_pick)
}
