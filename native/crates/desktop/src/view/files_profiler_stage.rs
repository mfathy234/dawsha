//! The profiler's document over the editor: its head, views, recording card and questions.

use super::files_profiler::{clock, grouped};
use super::files_profiler_results as results;
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, ProfilerConfirm, ProfilerState, ProfilerTab, ProfilerWork};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

/// The width under which the export button moves under the view switch.
const ONE_LINE: f32 = 500.0;
const RECORD_CARD: f32 = 540.0;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// Draws the open view of the profiler.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.files.profiler;
    let surface = p.surface;
    let body = iced::widget::responsive(move |size| {
        let pad = if size.width <= 860.0 {
            ui::tokens::SP4
        } else {
            ui::tokens::SP6
        };
        let width = size.width - pad * 2.0;
        let mut page = column![head(state, &look)].spacing(ui::tokens::SP3);
        let recording = state.status.as_ref().and_then(|s| s.recording.as_ref());
        if recording.is_none() {
            page = page.push(views(state, &look, width));
        }
        if let Some(message) = message(state) {
            page = page.push(ui::tc(&look, Role::Secondary, Ink::Text3, message));
        }
        page = match recording {
            Some(recording) => page.push(recording_card(state, recording, &look)),
            None => page.push(match state.stage.unwrap_or(ProfilerTab::Counters) {
                ProfilerTab::Counters => results::counters(state, &look),
                ProfilerTab::Flame => results::flame(state, &look),
                ProfilerTab::Hot => results::hot(state, &look, width),
                ProfilerTab::Heap => super::files_profiler_heap::heap(state, &look, width),
            }),
        };
        ui::scroll(
            &look,
            container(page)
                .padding(Padding {
                    top: ui::tokens::SP5,
                    right: pad,
                    bottom: ui::tokens::SP7,
                    left: pad,
                })
                .max_width(1200.0),
        )
    });
    ui::on_escape(
        ui::region(surface, body)
            .width(Length::Fill)
            .height(Length::Fill),
        act(FilesMsg::ProfilerStage(None)),
    )
}

fn open_trace(state: &ProfilerState) -> Option<&dawsha_profiler::model::TraceInfo> {
    state
        .traces
        .iter()
        .find(|trace| Some(&trace.id) == state.opened_trace.as_ref())
}

fn head<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let recording = state.status.as_ref().and_then(|s| s.recording.as_ref());
    let open = open_trace(state);
    let title = match (recording, open) {
        (_, Some(trace)) => format!("Trace {}", clock(trace.at)),
        (Some(_), None) => "Recording".to_owned(),
        _ => "Profiler".to_owned(),
    };
    let sub = if let Some(recording) = recording {
        format!(
            "{}. Sampling the CPU. Use the app as normal, then stop.",
            recording.name
        )
    } else if let Some(trace) = open {
        let mut text = trace
            .duration_ms
            .map_or_else(String::new, |ms| format!("{:.1} s of ", ms / 1000.0));
        text.push_str(&trace.label);
        if let Some(samples) = trace.samples {
            text.push_str(&format!(", {} samples", grouped(samples)));
        }
        text.push('.');
        text
    } else {
        state.selected().map_or_else(
            || "Pick a .NET process in the left column.".to_owned(),
            |process| format!("{}, PID {}.", process.name, process.pid),
        )
    };
    let titles = column![
        ui::t(look, Role::DialogTitle, title),
        ui::tc(look, Role::Secondary, Ink::Text3, sub)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(ui::tokens::SP1)
    .width(Length::Fill);
    let mut bar = row![titles].spacing(ui::tokens::SP3);
    let tab = state.stage.unwrap_or(ProfilerTab::Counters);
    if tab != ProfilerTab::Counters {
        let has_data = if tab == ProfilerTab::Heap {
            state.heap_diff.as_ref().is_some_and(|diff| {
                diff.rows
                    .iter()
                    .any(|row| row.bytes_delta > 0 || row.count_delta > 0)
            })
        } else {
            state.flame.as_ref().is_some_and(|f| !f.hot.is_empty())
        };
        let ask = ui::btn(look, Kind::Default, "Ask agent")
            .size(Size::Sm)
            .on_press_maybe(has_data.then(|| act(FilesMsg::ProfilerAsk)));
        bar = bar.push(ui::tip_on(
            look,
            ask,
            "Add what is on screen to a session prompt",
        ));
    }
    bar.push(
        ui::btn(look, Kind::Default, "Close")
            .size(Size::Sm)
            .on_press(act(FilesMsg::ProfilerStage(None))),
    )
    .into()
}

fn views<'a>(state: &ProfilerState, look: &Look, width: f32) -> Element<'a, Msg> {
    let current = state.stage.unwrap_or(ProfilerTab::Counters);
    let tabs = ui::segmented(
        look,
        ui::SegStyle::Quiet,
        false,
        [
            (ProfilerTab::Counters, "Counters"),
            (ProfilerTab::Flame, "Flame graph"),
            (ProfilerTab::Hot, "Hot spots"),
            (ProfilerTab::Heap, "Heap diff"),
        ]
        .into_iter()
        .map(|(tab, label)| {
            ui::segment(
                label,
                current == tab,
                act(FilesMsg::ProfilerStage(Some(tab))),
            )
        })
        .collect(),
    );
    let export = state
        .opened_trace
        .as_ref()
        .filter(|_| matches!(current, ProfilerTab::Flame | ProfilerTab::Hot))
        .map(|id| {
            let hot = current == ProfilerTab::Hot;
            ui::btn(
                look,
                Kind::Default,
                if hot {
                    "Export hot spots"
                } else {
                    "Export trace"
                },
            )
            .size(Size::Sm)
            .on_press(act(FilesMsg::ProfilerExport(id.clone(), hot)))
        });
    match export {
        Some(export) if width >= ONE_LINE => row![tabs, Space::new().width(Length::Fill), export]
            .align_y(iced::Alignment::Center)
            .into(),
        Some(export) => column![tabs, export].spacing(ui::tokens::SP2).into(),
        None => tabs,
    }
}

fn message(state: &ProfilerState) -> Option<String> {
    if let Some(message) = &state.message {
        return Some(message.clone());
    }
    let traced = matches!(state.stage, Some(ProfilerTab::Flame | ProfilerTab::Hot));
    (traced && state.traces.is_empty())
        .then(|| "No trace yet. Pick a process and press Record CPU.".to_owned())
}

fn recording_card<'a>(
    state: &ProfilerState,
    recording: &dawsha_profiler::model::RecordingInfo,
    look: &Look,
) -> Element<'a, Msg> {
    let seconds = (chrono::Utc::now().timestamp_millis() - recording.started_at).max(0) / 1000;
    let stopping = state.work == Some(ProfilerWork::Stop);
    let card = column![
        results::figure(
            look,
            "Elapsed",
            format!("{:02}:{:02}", seconds / 60, seconds % 60),
            Ink::Text
        ),
        ui::tc(
            look,
            Role::Label,
            Ink::Danger,
            format!("Recording {}", recording.name)
        ),
        row![
            ui::btn(look, Kind::Primary, "Stop and open trace")
                .size(Size::Sm)
                .on_press_maybe((!stopping).then(|| act(FilesMsg::ProfilerRecordStop))),
            ui::btn(look, Kind::Default, "Discard")
                .size(Size::Sm)
                .on_press_maybe((!stopping).then(|| act(FilesMsg::ProfilerRecordCancel))),
        ]
        .spacing(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP3);
    container(ui::tile(look, ui::Tile::Well, card).width(Length::Fill))
        .max_width(RECORD_CARD)
        .into()
}

/// Lays the profiler's question over the screen while one waits.
pub(super) fn with_confirm<'a>(
    state: &ProfilerState,
    look: &Look,
    screen: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let Some(confirm) = state.confirm else {
        return screen;
    };
    let no = act(FilesMsg::ProfilerConfirm(false));
    let yes = act(FilesMsg::ProfilerConfirm(true));
    let dialog = match confirm {
        ProfilerConfirm::Discard => {
            let name = state
                .status
                .as_ref()
                .and_then(|status| status.recording.as_ref())
                .map_or_else(
                    || "the process".to_owned(),
                    |recording| recording.name.clone(),
                );
            ui::confirm(
                look,
                ui::Verb::Discard,
                "recording",
                &name,
                "is being recorded. The CPU samples recorded so far are deleted and no trace is saved.",
                yes,
                no.clone(),
            )
        }
        ProfilerConfirm::Install(tool) => {
            let name = tool.as_str();
            ui::dialog_frame(
                look,
                format!("Install {name}?"),
                ui::tc(
                    look,
                    Role::Body,
                    Ink::Text2,
                    format!(
                        "This runs \"dotnet tool install -g {name}\" and adds {name} to your user profile."
                    ),
                )
                .into(),
                vec![
                    ui::btn(look, Kind::Default, "Cancel")
                        .on_press(no.clone())
                        .into(),
                    ui::btn(look, Kind::Primary, format!("Install {name}"))
                        .on_press(yes)
                        .into(),
                ],
            )
        }
    };
    ui::modal(look, screen, dialog, no)
}
