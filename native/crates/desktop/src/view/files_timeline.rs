//! The Files panel for saved timeline search and Markdown exports.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role};
use dawsha_timeline::TimelineFilter;
use iced::widget::{column, row};
use iced::Element;

/// Draws search controls, timeline hits, and transcript export actions.
pub(super) fn view(state: &FilesState, palette: Palette) -> Element<'_, Msg> {
    let look = Look::new(palette);
    let mut body = column![
        ui::group_header(&look, "Search timelines", Vec::new()),
        ui::field(
            &look,
            "Search session timelines",
            state.timeline.query.clone()
        )
        .on_input(|query| Msg::Files(FilesMsg::TimelineQuery(query))),
        filters(&look, state.timeline.filter),
        agents(&look, state.timeline.agent),
        row![
            ui::btn(&look, Kind::Primary, "Search").on_press(Msg::Files(FilesMsg::TimelineSearch)),
            ui::btn(&look, Kind::Ghost, "Export timeline")
                .on_press(Msg::Files(FilesMsg::TimelineExport)),
        ]
        .spacing(ui::tokens::SP1)
        .wrap(),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(folder) = state.folder.as_ref() {
        body = body.push(project_scope(
            &look,
            folder,
            state.timeline.current_project_only,
        ));
    }
    if state.timeline.loading {
        body = body.push(ui::loading(&look, "Searching saved sessions"));
    }
    if let Some(error) = &state.timeline.error {
        body = body.push(ui::error_block(
            &look,
            "Timeline search failed",
            error.clone(),
            None,
            Vec::new(),
        ));
    }
    if let Some(notice) = &state.timeline.notice {
        body = body.push(ui::callout(&look, ui::Severity::Info, notice.clone(), None));
    }
    if let Some(report) = &state.timeline.report {
        body = body.push(ui::t(
            &look,
            Role::Secondary,
            format!("Scanned {} sessions", report.scanned),
        ));
        if report.groups.is_empty() {
            body = body.push(ui::empty_line(&look, "No matching timeline events."));
        }
        for group in &report.groups {
            body = body.push(group_view(&look, group));
        }
        if report.more {
            body = body.push(ui::callout(
                &look,
                ui::Severity::Info,
                "More matching sessions were found. Narrow the search to see them.",
                None,
            ));
        }
    }
    ui::scroll(&look, body.padding([0.0, ui::tokens::SP2]))
}

fn project_scope(look: &Look, folder: &str, current_only: bool) -> Element<'static, Msg> {
    let name = std::path::Path::new(folder)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(folder);
    row![
        ui::chip(
            look,
            if current_only {
                ui::Tone::Muted
            } else {
                ui::Tone::Accent
            },
            "All projects",
        )
        .on_press(Msg::Files(FilesMsg::TimelineProject(false))),
        ui::chip(
            look,
            if current_only {
                ui::Tone::Accent
            } else {
                ui::Tone::Muted
            },
            format!("This project ({name})"),
        )
        .on_press(Msg::Files(FilesMsg::TimelineProject(true))),
    ]
    .spacing(ui::tokens::SP1)
    .wrap()
    .into()
}

fn filters(look: &Look, selected: TimelineFilter) -> Element<'static, Msg> {
    let choices = [
        (TimelineFilter::All, "All"),
        (TimelineFilter::Prompts, "Prompts"),
        (TimelineFilter::Edits, "Edits"),
        (TimelineFilter::Commands, "Commands"),
        (TimelineFilter::Approvals, "Approvals"),
        (TimelineFilter::Tests, "Tests"),
    ];
    let mut choices_view = row![];
    for (filter, label) in choices {
        choices_view = choices_view.push(
            ui::chip(
                look,
                if filter == selected {
                    ui::Tone::Accent
                } else {
                    ui::Tone::Muted
                },
                label,
            )
            .on_press(Msg::Files(FilesMsg::TimelineFilter(filter))),
        );
    }
    choices_view.spacing(ui::tokens::SP1).wrap().into()
}

fn agents(look: &Look, selected: Option<dawsha_agents::scan::Agent>) -> Element<'static, Msg> {
    let choices = [
        (None, "All agents"),
        (Some(dawsha_agents::scan::Agent::Claude), "Claude"),
        (Some(dawsha_agents::scan::Agent::Codex), "Codex"),
        (Some(dawsha_agents::scan::Agent::Agy), "Antigravity"),
    ];
    let mut row_view = row![];
    for (agent, label) in choices {
        row_view = row_view.push(
            ui::chip(
                look,
                if agent == selected {
                    ui::Tone::Accent
                } else {
                    ui::Tone::Muted
                },
                label,
            )
            .on_press(Msg::Files(FilesMsg::TimelineAgent(agent))),
        );
    }
    row_view.spacing(ui::tokens::SP1).wrap().into()
}

fn group_view<'a>(
    look: &Look,
    group: &'a crate::timeline_tools::TimelineSearchGroup,
) -> Element<'a, Msg> {
    let mut body = column![
        ui::group_header(look, group.title.clone(), Vec::new()),
        ui::t(
            look,
            Role::Secondary,
            format!("{} · {} events", group.folder, group.total)
        ),
        ui::btn(look, Kind::Ghost, "Export transcript")
            .on_press(Msg::Files(FilesMsg::TranscriptExport(group.id.clone()))),
    ]
    .spacing(ui::tokens::SP1);
    for hit in &group.hits {
        let snippet = hit
            .snippet
            .iter()
            .map(|part| part.text.as_str())
            .collect::<String>();
        body = body.push(ui::list_row(look, format!("{:?} · {snippet}", hit.kind)).light());
    }
    ui::card(look, body).into()
}
