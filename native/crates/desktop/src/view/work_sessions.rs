//! The Sessions tab: today's recap, the counts per kind, the chart, the projects table and the list of sessions.

use super::home_marks::agent_mark;
use super::work::{act, nothing_here};
use super::work_rows::{card, item_row, kind_of, muted, projects_table, title_line, ProjectRow};
use crate::app::{App, Msg};
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use crate::work_ui::WorkMsg as Wm;
use chrono::{Datelike as _, NaiveDate};
use dawsha_recap::format::{format_duration, format_usd};
use dawsha_recap::work_dashboard::{WorkPeriod, WorkReport, WorkType};
use dawsha_recap::work_recap::{RecapRow, TodayRecap};
use dawsha_recap::work_search::filter_work_report;
use dawsha_recap::work_summary::{type_label, work_duration};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, responsive, row};
use iced::{Element, Length};

const TYPES: [WorkType; 4] = [
    WorkType::Feature,
    WorkType::Bug,
    WorkType::Other,
    WorkType::Conversation,
];
const RECAP_ROW: f32 = 40.0;
/// The note under the lists about how sessions are counted.
const FOOT: &str = "One item per session, counted on its last activity day. Time spent is active time in this period (breaks over 5 minutes do not count). The type comes from the branch and your own commits.";

fn changes(files: usize, added: u64, removed: u64) -> String {
    if files == 0 {
        return "Nothing committed".to_string();
    }
    let s = if files == 1 { "" } else { "s" };
    format!("{files} file{s} committed +{added} −{removed}")
}

/// Under this width what was committed goes under the title.
const RECAP_NARROWEST: f32 = 600.0;

fn recap_row<'a>(app: &App, look: &Look, item: &RecapRow, narrow: bool) -> Element<'a, Msg> {
    let cost = item.cost_usd.map(format_usd).unwrap_or_default();
    let title = title_line(
        look,
        item.title.clone(),
        vec![(item.project.clone(), Role::Secondary, Ink::Text3)],
    );
    let changed = changes(item.files, item.added, item.removed);
    let (words, beside): (Element<'a, Msg>, _) = if narrow {
        let under = ui::line(look, Role::Secondary, Ink::Text3, changed);
        (column![title, under].into(), None)
    } else {
        (
            title,
            Some(ui::line(look, Role::Secondary, Ink::Text3, changed)),
        )
    };
    let mut line = row![
        agent_mark(look, kind_of(item.agent), app.settings.theme),
        container(words).width(Length::Fill),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text,
            format_duration(item.active_ms)
        ),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    if let Some(beside) = beside {
        line = line.push(beside);
    }
    line = line.push(
        container(ui::line(look, Role::Secondary, Ink::Text3, cost))
            .width(Length::Fixed(52.0))
            .align_x(Horizontal::Right),
    );
    container(line)
        .height(Length::Fixed(RECAP_ROW))
        .align_y(Vertical::Center)
        .into()
}

fn total_line(recap: &TodayRecap) -> String {
    let mut total = vec![format_duration(recap.total_ms)];
    total.push(if recap.total_files > 0 {
        changes(recap.total_files, recap.total_added, recap.total_removed)
    } else {
        "Nothing committed".to_string()
    });
    total.extend(recap.total_cost_usd.map(format_usd));
    total.join(" · ")
}

/// Today's card: a row for each session that did work today, a total and a copy for a standup.
pub(super) fn today<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let recap = app
        .work
        .recap
        .as_ref()
        .filter(|recap| !recap.rows.is_empty());
    let copy = ui::btn(look, Kind::Ghost, "Copy as text")
        .size(ui::Size::Sm)
        .on_press_maybe(recap.map(|_| act(Wm::CopyRecap)));
    let body: Element<'a, Msg> = match recap {
        None => muted(
            look,
            if app.work.loading && app.work.recap.is_none() {
                "Reading today’s work…"
            } else {
                "Nothing yet today."
            },
        ),
        Some(recap) => {
            let look_of = *look;
            let rows = responsive(move |size| {
                let narrow = size.width < RECAP_NARROWEST;
                let mut rows = column![];
                for item in &recap.rows {
                    rows = rows.push(recap_row(app, &look_of, item, narrow));
                }
                rows.into()
            })
            .height(Length::Shrink);
            column![
                rows,
                ui::seam(look),
                row![
                    ui::line(look, Role::Secondary, Ink::Text3, "Total"),
                    container(ui::line(
                        look,
                        Role::Secondary,
                        Ink::Text,
                        total_line(recap)
                    ))
                    .width(Length::Fill)
                    .align_x(Horizontal::Right),
                ]
            ]
            .spacing(ui::tokens::SP2)
            .into()
        }
    };
    card(look, "Today".to_string(), Some(copy.into()), body)
}

fn noun(kind: WorkType, count: usize) -> &'static str {
    match (kind, count == 1) {
        (WorkType::Feature, true) => "feature",
        (WorkType::Feature, false) => "features",
        (WorkType::Bug, true) => "bug",
        (WorkType::Bug, false) => "bugs",
        (WorkType::Other, true) => "other change",
        (WorkType::Other, false) => "other changes",
        (WorkType::Conversation, true) => "conversation",
        (WorkType::Conversation, false) => "conversations",
    }
}

fn stats<'a>(look: &Look, report: &WorkReport) -> Element<'a, Msg> {
    let mut chips = row![].spacing(ui::tokens::SP2).align_y(Vertical::Center);
    for kind in TYPES {
        let count = report.counts.get(kind);
        if count == 0 {
            continue;
        }
        chips = chips.push(ui::chip(
            look,
            Tone::Neutral,
            format!("{count} {}", noun(kind, count)),
        ));
    }
    chips
        .push(ui::chip(
            look,
            Tone::Neutral,
            format!("{} total", report.total),
        ))
        .into()
}

fn ink_of(kind: WorkType) -> Ink {
    match kind {
        WorkType::Feature => Ink::Accent,
        WorkType::Bug => Ink::Danger,
        WorkType::Other => Ink::Working,
        WorkType::Conversation => Ink::Text3,
    }
}

/// The label under a day's column: the weekday in a week, every fifth day and the last in a month.
fn day_label(key: &str, index: usize, count: usize) -> String {
    let Ok(date) = NaiveDate::parse_from_str(key, "%Y-%m-%d") else {
        return String::new();
    };
    if count <= 7 {
        date.format("%a").to_string()
    } else if index.is_multiple_of(5) || index + 1 == count {
        date.day().to_string()
    } else {
        String::new()
    }
}

fn chart<'a>(look: &Look, report: &WorkReport) -> Element<'a, Msg> {
    let count = report.buckets.len();
    let bars = report
        .buckets
        .iter()
        .enumerate()
        .map(|(index, day)| {
            let parts: Vec<String> = TYPES
                .iter()
                .map(|kind| format!("{} {}", type_label(*kind), day.counts.get(*kind)))
                .collect();
            ui::StackBar {
                label: day_label(&day.key, index, count),
                title: format!("{}: {}", day.key, parts.join(", ")),
                parts: TYPES
                    .iter()
                    .map(|kind| (look.ink(ink_of(*kind)), day.counts.get(*kind) as f32))
                    .collect(),
            }
        })
        .collect();
    let legend = ui::stacked_legend(
        look,
        TYPES
            .iter()
            .map(|kind| (look.ink(ink_of(*kind)), type_label(*kind)))
            .collect(),
    );
    card(
        look,
        "Items per day".to_string(),
        Some(legend),
        ui::stacked_chart(look, bars),
    )
}

fn projects<'a>(app: &App, look: &Look, report: &WorkReport) -> Element<'a, Msg> {
    let rows = report
        .projects
        .iter()
        .map(|row| {
            let mut cells: Vec<String> = TYPES
                .iter()
                .map(|kind| row.counts.get(*kind).to_string())
                .collect();
            cells.push(row.total.to_string());
            cells.push(work_duration(row.duration_ms));
            ProjectRow {
                id: row.project_id.clone(),
                name: row.project.clone(),
                cells,
            }
        })
        .collect();
    let mut heads = vec!["Project"];
    heads.extend(TYPES.iter().map(|kind| type_label(*kind)));
    heads.extend(["Total", "Time spent"]);
    card(
        look,
        "Per project".to_string(),
        None,
        projects_table(look, &heads, rows, app.work.project.as_deref()),
    )
}

fn items<'a>(app: &App, look: &Look, report: &WorkReport) -> Element<'a, Msg> {
    let window = (report.start, report.end.min(crate::services::now_millis()));
    let mut list = column![];
    for (index, item) in report.items.iter().enumerate() {
        if index > 0 {
            list = list.push(ui::seam(look));
        }
        list = list.push(item_row(
            look,
            app.settings.theme,
            item,
            window,
            app.work.project.is_none(),
        ));
    }
    let all = app.work.project.is_some().then(|| {
        Element::from(
            ui::btn(look, Kind::Ghost, "All projects")
                .size(ui::Size::Sm)
                .on_press(act(Wm::Project(None))),
        )
    });
    card(
        look,
        format!("Items · {}", report.items.len()),
        all,
        list.into(),
    )
}

/// The page while nothing is listed, and why.
fn nothing<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let query = app.work.search.trim();
    let (title, sentence) = if !query.is_empty() {
        (
            "No matches",
            format!("Nothing here matches “{}”.", ui::fit_text(query, 40)),
        )
    } else if app.work.project.is_some() {
        (
            "No work for this project",
            "It has no sessions in this period.".to_string(),
        )
    } else if app.work.period == WorkPeriod::Today && app.work.offset == 0 {
        (
            "No work yet today",
            "Your sessions show up here with their time and cost.".to_string(),
        )
    } else {
        (
            "No work in this period",
            "Sessions in your Dawsha projects show up here.".to_string(),
        )
    };
    nothing_here(app, look, title, sentence)
}

/// The Sessions tab under the filters.
pub(super) fn parts<'a>(app: &App, look: &Look, source: &WorkReport) -> Vec<Element<'a, Msg>> {
    let now = crate::services::now_millis();
    let searched = filter_work_report(source, &app.work.search, None, now);
    let report = filter_work_report(source, &app.work.search, app.work.project.as_deref(), now);
    if report.total == 0 {
        let mut parts = vec![nothing(app, look)];
        if searched.total > 0 {
            parts.push(projects(app, look, &searched));
        }
        return parts;
    }
    let mut parts = vec![stats(look, &report)];
    if app.work.period != WorkPeriod::Today {
        parts.push(chart(look, &report));
    }
    parts.push(projects(app, look, &searched));
    parts.push(items(app, look, &report));
    parts.push(muted(look, FOOT));
    parts
}
