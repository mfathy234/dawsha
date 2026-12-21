//! The Files screen's process picker, live counters, traces and heap comparisons.

use super::widgets::{control, danger, primary};
use crate::app::Msg;
use crate::files_ui::ProfilerState;
use crate::theme::Palette;
use iced::widget::{button, column, row, scrollable, text, Space};
use iced::{Element, Length, Padding};

/// Draws profiler status and the available process and result controls.
pub(super) fn profiler_view(state: &ProfilerState, p: Palette) -> Element<'static, Msg> {
    let mut body = column![
        text("Profiler").size(16),
        button(text("Refresh status and processes").size(12))
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, s| primary(p, s))
            .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerRefresh)),
        row![
            button(text("Install dotnet-trace").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerInstall(
                    dawsha_profiler::model::ProfilerToolName::DotnetTrace
                ))),
            button(text("Install dotnet-counters").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerInstall(
                    dawsha_profiler::model::ProfilerToolName::DotnetCounters
                ))),
            button(text("Install dotnet-gcdump").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerInstall(
                    dawsha_profiler::model::ProfilerToolName::DotnetGcdump
                ))),
        ]
        .spacing(6)
        .wrap(),
    ];
    if let Some(status) = &state.status {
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
        if let Some(recording) = &status.recording {
            body = body.push(
                text(format!(
                    "Recording {} (pid {})",
                    recording.name, recording.pid
                ))
                .size(12),
            );
        }
    } else {
        body = body.push(
            text("Profiler status has not been checked.")
                .size(12)
                .color(p.text2),
        );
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
        let selected = state.selected_pid == Some(process.pid);
        body = body.push(
            button(
                text(format!(
                    "{}{}  (pid {})",
                    if selected { "● " } else { "" },
                    process.name,
                    process.pid
                ))
                .size(12),
            )
            .padding(Padding::from([4.0, 10.0]))
            .style(move |_, status| control(p, status, selected))
            .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerSelect(
                process.pid,
            ))),
        );
    }
    body = body.push(
        row![
            button(text("Start counters").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| primary(p, s))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerCountersStart)),
            button(text("Stop counters").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| danger(p, s))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerCountersStop)),
            button(text("Record trace").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerRecordStart)),
            button(text("Stop recording").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| danger(p, s))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerRecordStop)),
            button(text("Cancel recording").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerRecordCancel)),
        ]
        .spacing(6)
        .wrap(),
    );
    body = body
        .push(text("Live counters · refreshed every second while this panel is shown").size(13));
    if state.counter_samples.is_empty() {
        body = body.push(text("No counter samples yet.").size(11).color(p.text2));
    }
    for sample in state.counter_samples.iter().rev().take(10).rev() {
        body = body.push(
            text(format!(
                "#{}  CPU {}% · Memory {} MB · Alloc {} MB/s · GC {}/{}/{}",
                sample.seq,
                value(sample.cpu),
                value(sample.memory),
                value(sample.alloc),
                value(sample.gc0),
                value(sample.gc1),
                value(sample.gc2)
            ))
            .size(11),
        );
    }
    body = body.push(text("Traces").size(14));
    for trace in &state.traces {
        body = body.push(
            row![
                button(text(format!("{} · {} bytes", trace.label, trace.bytes)).size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerOpenTrace(
                        trace.id.clone()
                    ))),
                button(text("Export trace").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerExport(
                        trace.id.clone(),
                        false
                    ))),
                button(text("Export hot paths").size(12))
                    .padding(Padding::from([4.0, 10.0]))
                    .style(move |_, s| control(p, s, false))
                    .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerExport(
                        trace.id.clone(),
                        true
                    ))),
            ]
            .spacing(6)
            .wrap(),
        );
    }
    if let Some(id) = &state.opened_trace {
        body = body.push(text(format!("Flame chart · trace {id}")).size(13));
        body = body.push(super::files_profiler_chart::chart(state));
        if let Some((frame, milliseconds)) = &state.hovered_frame {
            body = body.push(
                text(format!("{frame} · {milliseconds:.2} ms total"))
                    .size(11)
                    .color(p.text2),
            );
        }
        for path in state.hot_paths.iter().take(40) {
            body = body.push(text(path.clone()).size(11));
        }
    }
    body = body.push(
        row![
            text("Heap snapshots").size(14),
            Space::new().width(Length::Fill),
            button(text("Take snapshot").size(12))
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| primary(p, s))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerHeapTake)),
        ]
        .spacing(6)
        .wrap(),
    );
    for (index, heap) in state.heaps.iter().enumerate() {
        body = body.push(
            text(format!(
                "{} · {:.1} MB · pid {}",
                heap.label, heap.megabytes, heap.pid
            ))
            .size(12),
        );
        if let Some(before) = index
            .checked_sub(1)
            .and_then(|previous| state.heaps.get(previous))
        {
            body = body.push(
                button(
                    text(format!(
                        "Diff with previous: {} → {}",
                        before.label, heap.label
                    ))
                    .size(10),
                )
                .padding(Padding::from([4.0, 10.0]))
                .style(move |_, s| control(p, s, false))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::ProfilerHeapDiff(
                    before.id.clone(),
                    heap.id.clone(),
                ))),
            );
        }
    }
    if let Some(diff) = &state.heap_diff {
        body = body.push(
            text(format!(
                "Heap change: {} bytes · {} objects added",
                diff.bytes_delta, diff.objects_added
            ))
            .size(12),
        );
        for item in diff.rows.iter().take(30) {
            body = body.push(
                text(format!(
                    "{} · {:+} bytes · {:+} objects",
                    item.name, item.bytes_delta, item.count_delta
                ))
                .size(11),
            );
        }
    }
    scrollable(body.spacing(7).padding(8))
        .height(Length::Fill)
        .into()
}

fn value(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_owned(), |number| format!("{number:.1}"))
}
