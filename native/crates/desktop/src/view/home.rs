//! The Home board: the greeting and the counts of sessions by state, the session cards, Pip, today's work recap and the
//! usage. The numbers come from `home` and `home_data`; this file lays them out with the design system.

use crate::app::{App, Msg};
use crate::home::CardGroups;
use crate::theme::Palette;
use iced::widget::{column, container, responsive, row, Column, Container};
use iced::{Element, Length};

use super::home_day::day_card;
use super::home_limits::limits_card;
use super::home_needs::needs_card;
use super::home_ports::ports_card;
use super::home_pr::pr_card;
use super::home_upnext::upnext_card;

#[path = "home_recap.rs"]
mod recap;
#[path = "home_sessions.rs"]
mod sessions;

use self::recap::{recap_card, usage_card};
pub(super) use self::sessions::tone_of;
use self::sessions::{session_groups, sessions_card};
use super::home_board::{board_header, pip_anchor, welcome_card};

/// How many columns the board has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Columns {
    One,
    Two,
    Three,
}

/// Width below which three columns would leave a card only a few words per line.
const THREE_COLUMNS: f32 = 928.0;
/// Width below which two columns would do the same.
const TWO_COLUMNS: f32 = 608.0;

/// The columns that fit a board this wide, page padding included.
pub(super) fn columns_for(width: f32) -> Columns {
    if width >= THREE_COLUMNS {
        Columns::Three
    } else if width >= TWO_COLUMNS {
        Columns::Two
    } else {
        Columns::One
    }
}

pub(super) fn home_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = crate::ui::Look::new(p);
    responsive(move |size| {
        let groups = session_groups(app);
        let columns = columns_for(size.width);
        column![
            board_header(&groups, columns, p),
            crate::ui::page(&look, board(app, &groups, columns, p))
        ]
        .into()
    })
    .into()
}

/// The cards, placed for the number of columns.
fn board(app: &App, groups: &CardGroups, columns: Columns, p: Palette) -> Column<'static, Msg> {
    let gap = crate::ui::tokens::SP4;
    let welcome = welcome_card(app, groups, columns, p);
    let pip = pip_anchor(app, groups, columns, p);
    let left = column![limits_card(app, p), sessions_card(app, groups, p)].spacing(gap);
    let attention = column![needs_card(app, p), pr_card(app, p), upnext_card(app, p)].spacing(gap);
    // Usage sits under the recap: the ports list alone is as tall as both.
    let work = column![
        project_groups_card(app, p),
        recap_card(app, p),
        work_reports_card(app, p),
        usage_card(app, p),
        ops_card(app, p)
    ]
    .spacing(gap);
    let ports = container(ports_card(app, p));
    let half = Length::FillPortion(6);
    match columns {
        Columns::Three => column![
            row![welcome, pip].spacing(gap),
            row![
                left.width(Length::FillPortion(3)),
                container(day_card(app, p)).width(half),
                attention.width(Length::FillPortion(3)),
            ]
            .spacing(gap),
            row![work.width(half), ports.width(half)].spacing(gap),
        ],
        Columns::Two => column![
            welcome,
            pip,
            row![left.width(half), attention.width(half)].spacing(gap),
            day_card(app, p),
            row![work.width(half), ports.width(half)].spacing(gap),
        ],
        // What needs the person comes first when everything is one long list.
        Columns::One => column![welcome, pip, attention, left, day_card(app, p), work, ports],
    }
    .spacing(gap)
}

fn project_groups_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let mut rows = iced::widget::Column::new().spacing(crate::ui::tokens::SP1);
    for root in &app.settings.recent_folders {
        let group = app.home.project_groups.get(root);
        if group.is_some_and(|group| group.root_id != *root) {
            continue;
        }
        rows = rows.push(project_row(app, root, crate::recent::label(root), false, p));
        for folder in &app.settings.recent_folders {
            if app
                .home
                .project_groups
                .get(folder)
                .is_some_and(|group| group.root_id == *root && folder != root)
            {
                let name = app
                    .home
                    .project_groups
                    .get(folder)
                    .and_then(|group| group.worktree.clone())
                    .unwrap_or_else(|| crate::recent::label(folder));
                rows = rows.push(project_row(app, folder, name, true, p));
            }
        }
    }
    card("Projects and worktrees", rows, p)
}

fn project_row(
    app: &App,
    folder: &str,
    name: String,
    worktree: bool,
    p: Palette,
) -> Element<'static, Msg> {
    let look = crate::ui::Look::new(p);
    let icon = app
        .settings
        .project_icons
        .get(folder)
        .and_then(|path| std::path::Path::new(path).file_name())
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .or_else(|| app.home.detected_icons.get(folder).and_then(Clone::clone));
    let source = icon.map_or_else(
        || "No icon detected".to_string(),
        |icon| format!("Icon: {icon}"),
    );
    let title = if worktree {
        format!("↳ {name}")
    } else {
        name
    };
    let mut row = crate::ui::list_row(&look, title)
        .secondary(source)
        .trailing(
            crate::ui::btn(&look, crate::ui::Kind::Default, "Choose icon")
                .on_press(Msg::PickProjectIcon(folder.to_string())),
        );
    if app.settings.project_icons.contains_key(folder) {
        row = row.trailing(
            crate::ui::btn(&look, crate::ui::Kind::Default, "Use detected")
                .on_press(Msg::UseDetectedProjectIcon(folder.to_string())),
        );
    }
    row.into()
}

fn work_reports_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = crate::ui::Look::new(p);
    let body = if let Some(error) = &app.home.reports_error {
        column![crate::ui::tc(
            &look,
            crate::ui::Role::Secondary,
            crate::ui::Ink::Danger,
            error.clone(),
        )]
    } else if let Some(reports) = &app.home.reports {
        ["Yesterday", "This week", "Last week"]
            .into_iter()
            .zip(reports.iter())
            .fold(
                iced::widget::Column::new().spacing(crate::ui::tokens::SP2),
                |rows, (label, report)| {
                    let duration = report
                        .items
                        .iter()
                        .map(|item| {
                            dawsha_recap::work_dashboard::active_ms(item, report.start, report.end)
                        })
                        .sum::<i64>();
                    let hours_tenths = duration.max(0).saturating_mul(10) / 3_600_000;
                    let projects = report
                        .projects
                        .iter()
                        .take(3)
                        .map(|project| project.project.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    rows.push(crate::ui::list_row(&look, label).secondary(format!(
                        "{} sessions  ·  {}.{} h{}",
                        report.total,
                        hours_tenths / 10,
                        hours_tenths % 10,
                        if projects.is_empty() {
                            String::new()
                        } else {
                            format!("  ·  {projects}")
                        },
                    )))
                },
            )
    } else {
        column![crate::ui::t(
            &look,
            crate::ui::Role::Secondary,
            "Loading work reports…"
        )]
    };
    card("Work reports", body, p)
}

fn ops_card(app: &App, p: Palette) -> Container<'static, Msg> {
    let look = crate::ui::Look::new(p);
    let body = if let Some(error) = &app.ops.error {
        column![crate::ui::tc(
            &look,
            crate::ui::Role::Secondary,
            crate::ui::Ink::Danger,
            error.clone(),
        )]
    } else if app.ops.tracked.is_empty() {
        column![crate::ui::t(
            &look,
            crate::ui::Role::Secondary,
            "Ops snapshots appear for matched Claude sessions.",
        )]
    } else if app.ops.snapshots.is_empty() {
        column![crate::ui::t(
            &look,
            crate::ui::Role::Secondary,
            if app.ops.busy {
                "Reading ops snapshots…"
            } else {
                "No ops snapshot yet."
            },
        )]
    } else {
        app.ops.snapshots.iter().fold(
            iced::widget::Column::new().spacing(crate::ui::tokens::SP1),
            |rows, snapshot| {
                let id: String = snapshot.session_id.chars().take(12).collect();
                let progress = snapshot.plan.as_ref().map_or_else(
                    || format!("{} running agents", snapshot.running_agents),
                    |(title, done, total)| {
                        format!(
                            "{}  ·  {:.0}/{:.0}",
                            title.as_deref().unwrap_or("Plan"),
                            done,
                            total
                        )
                    },
                );
                rows.push(crate::ui::list_row(&look, id).secondary(progress))
            },
        )
    };
    card("Ops snapshots", body, p)
}

pub(super) fn card(
    title: &'static str,
    body: Column<'static, Msg>,
    p: Palette,
) -> Container<'static, Msg> {
    crate::ui::card_headed(&crate::ui::Look::new(p), title, vec![], body).width(Length::Fill)
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
