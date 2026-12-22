//! The Files screen's profiler column: the process, what can be captured and what was saved.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, ProfilerState, ProfilerTab, ProfilerWork};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use dawsha_profiler::model::{ProfilerProcess, ProfilerToolName};
use iced::widget::{column, container, row};
use iced::{Element, Length};

/// The height of the open process list before it scrolls.
const TARGETS_HEIGHT: f32 = 260.0;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// Draws the column under the project and branch pickers.
pub(super) fn profiler_view(files: &FilesState, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &files.profiler;
    let head = super::files_explorer::loc_head(files, &look);
    let mut body = column![
        ui::t(&look, Role::SectionTitle, "Profiler"),
        target(state, &look),
        ui::btn(&look, Kind::Default, "Refresh")
            .size(Size::Sm)
            .on_press(act(FilesMsg::ProfilerRefresh)),
        actions(state, &look),
    ]
    .spacing(ui::tokens::SP2);
    if state.status.is_none() && state.busy {
        body = body.push(ui::loading(&look, "Looking for .NET tools and processes…"));
    }
    if state.stage.is_none() {
        if let Some(message) = &state.message {
            body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, message.clone()));
        }
    }
    if let Some(notes) = notices(state, &look) {
        body = body.push(notes);
    }
    body = body.push(traces(state, &look)).push(heaps(state, &look));
    let body = container(body)
        .padding(iced::Padding {
            top: ui::tokens::SP3,
            right: ui::tokens::SP1,
            bottom: ui::tokens::SP3,
            left: ui::tokens::SP1,
        })
        .width(Length::Fill);
    column![head, ui::seam(&look), ui::scroll(&look, body)]
        .padding(ui::tokens::SP3)
        .height(Length::Fill)
        .into()
}

fn process_label(process: &ProfilerProcess) -> String {
    let mut label = format!("{} · PID {}", process.name, process.pid);
    if let Some(run) = &process.run {
        label.push_str(&format!(" · {run}"));
    }
    if let Some(port) = process.port {
        label.push_str(&format!(" · :{port}"));
    }
    label
}

fn target<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let none = if state.processes.is_empty() {
        "No .NET process is running"
    } else {
        "Pick a .NET process"
    };
    let trigger = ui::wrap_select(
        look,
        state
            .selected()
            .map_or_else(|| none.to_owned(), process_label),
        state.target_open,
        act(FilesMsg::ProfilerTargetToggle),
    );
    let list = (state.target_open && !state.processes.is_empty()).then(|| {
        let mut rows = column![];
        for process in &state.processes {
            rows = rows.push(ui::block_row(
                look,
                process.name.clone(),
                process_label(process)
                    .trim_start_matches(&process.name)
                    .trim_start_matches(" · ")
                    .to_owned(),
                state.selected_pid == Some(process.pid),
                act(FilesMsg::ProfilerSelect(process.pid)),
            ));
        }
        ui::menu(
            look,
            280.0,
            vec![ui::scroll_fit(look, rows, TARGETS_HEIGHT)],
        )
    });
    ui::anchored_start(trigger, list, act(FilesMsg::ProfilerTargetToggle))
}

fn actions<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let button = |kind, label: String, message: Option<FilesMsg>| {
        ui::btn(look, kind, label)
            .size(Size::Sm)
            .on_press_maybe(message.map(act))
    };
    if let Some(recording) = state.status.as_ref().and_then(|s| s.recording.as_ref()) {
        return button(
            Kind::Primary,
            format!("Recording {}", ui::dialog::shorten(&recording.name, 20)),
            Some(FilesMsg::ProfilerStage(Some(ProfilerTab::Flame))),
        )
        .into();
    }
    let ready = |tool| state.selected().is_some() && state.has_tool(tool) && state.work.is_none();
    let record = ready(ProfilerToolName::DotnetTrace);
    let heap = ready(ProfilerToolName::DotnetGcdump);
    row![
        ui::tip_on(
            look,
            button(
                Kind::Primary,
                "Record CPU".to_owned(),
                record.then_some(FilesMsg::ProfilerRecordStart),
            ),
            if record {
                "Sample the CPU of the picked process"
            } else {
                "Pick a process and install dotnet-trace first"
            },
        ),
        button(
            Kind::Default,
            "Counters".to_owned(),
            Some(FilesMsg::ProfilerStage(Some(ProfilerTab::Counters))),
        ),
        ui::tip_on(
            look,
            button(
                Kind::Default,
                "Heap snapshot".to_owned(),
                heap.then_some(FilesMsg::ProfilerHeapTake),
            ),
            if heap {
                "Take a heap snapshot"
            } else {
                "Pick a process and install dotnet-gcdump first"
            },
        ),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .vertical_spacing(ui::tokens::SP2)
    .into()
}

fn notices<'a>(state: &ProfilerState, look: &Look) -> Option<Element<'a, Msg>> {
    let status = state.status.as_ref()?;
    let note = |text: String| ui::tc(look, Role::Secondary, Ink::Text3, text);
    if !status.dotnet {
        return Some(
            note("The .NET SDK was not found, so there is nothing to profile. Install the SDK from dotnet.microsoft.com and press Refresh.".to_owned())
                .into(),
        );
    }
    let mut list = column![].spacing(ui::tokens::SP3);
    let mut any = false;
    for (tool, installed) in &status.tools {
        if *installed {
            continue;
        }
        any = true;
        let what = match tool {
            ProfilerToolName::DotnetTrace => "It records CPU traces.",
            ProfilerToolName::DotnetCounters => "It feeds the live counters.",
            ProfilerToolName::DotnetGcdump => "It takes heap snapshots.",
        };
        let installing = state.work == Some(ProfilerWork::Install(*tool));
        list = list.push(
            column![
                note(format!("{} is not installed. {what}", tool.as_str())),
                ui::btn(
                    look,
                    Kind::Default,
                    if installing {
                        "Installing…".to_owned()
                    } else {
                        format!("Install {}", tool.as_str())
                    },
                )
                .size(Size::Sm)
                .on_press_maybe(
                    state
                        .work
                        .is_none()
                        .then(|| act(FilesMsg::ProfilerInstall(*tool)))
                ),
            ]
            .spacing(ui::tokens::SP1),
        );
    }
    any.then(|| list.into())
}

fn group<'a>(look: &Look, title: &'static str, rows: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let mut list = column![container(ui::tc(look, Role::Secondary, Ink::Text3, title))
        .padding([ui::tokens::SP1, ui::tokens::SP2])]
    .spacing(2);
    if rows.is_empty() {
        list = list.push(
            container(ui::tc(look, Role::Secondary, Ink::Text3, "None yet"))
                .padding([ui::tokens::SP1, ui::tokens::SP2]),
        );
    }
    for item in rows {
        list = list.push(item);
    }
    list.into()
}

fn traces<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let rows = state
        .traces
        .iter()
        .map(|trace| {
            let mut title = clock(trace.at);
            if let Some(ms) = trace.duration_ms {
                title.push_str(&format!(", {:.1} s", ms / 1000.0));
            }
            let mut detail = format!(
                "{} · {:.1} MB",
                trace.label,
                trace.bytes as f64 / 1_048_576.0
            );
            if let Some(samples) = trace.samples {
                detail.push_str(&format!(" · {} samples", grouped(samples)));
            }
            ui::block_row(
                look,
                title,
                detail,
                state.opened_trace.as_ref() == Some(&trace.id),
                act(FilesMsg::ProfilerPickTrace(trace.id.clone())),
            )
        })
        .collect();
    group(look, "Recent traces", rows)
}

fn heaps<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let rows = state
        .heaps
        .iter()
        .enumerate()
        .map(|(index, heap)| {
            ui::block_row(
                look,
                format!("Snapshot {}", index + 1),
                format!(
                    "{} · {} · {} MB",
                    heap.label,
                    clock(heap.at),
                    heap.megabytes
                ),
                false,
                act(FilesMsg::ProfilerPickHeap(heap.id.clone())),
            )
        })
        .collect();
    group(look, "Heap snapshots", rows)
}

/// The local hour and minute of a time in epoch milliseconds.
pub(super) fn clock(at: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at).map_or_else(String::new, |time| {
        time.with_timezone(&chrono::Local)
            .format("%H:%M")
            .to_string()
    })
}

/// A count with thousands separators.
pub(super) fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
