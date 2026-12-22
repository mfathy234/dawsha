//! Team Board tabs for pull requests, sprint work, deployments and work item details.

use crate::app::{App, Msg};
use crate::team_board_ui::{view_model, BoardTab, PrShow, TeamBoardMsg as Bm};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, SegStyle, Tone};
use dawsha_devops::model::{BoardScope, PipelineStatus};
use iced::widget::{column, row};
use iced::{Element, Length};

fn act(message: Bm) -> Msg {
    Msg::TeamBoard(message)
}

fn pipeline(status: PipelineStatus) -> (&'static str, Tone) {
    match status {
        PipelineStatus::Failed => ("Failed", Tone::Error),
        PipelineStatus::Passed => ("Passed", Tone::Done),
        PipelineStatus::Running => ("Running", Tone::Needs),
        PipelineStatus::Unknown => ("No status", Tone::Muted),
    }
}

fn header(app: &App, look: &Look) -> Element<'static, Msg> {
    let tabs = ui::tabs(
        look,
        false,
        vec![
            ui::tab(
                "Pull requests",
                app.team_board.tab == BoardTab::PullRequests,
                act(Bm::TabChanged(BoardTab::PullRequests)),
            ),
            ui::tab(
                "Stories and tasks",
                app.team_board.tab == BoardTab::Items,
                act(Bm::TabChanged(BoardTab::Items)),
            ),
        ],
    );
    let refresh = ui::btn(
        look,
        Kind::Default,
        if app.team_board.loading {
            "Refreshing…"
        } else {
            "Refresh"
        },
    )
    .on_press_maybe((!app.team_board.loading).then_some(act(Bm::Refresh)));
    row![
        ui::t(look, Role::PageTitle, "Board").width(Length::Shrink),
        tabs,
        refresh,
    ]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center)
    .wrap()
    .into()
}

fn scope_control(app: &App, look: &Look) -> Element<'static, Msg> {
    ui::segmented(
        look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Current sprint",
                app.team_board.scope == BoardScope::Sprint,
                act(Bm::ScopeChanged(BoardScope::Sprint)),
            ),
            ui::segment(
                "All open",
                app.team_board.scope == BoardScope::Open,
                act(Bm::ScopeChanged(BoardScope::Open)),
            ),
        ],
    )
}

fn project_control(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut choices = vec![ui::segment(
        "All projects",
        app.team_board.project_filter.is_empty(),
        act(Bm::ProjectChanged(String::new())),
    )];
    if let Some(data) = app.team_board.data.as_ref() {
        for project in data
            .projects
            .iter()
            .filter(|project| !app.settings.devops_hidden_project_ids.contains(&project.id))
        {
            choices.push(ui::segment(
                project.name.clone(),
                app.team_board.project_filter == project.id,
                act(Bm::ProjectChanged(project.id.clone())),
            ));
        }
    }
    ui::segmented(look, SegStyle::Quiet, true, choices)
}

fn pr_controls(app: &App, look: &Look) -> Element<'static, Msg> {
    let show = ui::segmented(
        look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Everything",
                app.team_board.pr_show == PrShow::Everything,
                act(Bm::PrShowChanged(PrShow::Everything)),
            ),
            ui::segment(
                "Asked to review",
                app.team_board.pr_show == PrShow::AskedToReview,
                act(Bm::PrShowChanged(PrShow::AskedToReview)),
            ),
            ui::segment(
                "Mine",
                app.team_board.pr_show == PrShow::Mine,
                act(Bm::PrShowChanged(PrShow::Mine)),
            ),
        ],
    );
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    let mut authors = vec![ui::segment(
        "Any author",
        app.team_board.pr_author.is_empty(),
        act(Bm::PrAuthorChanged(String::new())),
    )];
    for author in model
        .prs
        .iter()
        .map(|(_, _, pull)| pull.author.clone())
        .collect::<std::collections::BTreeSet<_>>()
    {
        authors.push(ui::segment(
            author.clone(),
            app.team_board.pr_author == author,
            act(Bm::PrAuthorChanged(author)),
        ));
    }
    row![
        show,
        ui::segmented(look, SegStyle::Quiet, true, authors),
        project_control(app, look)
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .into()
}

fn item_controls(app: &App, look: &Look) -> Element<'static, Msg> {
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    let mut types = vec![ui::segment(
        "Every type",
        app.team_board.item_type.is_empty(),
        act(Bm::ItemTypeChanged(String::new())),
    )];
    for kind in model
        .items
        .iter()
        .filter_map(|(_, _, item)| item.item_type.clone())
        .collect::<std::collections::BTreeSet<_>>()
    {
        types.push(ui::segment(
            kind.clone(),
            app.team_board.item_type == kind,
            act(Bm::ItemTypeChanged(kind)),
        ));
    }
    row![
        scope_control(app, look),
        ui::segmented(
            look,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment(
                    "Assigned to me",
                    app.team_board.item_person == "me",
                    act(Bm::ItemPersonChanged("me".to_string())),
                ),
                ui::segment(
                    "Everyone",
                    app.team_board.item_person == "everyone",
                    act(Bm::ItemPersonChanged("everyone".to_string())),
                ),
                ui::segment(
                    "Nobody yet",
                    app.team_board.item_person == "unassigned",
                    act(Bm::ItemPersonChanged("unassigned".to_string())),
                ),
            ],
        ),
        ui::segmented(look, SegStyle::Quiet, true, types),
        project_control(app, look),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .into()
}

fn pull_rows(app: &App, look: &Look) -> Element<'static, Msg> {
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    if model.prs.is_empty() {
        return ui::empty_line(
            look,
            if app.team_board.loading {
                "Loading pull requests…"
            } else {
                "You have no open pull requests."
            },
        );
    }
    let mut groups = column![].spacing(ui::tokens::SP3);
    for lane in ["Needs you", "Waiting on others", "Ready to merge"] {
        let mut rows = column![].spacing(ui::tokens::SP1);
        for (project_id, project, pull) in model
            .prs
            .iter()
            .filter(|(_, _, pull)| crate::team_board_ui::pr_lane(pull) == Some(lane))
        {
            let (status, tone) = pipeline(pull.pipeline);
            rows = rows.push(
                ui::list_row(look, pull.title.clone())
                    .secondary(format!("#{} · {} · {}", pull.id, project, pull.author))
                    .meta(pull.branch.clone())
                    .trailing(ui::chip(look, tone, status))
                    .on_press(act(Bm::OpenPullRequest {
                        project_id: project_id.clone(),
                        id: pull.id,
                    })),
            );
        }
        groups = groups.push(ui::card_headed(look, lane, vec![], rows));
    }
    groups.into()
}

fn item_rows(app: &App, look: &Look) -> Element<'static, Msg> {
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    if model.items.is_empty() {
        return ui::empty_line(
            look,
            if app.team_board.loading {
                "Loading stories and tasks…"
            } else {
                "Nothing is open here."
            },
        );
    }
    let mut groups = column![].spacing(ui::tokens::SP3);
    for stage in ["In progress", "To do", "Resolved", "Waiting to close"] {
        let mut rows = column![].spacing(ui::tokens::SP1);
        for (project_id, project, item) in model
            .items
            .iter()
            .filter(|(_, _, item)| crate::team_board_ui::work_stage(&item.state) == stage)
        {
            let who = item
                .assigned_to
                .clone()
                .unwrap_or_else(|| "Nobody yet".into());
            let id = item.id;
            let lookup = act(Bm::Lookup {
                project_id: project_id.clone(),
                id,
            });
            let start = act(Bm::StartItem {
                project_id: project_id.clone(),
                id,
            });
            rows = rows.push(
                ui::list_row(look, item.title.clone())
                    .secondary(format!(
                        "{} #{} · {} · {}",
                        item.item_type.as_deref().unwrap_or("Work item"),
                        id,
                        who,
                        project
                    ))
                    .meta(item.state.clone())
                    .trailing(ui::btn(look, Kind::Default, "Start session").on_press(start))
                    .on_press(lookup),
            );
        }
        groups = groups.push(ui::card_headed(look, stage, vec![], rows));
    }
    groups.into()
}

fn detail(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let work = app.team_board.detail.as_ref()?;
    let mut content = column![
        ui::t(
            look,
            Role::SectionTitle,
            format!(
                "{} #{}",
                work.item_type.as_deref().unwrap_or("Work item"),
                work.id
            )
        ),
        ui::t(look, Role::PageTitle, work.title.clone()),
        ui::t(look, Role::Secondary, work.state.clone()),
    ]
    .spacing(ui::tokens::SP2);
    if !work.description.is_empty() {
        for paragraph in work.description.split("\n\n") {
            content = content.push(ui::t(look, Role::Body, paragraph.to_string()));
        }
    } else {
        content = content.push(ui::t(look, Role::Secondary, "No description."));
    }
    if !work.criteria.is_empty() {
        content = content.push(ui::t(look, Role::SectionTitle, "Acceptance criteria"));
        for paragraph in work.criteria.split("\n\n") {
            content = content.push(ui::t(look, Role::Body, paragraph.to_string()));
        }
    }
    Some(ui::card(look, content).into())
}

fn deployments(app: &App, look: &Look) -> Element<'static, Msg> {
    let model = view_model(&app.team_board, &app.settings.devops_hidden_project_ids);
    if model.deployments.is_empty() {
        return ui::empty_line(look, "No deployments to show.");
    }
    let mut rows = column![].spacing(ui::tokens::SP1);
    for (project, deployment) in model.deployments {
        rows = rows.push(
            ui::list_row(look, deployment.environment)
                .secondary(format!("{} · {}", project, deployment.branch))
                .meta(deployment.status),
        );
    }
    rows.into()
}

/// Renders the Team Board from state only; provider and filesystem work runs in `app::team_board`.
pub(super) fn view(app: &App, palette: Palette) -> Element<'_, Msg> {
    let look = Look::new(palette);
    let search = ui::field(&look, "Search the board", app.team_board.query.clone())
        .search()
        .on_input(|query| act(Bm::QueryChanged(query)));
    let mut content = column![header(app, &look), search].spacing(ui::tokens::SP3);
    if let Some(error) = app.team_board.error.as_deref() {
        content = content.push(ui::callout(&look, ui::Severity::Error, error, None));
    }
    content = content.push(if app.team_board.tab == BoardTab::Items {
        item_controls(app, &look)
    } else {
        pr_controls(app, &look)
    });
    if let Some(work) = detail(app, &look) {
        content = content.push(work);
    }
    let rows = if app.team_board.tab == BoardTab::PullRequests {
        pull_rows(app, &look)
    } else {
        item_rows(app, &look)
    };
    content = content.push(ui::card_headed(&look, "Team Board", vec![], rows));
    content = content.push(ui::card_headed(
        &look,
        "Deployments",
        vec![],
        deployments(app, &look),
    ));
    ui::page(&look, content)
}
