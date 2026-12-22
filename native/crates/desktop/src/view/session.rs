//! The Session tab: how full the focused session's context is, and the files it wrote.

use crate::app::{App, Msg};
use crate::panel::SessionState;
use crate::session_outputs::SessionOutput;
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Lead, Look, Role, Tone};
use dawsha_agents::worker_logs::{WorkerRow, WorkerState};
use iced::widget::{column, Column};
use iced::Element;

/// The Context section's line when there is no context reading yet.
const NO_CONTEXT: &str = "Send a message to see context usage.";
/// The Outputs section's line when the session has written nothing (or has no log).
const EMPTY_OUTPUTS: &str = "Files this session writes show up here.";
/// The Outputs section's line while the first read runs.
const READING_OUTPUTS: &str = "Reading the session log.";

/// The body of the Session tab.
pub(super) fn session_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.session;
    let mut body = Column::new().spacing(ui::tokens::SP5);
    if let Some(error) = &state.error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    body = body.push(
        column![heading(&look, "Context"), ui::empty_line(&look, NO_CONTEXT)]
            .spacing(ui::tokens::SP2),
    );
    if app.panel.tab == crate::panel::PanelTab::InChat {
        body = body.push(inventory_sections(&look, state, app.chat.todo.as_ref()));
    }
    let output_title = if app.panel.tab == crate::panel::PanelTab::InChat {
        "Files"
    } else {
        "Outputs"
    };
    let reads = if app.panel.tab == crate::panel::PanelTab::InChat {
        app.panel.session.inventory.files_read.as_slice()
    } else {
        &[]
    };
    let generated = if app.panel.tab == crate::panel::PanelTab::InChat {
        state.inventory.generated_files.as_slice()
    } else {
        &[]
    };
    body.push(outputs_section(
        &look,
        state,
        output_title,
        reads,
        generated,
    ))
    .into()
}

fn workers_section(look: &Look, state: &SessionState) -> Column<'static, Msg> {
    let mut section = column![heading(look, "Helpers")].spacing(ui::tokens::SP2);
    if let Some(error) = &state.workers_error {
        section = section.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    if state.workers.is_empty() {
        let empty = if state.workers_loading {
            "Reading helpers started by this session."
        } else {
            "Helpers started by this session show up here."
        };
        return section.push(ui::empty_line(look, empty));
    }
    for worker in &state.workers {
        section = section.push(worker_row(
            look,
            worker,
            state.open_worker.as_deref() == Some(&worker.id),
        ));
    }
    for helper in &state.inventory.helpers {
        if state.workers.iter().any(|worker| worker.id == helper.id) {
            continue;
        }
        section = section.push(inventory_helper_row(
            look,
            helper,
            state.open_worker.as_deref() == Some(&helper.id),
        ));
    }
    section
}

fn inventory_helper_row(
    look: &Look,
    helper: &dawsha_agents::inventory::InventoryHelper,
    open: bool,
) -> Column<'static, Msg> {
    let mut meta = helper.kind.clone();
    if !helper.model.is_empty() {
        meta.push_str(&format!(" · {}", helper.model));
    }
    if helper.tokens > 0 {
        meta.push_str(&format!(" · {} tokens", helper.tokens));
    }
    let tone = match helper.status.as_str() {
        "running" => Tone::Accent,
        "done" => Tone::Done,
        "failed" => Tone::Error,
        _ => Tone::Muted,
    };
    let mut content = column![ui::list_row(look, helper.label.clone())
        .meta(meta)
        .secondary(helper.activity.clone())
        .trailing(ui::chip(look, tone, helper.status.clone()).size(ui::ChipSize::Sm))
        .on_press(Msg::ToggleWorker(helper.id.clone()))]
    .spacing(ui::tokens::SP1);
    if open {
        for activity in &helper.recent {
            content = content.push(ui::tc(look, Role::Body, Ink::Text, activity.clone()));
        }
        if !helper.result.is_empty() {
            content = content.push(ui::tc(look, Role::Body, Ink::Text2, helper.result.clone()));
        }
    }
    content
}

fn inventory_sections(
    look: &Look,
    state: &SessionState,
    fallback_todo: Option<&dawsha_chat::todo::Progress>,
) -> Column<'static, Msg> {
    let mut sections = Column::new().spacing(ui::tokens::SP4);
    if let Some(error) = &state.inventory_error {
        sections = sections.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    let mut plan = column![heading(look, "To-dos")].spacing(ui::tokens::SP2);
    if state.inventory.plan.is_empty() {
        let summary = fallback_todo.map_or_else(
            || "This chat has no to-do list yet.".to_string(),
            |todo| format!("To-dos {}/{} · {}", todo.done, todo.total, todo.current),
        );
        plan = plan.push(ui::empty_line(look, summary));
    } else {
        for step in &state.inventory.plan {
            let tone = if step.status == "completed" {
                Tone::Done
            } else if step.status == "in_progress" {
                Tone::Accent
            } else {
                Tone::Muted
            };
            plan = plan.push(
                ui::list_row(look, step.label.clone())
                    .trailing(ui::chip(look, tone, step.status.clone()).size(ui::ChipSize::Sm)),
            );
        }
    }
    sections = sections.push(plan);
    sections = sections.push(workers_section(look, state));
    sections = sections.push(commands_section(look, &state.inventory.commands));
    sections = sections.push(connector_counts(look, &state.inventory.connectors));
    if !state.inventory.failed_servers.is_empty() {
        sections = sections.push(failed_server_rows(look, &state.inventory.failed_servers));
    }
    sections = sections.push(named_counts(
        look,
        "Skills",
        &state
            .inventory
            .skills
            .iter()
            .map(|entry| (entry.name.clone(), entry.uses))
            .collect::<Vec<_>>(),
    ));
    let mut pulls = column![heading(look, "Pull requests")].spacing(ui::tokens::SP2);
    if state.inventory.pulls.is_empty() {
        pulls = pulls.push(ui::empty_line(
            look,
            "Pull requests used by this chat show up here.",
        ));
    } else {
        for request in &state.inventory.pulls {
            let mut row = ui::list_row(
                look,
                if request.title.is_empty() {
                    request.url.clone()
                } else {
                    request.title.clone()
                },
            )
            .trailing(ui::chip(look, Tone::Muted, request.state.clone()).size(ui::ChipSize::Sm));
            if !request.title.is_empty() {
                row = row.secondary(request.url.clone());
            }
            pulls = pulls.push(row);
        }
    }
    sections = sections.push(pulls);
    let totals = state.inventory.totals();
    let (completed_todos, todos) = if state.inventory.plan.is_empty() {
        fallback_todo.map_or((0, 0), |todo| (todo.done, todo.total))
    } else {
        (totals.completed_todos, totals.todos)
    };
    let summary = format!(
        "{completed_todos}/{todos} to-dos · {} helpers · {} files · {} commands · {} connector calls · {} skill uses · {} pull requests",
        state.workers.len()
            + state
                .inventory
                .helpers
                .iter()
                .filter(|helper| !state.workers.iter().any(|worker| worker.id == helper.id))
                .count(),
        state.outputs.len() + state.inventory.files_read.len() + state.inventory.generated_files.len(),
        totals.commands,
        totals.connector_calls,
        totals.skill_uses,
        totals.pull_requests,
    );
    sections.push(
        column![heading(look, "Totals"), ui::empty_line(look, summary)].spacing(ui::tokens::SP2),
    )
}

fn commands_section(
    look: &Look,
    commands: &dawsha_agents::inventory::CommandSummary,
) -> Column<'static, Msg> {
    let mut section = column![heading(look, "Commands")].spacing(ui::tokens::SP2);
    if commands.count == 0 {
        return section.push(ui::empty_line(
            look,
            "Background commands run by this chat show up here.",
        ));
    }
    let summary = if commands.failed == 0 {
        format!("{} commands", commands.count)
    } else {
        format!("{} commands · {} failed", commands.count, commands.failed)
    };
    section = section.push(ui::tc(look, Role::Secondary, Ink::Text3, summary));
    for command in commands.recent.iter().take(12) {
        let mut meta = command.text.clone();
        if command.by_helper {
            meta.push_str(" · helper");
        }
        let mut row = ui::list_row(
            look,
            if command.description.is_empty() {
                command.text.clone()
            } else {
                command.description.clone()
            },
        )
        .meta(meta);
        if command.failed {
            row = row.trailing(ui::chip(look, Tone::Error, "failed").size(ui::ChipSize::Sm));
        }
        section = section.push(row);
    }
    if commands.count > commands.recent.len() {
        section = section.push(ui::empty_line(
            look,
            format!("{} older commands", commands.count - commands.recent.len()),
        ));
    }
    section
}

fn connector_counts(
    look: &Look,
    entries: &[dawsha_agents::inventory::ConnectorUse],
) -> Column<'static, Msg> {
    let mut section = column![heading(look, "Connectors")].spacing(ui::tokens::SP2);
    if entries.is_empty() {
        return section.push(ui::empty_line(
            look,
            "Connectors used by this chat show up here.",
        ));
    }
    for entry in entries {
        let summary = if entry.failed > 0 {
            format!("{} calls · {} failed", entry.calls, entry.failed)
        } else {
            format!("{} calls", entry.calls)
        };
        let mut connector =
            column![ui::list_row(look, entry.name.clone()).meta(summary)].spacing(ui::tokens::SP1);
        for call in entry.recent.iter().rev().take(10).rev() {
            let mut row = ui::list_row(look, call.tool.clone());
            if !call.summary.is_empty() {
                row = row.secondary(call.summary.clone());
            }
            if call.by_helper {
                row = row.meta("helper");
            }
            if call.failed {
                row = row.trailing(ui::chip(look, Tone::Error, "failed").size(ui::ChipSize::Sm));
            }
            connector = connector.push(row);
        }
        section = section.push(connector);
    }
    section
}

fn failed_server_rows(
    look: &Look,
    servers: &[dawsha_agents::inventory::FailedServer],
) -> Column<'static, Msg> {
    let mut section = column![heading(look, "Unavailable connectors")].spacing(ui::tokens::SP2);
    for server in servers {
        let mut row = ui::list_row(look, server.name.clone())
            .trailing(ui::chip(look, Tone::Error, "offline").size(ui::ChipSize::Sm));
        if !server.error.is_empty() {
            row = row.secondary(server.error.clone());
        }
        section = section.push(row);
    }
    section
}

fn named_counts(
    look: &Look,
    title: &'static str,
    entries: &[(String, usize)],
) -> Column<'static, Msg> {
    let mut section = column![heading(look, title)].spacing(ui::tokens::SP2);
    if entries.is_empty() {
        let empty = if title == "Connectors" {
            "Connectors used by this chat show up here."
        } else {
            "Skills used by this chat show up here."
        };
        return section.push(ui::empty_line(look, empty));
    }
    for (name, count) in entries {
        section = section.push(ui::list_row(look, name.clone()).meta(count.to_string()));
    }
    section
}

fn worker_row(look: &Look, worker: &WorkerRow, open: bool) -> Element<'static, Msg> {
    let agent = match worker.agent {
        dawsha_agents::workers::AgentKind::Claude => "Claude",
        dawsha_agents::workers::AgentKind::Codex => "Codex",
    };
    let state = match worker.state {
        WorkerState::Running => "Running",
        WorkerState::Done => "Done",
        WorkerState::Stopped => "Stopped",
        WorkerState::Failed => "Failed",
    };
    #[allow(clippy::map_or_identity)]
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(worker.started_at_ms, |duration| {
            i64::try_from(duration.as_millis()).map_or(i64::MAX, |value| value)
        });
    let end = if worker.ended_at_ms > 0 {
        worker.ended_at_ms
    } else {
        now
    };
    #[allow(clippy::map_or_identity)]
    let seconds =
        u64::try_from(end.saturating_sub(worker.started_at_ms) / 1000).map_or(0, |value| value);
    let elapsed = elapsed_text(seconds);
    let tokens = worker.tokens.to_string();
    let mut meta = format!("{agent} · {elapsed}");
    if !worker.model.is_empty() {
        meta.push_str(&format!(" · {}", worker.model));
    }
    if worker.tokens > 0 {
        meta.push_str(&format!(" · {tokens} tokens"));
    }
    let mut row = ui::list_row(look, worker.title.clone())
        .meta(meta)
        .trailing(ui::chip(look, worker_tone(worker.state), state).size(ui::ChipSize::Sm))
        .on_press(Msg::ToggleWorker(worker.id.clone()));
    if !worker.activity.is_empty() {
        row = row.secondary(worker.activity.clone());
    }
    let mut content: Column<'static, Msg> = column![row].spacing(ui::tokens::SP1);
    if open {
        if !worker.model.is_empty() {
            content = content.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("Model: {}", worker.model),
            ));
        }
        for activity in worker.recent.iter().rev().take(6).rev() {
            content = content.push(ui::tc(look, Role::Body, Ink::Text, activity.clone()));
        }
        if !worker.result.is_empty() {
            content = content.push(ui::tc(look, Role::Body, Ink::Text2, worker.result.clone()));
        }
    }
    content.into()
}

fn worker_tone(state: WorkerState) -> Tone {
    match state {
        WorkerState::Running => Tone::Accent,
        WorkerState::Done => Tone::Done,
        WorkerState::Stopped => Tone::Muted,
        WorkerState::Failed => Tone::Error,
    }
}

fn elapsed_text(seconds: u64) -> String {
    let minutes = seconds / 60;
    let hours = minutes / 60;
    if hours > 0 {
        format!("{hours}h {}m", minutes % 60)
    } else if minutes > 0 {
        format!("{minutes}m {}s", seconds % 60)
    } else {
        format!("{seconds}s")
    }
}

fn outputs_section(
    look: &Look,
    state: &SessionState,
    title: &'static str,
    read_files: &[String],
    generated_files: &[dawsha_agents::inventory::GeneratedFile],
) -> Column<'static, Msg> {
    let mut section = column![heading(look, title)].spacing(2);
    if state.outputs.is_empty() && read_files.is_empty() && generated_files.is_empty() {
        let line = if state.loaded {
            EMPTY_OUTPUTS
        } else {
            READING_OUTPUTS
        };
        return section.push(ui::empty_line(look, line));
    }
    for output in &state.outputs {
        section = section.push(output_row(look, output));
    }
    for path in read_files {
        section = section.push(
            ui::list_row(look, dawsha_timeline::timeline::basename(path).to_string())
                .secondary(path.clone())
                .trailing(ui::chip(look, Tone::Muted, "read").size(ui::ChipSize::Sm)),
        );
    }
    for file in generated_files {
        section = section.push(
            ui::list_row(
                look,
                dawsha_timeline::timeline::basename(&file.path).to_string(),
            )
            .secondary(file.path.clone())
            .trailing(
                ui::chip(
                    look,
                    Tone::Muted,
                    if file.created { "created" } else { "changed" },
                )
                .size(ui::ChipSize::Sm),
            ),
        );
    }
    section
}

fn output_row(look: &Look, output: &SessionOutput) -> Element<'static, Msg> {
    let mut item = ui::list_row(look, output.name.clone())
        .lead(Lead::Icon(icons::FILE))
        .trailing(ui::chip(look, Tone::Muted, output.kind.label()).size(ui::ChipSize::Sm));
    if !output.folder.is_empty() {
        item = item.secondary(output.folder.clone());
    }
    item.into()
}

fn heading(look: &Look, title: &'static str) -> Element<'static, Msg> {
    ui::t(look, Role::SectionTitle, title).into()
}
