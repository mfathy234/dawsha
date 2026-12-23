//! The Usage page's limit meters and its two tables.

use crate::app::pages::{PageMsg, UsageMsg};
use crate::app::{App, Msg};
use crate::format::{cost_text, format_tokens};
use crate::pane::Kind;
use crate::services::now_millis;
use crate::ui::tokens::{SP1, SP2, SP4, SP5};
use crate::ui::{self, BarSize, Ink, Level, Look, Role};
use crate::usage_page::{self, Column};
use dawsha_usage::agent::Agent as UsageAgent;
use dawsha_usage::report::UsageReport;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, Column as Stacked, Row};
use iced::{Element, Length, Padding};

const SESSIONS: f32 = 76.0;
const AMOUNT: f32 = 72.0;
const CACHE: f32 = 92.0;
const AGENT: f32 = 104.0;

fn send(message: UsageMsg) -> Msg {
    Msg::Page(PageMsg::Usage(message))
}

/// One limit window as it stands now.
struct Meter {
    name: &'static str,
    percent: f64,
    resets_at: Option<i64>,
    points: Vec<dawsha_usage::report::LimitPoint>,
}

fn meters(app: &App, report: &UsageReport) -> Vec<Meter> {
    let live = app
        .live
        .statuses
        .values()
        .filter(|status| !status.rate_limits.is_empty())
        .max_by_key(|status| status.received_at);
    [("five_hour", "5-hour window"), ("seven_day", "Weekly")]
        .into_iter()
        .filter_map(|(key, name)| {
            let points = report
                .limits
                .iter()
                .find(|series| series.key == key)
                .map(|series| series.points.clone())
                .unwrap_or_default();
            let window = live.and_then(|s| s.rate_limits.iter().find(|w| w.key == key));
            let percent = window
                .map(|w| w.percent)
                .or_else(|| points.last().map(|point| point.percent))?;
            Some(Meter {
                name,
                percent,
                resets_at: window.and_then(|w| w.resets_at).map(|at| at as i64),
                points,
            })
        })
        .collect()
}

fn meter(look: &Look, meter: Meter, now: i64) -> Element<'static, Msg> {
    let used = (meter.percent / 100.0).clamp(0.0, 1.0) as f32;
    let mut foot = usage_page::resets(meter.resets_at, now);
    if let Some(pace) = usage_page::pace(&meter.points, meter.resets_at, now) {
        foot.push_str(" · ");
        foot.push_str(&pace);
    }
    column![
        row![
            container(ui::line(look, Role::Label, Ink::Text, meter.name)).width(Length::Fill),
            ui::line(
                look,
                Role::Body,
                Ink::Text,
                format!("{:.0}% used", meter.percent)
            ),
        ],
        ui::bar(look, Some(used), BarSize::Md, Level::of(used), false),
        ui::tc(look, Role::Secondary, Ink::Text2, foot),
    ]
    .spacing(SP2)
    .width(Length::Fill)
    .into()
}

pub(super) fn limits(app: &App, look: &Look, report: &UsageReport) -> Element<'static, Msg> {
    let now = now_millis();
    let found = meters(app, report);
    let body: Element<'static, Msg> = if found.is_empty() {
        ui::empty_line(
            look,
            "No limit readings yet. Dawsha records the 5-hour and weekly limits while Show live session info is on.",
        )
    } else {
        Row::with_children(found.into_iter().map(|m| meter(look, m, now)))
            .spacing(SP5)
            .into()
    };
    ui::card_headed(look, "Claude limits right now", Vec::new(), body)
        .width(Length::Fill)
        .into()
}

fn head_label(sort: usage_page::Sort, column: Column, label: &str) -> String {
    match (sort.column == column, sort.descending) {
        (true, true) => format!("▼ {label}"),
        (true, false) => format!("▲ {label}"),
        (false, _) => label.to_string(),
    }
}

fn number(look: &Look, value: String, width: f32) -> Element<'static, Msg> {
    container(ui::line(look, Role::MonoSm, Ink::Text, value))
        .width(Length::Fixed(width))
        .align_x(Horizontal::Right)
        .padding(Padding::from([0.0, 10.0]))
        .into()
}

fn table_row<'a>(look: &Look, cells: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let cells = Row::with_children(cells)
        .align_y(Vertical::Center)
        .padding(Padding::from([SP2, 0.0]));
    column![ui::seam(look), cells].into()
}

fn kind_of(agent: UsageAgent) -> Kind {
    match agent {
        UsageAgent::Claude => Kind::Claude,
        UsageAgent::Codex => Kind::Codex,
        UsageAgent::Agy => Kind::Antigravity,
    }
}

pub(super) fn tables(
    app: &App,
    look: &Look,
    report: &UsageReport,
    shown: &[UsageAgent],
    narrow: bool,
) -> Element<'static, Msg> {
    let projects = projects(app, look, report);
    let agents = agents(app, look, report, shown);
    if narrow {
        return column![projects, agents].spacing(SP4).into();
    }
    row![
        container(projects).width(Length::FillPortion(1)),
        container(agents).width(Length::FillPortion(1)),
    ]
    .spacing(SP4)
    .into()
}

fn projects(app: &App, look: &Look, report: &UsageReport) -> Element<'static, Msg> {
    let sort = app.pages.usage.projects_sort;
    let body: Element<'static, Msg> = if report.by_project.is_empty() {
        container(ui::empty_line(look, "No projects used in this range."))
            .padding(Padding::from([0.0, SP4]))
            .into()
    } else {
        let head = |column, label, width, right| {
            ui::sort_head(
                look,
                head_label(sort, column, label),
                width,
                right,
                send(UsageMsg::SortProjects(column)),
            )
        };
        let mut rows = Stacked::new().push(row![
            head(Column::Name, "Project", Length::Fill, false),
            head(Column::Sessions, "Sessions", Length::Fixed(SESSIONS), true),
            head(Column::Tokens, "Tokens", Length::Fixed(AMOUNT), true),
            head(Column::Cost, "Cost", Length::Fixed(AMOUNT), true),
            head(Column::TopAgent, "Top agent", Length::Fixed(AGENT), false),
        ]);
        let most = report
            .by_project
            .iter()
            .map(|row| row.tokens)
            .fold(0.0, f64::max);
        for found in usage_page::sorted_projects(&report.by_project, sort) {
            let share = if most > 0.0 {
                (found.tokens / most).max(0.02) as f32
            } else {
                0.0
            };
            let name = column![
                ui::fill_line(look, Role::Body, Ink::Text, ui::ltr(&found.project)),
                ui::bar(look, Some(share), BarSize::Sm, Level::Normal, false),
            ]
            .spacing(SP1);
            let top = found.top_agent.map_or("", usage_page::agent_name);
            rows = rows.push(table_row(
                look,
                vec![
                    container(name)
                        .width(Length::Fill)
                        .padding(Padding::from([0.0, 10.0]))
                        .into(),
                    number(look, found.sessions.to_string(), SESSIONS),
                    number(look, format_tokens(found.tokens), AMOUNT),
                    number(look, cost_text(found.cost_usd), AMOUNT),
                    container(ui::line(look, Role::Secondary, Ink::Text, top))
                        .width(Length::Fixed(AGENT))
                        .padding(Padding::from([0.0, 10.0]))
                        .clip(true)
                        .into(),
                ],
            ));
        }
        container(rows).padding(Padding::from([0.0, SP4])).into()
    };
    ui::card_rows(look, "By project", Vec::new(), body)
        .width(Length::Fill)
        .into()
}

fn agents(
    app: &App,
    look: &Look,
    report: &UsageReport,
    shown: &[UsageAgent],
) -> Element<'static, Msg> {
    let sort = app.pages.usage.agents_sort;
    let head = |column, label, width, right| {
        ui::sort_head(
            look,
            head_label(sort, column, label),
            width,
            right,
            send(UsageMsg::SortAgents(column)),
        )
    };
    let mut rows = Stacked::new().push(row![
        head(Column::Name, "Agent", Length::Fill, false),
        head(Column::Sessions, "Sessions", Length::Fixed(SESSIONS), true),
        head(Column::Tokens, "Tokens", Length::Fixed(AMOUNT), true),
        head(Column::CacheRead, "Cache read", Length::Fixed(CACHE), true),
        head(Column::Cost, "Cost", Length::Fixed(AMOUNT), true),
    ]);
    for found in usage_page::sorted_agents(&report.by_agent, shown, sort) {
        let name = row![
            super::super::home_marks::agent_mark(look, kind_of(found.agent), app.settings.theme),
            ui::fill_line(
                look,
                Role::Body,
                Ink::Text,
                usage_page::agent_name(found.agent).to_string()
            ),
        ]
        .spacing(SP2)
        .align_y(Vertical::Center);
        rows = rows.push(table_row(
            look,
            vec![
                container(name)
                    .width(Length::Fill)
                    .padding(Padding::from([0.0, 10.0]))
                    .into(),
                number(look, found.sessions.to_string(), SESSIONS),
                number(look, format_tokens(found.tokens), AMOUNT),
                number(look, format_tokens(found.cache_read), CACHE),
                number(look, cost_text(found.cost_usd), AMOUNT),
            ],
        ));
    }
    ui::card_rows(
        look,
        "By agent",
        Vec::new(),
        container(rows).padding(Padding::from([0.0, SP4])),
    )
    .width(Length::Fill)
    .into()
}
