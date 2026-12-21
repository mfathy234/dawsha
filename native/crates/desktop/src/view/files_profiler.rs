//! The Files screen's .NET profiler status and captured traces and heap snapshots.

use crate::app::Msg;
use crate::files_ui::ProfilerState;
use crate::theme::Palette;
use iced::widget::{button, column, row, scrollable, text};
use iced::{Element, Length};

/// Draws installed-tool status, available processes and profiler results.
pub(super) fn profiler_view(state: &ProfilerState, p: Palette) -> Element<'static, Msg> {
    let mut body = column![
        text("Profiler").size(16),
        button(text("Refresh status and processes").size(12))
            .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerRefresh)),
        row![
            button(text("Install dotnet-trace").size(11)).on_press(Msg::Files(
                crate::files_ui::FilesMsg::ProfilerInstall(
                    dawsha_profiler::model::ProfilerToolName::DotnetTrace
                )
            )),
            button(text("Install dotnet-counters").size(11)).on_press(Msg::Files(
                crate::files_ui::FilesMsg::ProfilerInstall(
                    dawsha_profiler::model::ProfilerToolName::DotnetCounters
                )
            )),
            button(text("Install dotnet-gcdump").size(11)).on_press(Msg::Files(
                crate::files_ui::FilesMsg::ProfilerInstall(
                    dawsha_profiler::model::ProfilerToolName::DotnetGcdump
                )
            )),
        ]
    ];
    match &state.status {
        Some(status) => {
            body = body.push(
                text(if status.dotnet {
                    ".NET is available"
                } else {
                    ".NET was not found"
                })
                .size(12)
                .color(p.text2),
            );
            for (tool, installed) in &status.tools {
                body = body.push(
                    text(format!(
                        "{}: {}",
                        tool.as_str(),
                        if *installed {
                            "Installed"
                        } else {
                            "Not installed"
                        }
                    ))
                    .size(12),
                );
            }
        }
        None => {
            body = body.push(
                text("Profiler status has not been checked.")
                    .size(12)
                    .color(p.text2),
            )
        }
    }
    if let Some(message) = &state.message {
        body = body.push(text(message.clone()).size(12).color(p.err));
    }
    body = body.push(text("Processes").size(14));
    if state.processes.is_empty() {
        body = body.push(
            text("No running .NET processes were found.")
                .size(12)
                .color(p.text2),
        );
    }
    for process in &state.processes {
        body = body.push(
            button(text(format!("{}  (pid {})", process.name, process.pid)).size(12)).on_press(
                Msg::Files(crate::files_ui::FilesMsg::ProfilerSelect(process.pid)),
            ),
        );
    }
    body = body.push(text("Traces").size(14));
    for trace in &state.traces {
        body = body.push(text(format!("{} · {} bytes", trace.label, trace.bytes)).size(12));
    }
    body = body.push(text("Heap snapshots").size(14));
    for heap in &state.heaps {
        body = body.push(text(format!("{} · {:.1} MB", heap.label, heap.megabytes)).size(12));
    }
    scrollable(body.spacing(7).padding(8))
        .height(Length::Fill)
        .into()
}
