//! The pieces both report tabs share: a card with a head, the projects table and one session's row.

use super::home_marks::agent_mark;
use super::work::act;
use crate::app::Msg;
use crate::pane::Kind as AgentKind;
use crate::ui::{self, Ink, Look, Role};
use crate::work_ui::WorkMsg as Wm;
use chrono::TimeZone as _;
use dawsha_agents::scan::Agent;
use dawsha_recap::work_dashboard::{active_ms, WorkItem};
use dawsha_recap::work_search::agent_label;
use dawsha_recap::work_summary::{type_label, work_duration};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};

/// Height of one session's row.
pub(super) const ITEM_ROW: f32 = 52.0;
/// Height of one row of the projects table.
const TABLE_ROW: f32 = 36.0;
/// The share of the project column and of each number column.
const NAME_PART: u16 = 14;
const NUMBER_PART: u16 = 9;

/// A card: its heading, what sits at the heading's end, then the body.
pub(super) fn card<'a>(
    look: &Look,
    title: String,
    trailing: Option<Element<'a, Msg>>,
    body: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let mut head = row![
        ui::line(look, Role::CardTitle, Ink::Text, title),
        Space::new().width(Length::Fill)
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center)
    .height(Length::Fixed(ui::tokens::H_MD));
    if let Some(trailing) = trailing {
        head = head.push(trailing);
    }
    ui::card(look, column![head, body].spacing(ui::tokens::SP2))
        .width(Length::Fill)
        .into()
}

pub(super) fn muted<'a>(look: &Look, words: impl Into<String>) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text3, words.into()).into()
}

/// "Oct 15, 14:05" in local time, as the system writes the clock.
pub(super) fn when(ms: i64) -> String {
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|at| {
            format!(
                "{}, {}",
                at.format("%b %-d"),
                at.format(crate::home_clock::pattern())
            )
        })
        .unwrap_or_default()
}

pub(super) fn kind_of(agent: Agent) -> AgentKind {
    match agent {
        Agent::Claude => AgentKind::Claude,
        Agent::Codex => AgentKind::Codex,
        Agent::Agy => AgentKind::Antigravity,
    }
}

/// One project's numbers in the table: id, name, then the columns' words.
pub(super) struct ProjectRow {
    pub id: String,
    pub name: String,
    pub cells: Vec<String>,
}

fn cell<'a>(look: &Look, words: String, ink: Ink) -> Element<'a, Msg> {
    container(ui::line(look, Role::Body, ink, words))
        .width(Length::FillPortion(NUMBER_PART))
        .align_x(Horizontal::Right)
        .clip(true)
        .into()
}

fn name_cell<'a>(look: &Look, name: String, ink: Ink) -> Element<'a, Msg> {
    let look = *look;
    container(
        responsive(move |size| {
            let shown = ui::fit_width(&name, size.width - ui::tokens::SP2, Role::Body, None);
            let words = ui::line(&look, Role::Body, ink, shown.clone());
            if shown == name {
                words.into()
            } else {
                ui::tip_on(&look, words, name.clone())
            }
        })
        .height(Length::Fixed(20.0)),
    )
    .width(Length::FillPortion(NAME_PART))
    .into()
}

/// The "Per project" table. A row filters by its project, and the chosen one is marked.
pub(super) fn projects_table<'a>(
    look: &Look,
    heads: &[&str],
    rows: Vec<ProjectRow>,
    chosen: Option<&str>,
) -> Element<'a, Msg> {
    let mut head = row![].align_y(Vertical::Center);
    for (index, title) in heads.iter().enumerate() {
        let words = ui::line(look, Role::Secondary, Ink::Text3, (*title).to_string());
        let part = if index == 0 {
            container(words).width(Length::FillPortion(NAME_PART))
        } else {
            container(words)
                .width(Length::FillPortion(NUMBER_PART))
                .align_x(Horizontal::Right)
        };
        head = head.push(part.clip(true));
    }
    let mut table = column![
        container(head)
            .height(Length::Fixed(ui::tokens::H_MD))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .align_y(Vertical::Center),
        ui::seam(look)
    ];
    for item in rows {
        let selected = chosen == Some(item.id.as_str());
        let ink = if selected { Ink::Accent } else { Ink::Text };
        let mut line = row![name_cell(look, item.name, ink)].align_y(Vertical::Center);
        for words in item.cells {
            line = line.push(cell(look, words, Ink::Text));
        }
        let filter = act(Wm::Project((!selected).then_some(item.id)));
        table = table
            .push(ui::table_row(
                look,
                line,
                TABLE_ROW,
                ui::tokens::SP2,
                selected,
                Some(filter),
            ))
            .push(ui::seam(look));
    }
    table.into()
}

/// The title with what follows it on one line: the title gives way first and keeps a tooltip when cut.
pub(super) fn title_line<'a>(
    look: &Look,
    title: String,
    after: Vec<(String, Role, Ink)>,
) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        let gap = ui::tokens::SP2;
        let limit = (size.width / 4.0).max(90.0);
        let after: Vec<(String, Role, Ink)> = after
            .iter()
            .map(|(words, role, ink)| (ui::fit_width(words, limit, *role, None), *role, *ink))
            .collect();
        let taken: f32 = after
            .iter()
            .map(|(words, role, _)| ui::text_width(words, *role, None) + gap)
            .sum();
        let shown = ui::fit_width(
            &title,
            (size.width - taken).max(60.0),
            Role::CardTitle,
            None,
        );
        let name = ui::line(&look, Role::CardTitle, Ink::Text, shown.clone());
        let name: Element<'_, Msg> = if shown == title {
            name.into()
        } else {
            ui::tip_on(&look, name, title.clone())
        };
        let mut line = row![name].spacing(gap).align_y(Vertical::Center);
        for (words, role, ink) in after {
            line = line.push(ui::line(&look, role, ink, words));
        }
        line.into()
    })
    .height(Length::Fixed(20.0))
    .into()
}

/// A quiet second line, cut with "…" and a tooltip.
pub(super) fn meta_line<'a>(look: &Look, words: String) -> Element<'a, Msg> {
    let look = *look;
    // An Arabic name in the line must not turn the whole line right to left.
    let words = format!("\u{200E}{words}");
    responsive(move |size| {
        let shown = ui::fit_width(&words, size.width, Role::Secondary, None);
        let line = ui::line(&look, Role::Secondary, Ink::Text3, shown.clone());
        if shown == words {
            line.into()
        } else {
            ui::tip_on(&look, line, words.clone())
        }
    })
    .height(Length::Fixed(16.0))
    .into()
}

/// One session: title, type, project and ticket; then agent, worktree, branch, time and active time. Opens it.
pub(super) fn item_row<'a>(
    look: &Look,
    theme: crate::settings::Theme,
    item: &WorkItem,
    window: (i64, i64),
    with_project: bool,
) -> Element<'a, Msg> {
    let mut after = vec![(
        type_label(item.kind).to_string(),
        Role::Secondary,
        Ink::Text3,
    )];
    if with_project {
        after.push((item.project.clone(), Role::Secondary, Ink::Text2));
    }
    if let Some(ticket) = &item.ticket {
        after.push((ticket.clone(), Role::MonoSm, Ink::Text3));
    }
    let mut facts = vec![agent_label(item.agent).to_string()];
    facts.extend(item.worktree.clone());
    facts.push(
        item.branch
            .clone()
            .unwrap_or_else(|| "Unknown branch".to_string()),
    );
    facts.push(when(item.ended_at));
    facts.push(work_duration(active_ms(item, window.0, window.1)));
    let content = row![
        agent_mark(look, kind_of(item.agent), theme),
        column![
            title_line(look, item.title.clone(), after),
            meta_line(look, facts.join(" · ")),
        ]
        .spacing(ui::tokens::SP_H)
        .width(Length::Fill),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    ui::table_row(
        look,
        content,
        ITEM_ROW,
        ui::tokens::SP2,
        false,
        Some(act(Wm::Open(item.id.clone()))),
    )
}
