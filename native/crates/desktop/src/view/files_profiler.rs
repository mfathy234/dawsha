//! The Files screen's process picker, live counters, traces and heap comparisons.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, ProfilerState};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

/// Draws profiler status and the available process and result controls.
pub(super) fn profiler_view(state: &ProfilerState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut body = column![
        ui::page_header(
            &look,
            "Profiler",
            None,
            vec![
                ui::btn(&look, Kind::Primary, "Refresh status and processes")
                    .size(Size::Sm)
                    .on_press(Msg::Files(FilesMsg::ProfilerRefresh))
                    .into()
            ]
        ),
        install_tools(&look),
    ]
    .spacing(ui::tokens::SP4);
    if let Some(status) = &state.status {
        let label = if status.dotnet {
            ".NET is available"
        } else {
            ".NET was not found"
        };
        body = body.push(ui::chip(
            &look,
            if status.dotnet {
                ui::Tone::Done
            } else {
                ui::Tone::Error
            },
            label,
        ));
        for (tool, installed) in &status.tools {
            body = body.push(
                ui::list_row(
                    &look,
                    format!(
                        "{}: {}",
                        tool.as_str(),
                        if *installed {
                            "Installed"
                        } else {
                            "Not installed"
                        }
                    ),
                )
                .light(),
            );
        }
        if let Some(recording) = &status.recording {
            body = body.push(ui::chip(
                &look,
                ui::Tone::Needs,
                format!("Recording {} (pid {})", recording.name, recording.pid),
            ));
        }
    } else {
        body = body.push(ui::empty_line(
            &look,
            "Profiler status has not been checked.",
        ));
    }
    if let Some(message) = &state.message {
        body = body.push(ui::callout(
            &look,
            ui::Severity::Error,
            message.clone(),
            None,
        ));
    }
    body = body.push(processes(state, &look));
    body = body.push(ask_agent(state, &look));
    body = body.push(
        row![
            ui::btn(&look, Kind::Primary, "Start counters")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::ProfilerCountersStart)),
            ui::btn(&look, Kind::Danger, "Stop counters")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::ProfilerCountersStop)),
            ui::btn(&look, Kind::Default, "Record trace")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::ProfilerRecordStart)),
            ui::btn(&look, Kind::Danger, "Stop recording")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::ProfilerRecordStop)),
            ui::btn(&look, Kind::Default, "Cancel recording")
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::ProfilerRecordCancel)),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    );
    body = body.push(counters(state, &look));
    body = body.push(traces(state, &look));
    body = body.push(heaps(state, &look));
    ui::page(&look, body)
}

/// Disabled until a trace with hot spots or a heap comparison with growth is on screen.
fn ask_agent<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let has_data = state.flame.as_ref().is_some_and(|f| !f.hot.is_empty())
        || state.heap_diff.as_ref().is_some_and(|diff| {
            diff.rows
                .iter()
                .any(|row| row.bytes_delta > 0 || row.count_delta > 0)
        });
    let ask = ui::btn(look, Kind::Default, "Ask agent")
        .size(Size::Sm)
        .on_press_maybe(has_data.then_some(Msg::Files(FilesMsg::ProfilerAsk)));
    row![ui::tip_on(
        look,
        ask,
        "Add what is on screen to a session prompt".to_owned()
    )]
    .into()
}

fn install_tools(look: &Look) -> Element<'static, Msg> {
    let tools = [
        (
            "Install dotnet-trace",
            dawsha_profiler::model::ProfilerToolName::DotnetTrace,
        ),
        (
            "Install dotnet-counters",
            dawsha_profiler::model::ProfilerToolName::DotnetCounters,
        ),
        (
            "Install dotnet-gcdump",
            dawsha_profiler::model::ProfilerToolName::DotnetGcdump,
        ),
    ];
    let mut items = row![].spacing(ui::tokens::SP2);
    for (label, tool) in tools {
        items = items.push(
            ui::btn(look, Kind::Default, label)
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::ProfilerInstall(tool))),
        );
    }
    items.wrap().into()
}

fn processes<'a>(state: &'a ProfilerState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    if state.processes.is_empty() {
        rows = rows.push(ui::empty_line(
            look,
            "No running .NET processes were found.",
        ));
    }
    for process in &state.processes {
        rows = rows.push(
            ui::list_row(look, process.name.clone())
                .meta(format!("pid {}", process.pid))
                .selected(state.selected_pid == Some(process.pid))
                .on_press(Msg::Files(FilesMsg::ProfilerSelect(process.pid))),
        );
    }
    ui::section(look, "Processes", None, rows)
}

fn counters(state: &ProfilerState, look: &Look) -> Element<'static, Msg> {
    let mut rows = column![ui::tc(
        look,
        Role::Secondary,
        Ink::Text2,
        "Live counters · refreshed every second while this panel is shown"
    )]
    .spacing(ui::tokens::SP1);
    if state.counter_samples.is_empty() {
        rows = rows.push(ui::empty_line(look, "No counter samples yet."));
    }
    for sample in state.counter_samples.iter().rev().take(10).rev() {
        rows = rows.push(
            ui::list_row(
                look,
                format!(
                    "#{}  CPU {}% · Memory {} MB · Alloc {} MB/s · GC {}/{}/{}",
                    sample.seq,
                    value(sample.cpu),
                    value(sample.memory),
                    value(sample.alloc),
                    value(sample.gc0),
                    value(sample.gc1),
                    value(sample.gc2)
                ),
            )
            .light(),
        );
    }
    ui::section(look, "Live counters", None, rows)
}

fn traces<'a>(state: &'a ProfilerState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    if state.traces.is_empty() {
        rows = rows.push(ui::empty_line(look, "Recorded traces will appear here."));
    }
    for trace in &state.traces {
        rows = rows.push(
            row![
                ui::list_row(look, format!("{} · {} bytes", trace.label, trace.bytes))
                    .on_press(Msg::Files(FilesMsg::ProfilerOpenTrace(trace.id.clone()))),
                ui::btn(look, Kind::Default, "Export trace")
                    .size(Size::Sm)
                    .on_press(Msg::Files(FilesMsg::ProfilerExport(
                        trace.id.clone(),
                        false
                    ))),
                ui::btn(look, Kind::Default, "Export hot paths")
                    .size(Size::Sm)
                    .on_press(Msg::Files(FilesMsg::ProfilerExport(trace.id.clone(), true))),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
    }
    if let Some(id) = &state.opened_trace {
        rows = rows.push(ui::section(
            look,
            format!("Flame chart · trace {id}"),
            None,
            super::files_profiler_chart::chart(state, look),
        ));
        if let Some((frame, milliseconds)) = &state.hovered_frame {
            rows = rows.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                format!("{frame} · {milliseconds:.2} ms total"),
            ));
        }
        for path in state.hot_paths.iter().take(40) {
            rows = rows.push(ui::list_row(look, path.clone()).light());
        }
    }
    ui::section(look, "Traces", None, rows)
}

fn heaps<'a>(state: &'a ProfilerState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    for (index, heap) in state.heaps.iter().enumerate() {
        rows = rows.push(
            ui::list_row(look, format!("{} · {:.1} MB", heap.label, heap.megabytes))
                .meta(format!("pid {}", heap.pid))
                .light(),
        );
        if let Some(before) = index
            .checked_sub(1)
            .and_then(|previous| state.heaps.get(previous))
        {
            rows = rows.push(
                ui::btn(
                    look,
                    Kind::Default,
                    format!("Diff with previous: {} → {}", before.label, heap.label),
                )
                .size(Size::Sm)
                .on_press(Msg::Files(FilesMsg::ProfilerHeapDiff(
                    before.id.clone(),
                    heap.id.clone(),
                ))),
            );
        }
    }
    if let Some(diff) = &state.heap_diff {
        rows = rows.push(ui::chip(
            look,
            ui::Tone::Neutral,
            format!(
                "Heap change: {} bytes · {} objects added",
                diff.bytes_delta, diff.objects_added
            ),
        ));
        for item in diff.rows.iter().take(30) {
            rows = rows.push(
                ui::list_row(
                    look,
                    format!(
                        "{} · {:+} bytes · {:+} objects",
                        item.name, item.bytes_delta, item.count_delta
                    ),
                )
                .light(),
            );
        }
    }
    let head = row![
        ui::tc(look, Role::SectionTitle, Ink::Text, "Heap snapshots"),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Primary, "Take snapshot")
            .size(Size::Sm)
            .on_press(Msg::Files(FilesMsg::ProfilerHeapTake))
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    column![head, ui::section(look, "", None, rows)]
        .spacing(ui::tokens::SP2)
        .into()
}

fn value(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_owned(), |number| format!("{number:.1}"))
}
