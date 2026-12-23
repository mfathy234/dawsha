//! The profiler's results: live counters, the flame graph and hot spots.

use super::files_profiler_chart::{chart, Lines};
use crate::app::Msg;
use crate::files_ui::{FilesMsg, HotSort, ProfilerState, COUNTER_POINTS};
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use dawsha_profiler::counters::CounterSample;
use dawsha_profiler::model::ProfilerToolName;
use dawsha_profiler::speedscope::FRAME_KIND_LABELS;
use iced::widget::{column, container, row, text::Wrapping, Space};
use iced::{Alignment, Element, Length};

const PLOT_MIN: f32 = 260.0;
const HOT_ROWS: usize = dawsha_profiler::speedscope::MAX_HOT_SPOTS;

pub(super) fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// A large number under its name.
pub(super) fn figure<'a>(
    look: &Look,
    name: &'static str,
    value: String,
    ink: Ink,
) -> Element<'a, Msg> {
    column![
        ui::tc(look, Role::Secondary, Ink::Text3, name),
        ui::tc(look, Role::PageTitle, ink, value),
    ]
    .spacing(2)
    .into()
}

pub(super) fn muted<'a>(look: &Look, text: impl Into<String>) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text3, text.into()).into()
}

fn amount(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(|| "–".to_owned(), |value| format!("{value:.0}{unit}"))
}

fn counters_note(state: &ProfilerState) -> String {
    if let Some(note) = &state.counters_note {
        note.clone()
    } else if state.selected().is_none() {
        "Pick a process to see live counters.".to_owned()
    } else if state.paused {
        "Paused. Nothing is being collected.".to_owned()
    } else if state.status.is_some() && !state.has_tool(ProfilerToolName::DotnetCounters) {
        "dotnet-counters is not installed.".to_owned()
    } else if state.counters_running {
        "Live from the running app, updated every second.".to_owned()
    } else {
        "Starting the counters…".to_owned()
    }
}

/// Live CPU, working set and GC figures with a minute of history.
pub(super) fn counters<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let samples = &state.counter_samples;
    let last = samples.last();
    let field = |read: fn(&CounterSample) -> Option<f64>| last.and_then(read);
    let cpu = amount(field(|s| s.cpu), "%");
    let memory = amount(field(|s| s.memory), " MB");
    let gen2 = last.map_or_else(
        || "–".to_owned(),
        |_| {
            let sum: f64 = samples.iter().filter_map(|s| s.gc2).sum();
            format!("{sum:.0} / min")
        },
    );
    let gc_now = last.map_or_else(
        || "–".to_owned(),
        |s| {
            format!(
                "{} / {} / {}",
                amount(s.gc0, ""),
                amount(s.gc1, ""),
                amount(s.gc2, "")
            )
        },
    );
    let head = row![
        ui::tc(look, Role::Secondary, Ink::Text3, counters_note(state)).width(Length::Fill),
        ui::btn(
            look,
            Kind::Default,
            if state.paused { "Resume" } else { "Pause" }
        )
        .size(Size::Sm)
        .on_press(act(FilesMsg::ProfilerPause)),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    let figures = row![
        figure(look, "CPU", cpu.clone(), Ink::Text),
        figure(look, "Working set", memory.clone(), Ink::Text),
        figure(look, "Gen 2 GCs", gen2, Ink::Text),
        figure(
            look,
            "Allocations",
            amount(field(|s| s.alloc), " MB/s"),
            Ink::Text
        ),
    ]
    .spacing(ui::tokens::SP7)
    .wrap()
    .vertical_spacing(ui::tokens::SP3);
    let series = |read: fn(&CounterSample) -> Option<f64>| -> Vec<f64> {
        samples.iter().map(|s| read(s).unwrap_or(0.0)).collect()
    };
    let p = look.p;
    let plots = [
        ("CPU", cpu, vec![(series(|s| s.cpu), p.accent)], 10.0, "%"),
        (
            "Working set",
            memory,
            vec![(series(|s| s.memory), p.working)],
            50.0,
            " MB",
        ),
        (
            "GC collections per second",
            gc_now,
            vec![
                (series(|s| s.gc0), p.working),
                (series(|s| s.gc1), p.needs),
                (series(|s| s.gc2), p.accent),
            ],
            2.0,
            "/s",
        ),
    ];
    let look = *look;
    let grid = iced::widget::responsive(move |size| {
        let gap = ui::tokens::SP4;
        let columns = (((size.width + gap) / (PLOT_MIN + gap)) as usize).clamp(1, plots.len());
        let mut grid = column![].spacing(gap);
        for chunk in plots.chunks(columns) {
            let mut line = row![].spacing(gap);
            for (name, value, lines, floor, unit) in chunk {
                let top = lines
                    .iter()
                    .flat_map(|(values, _)| values.iter().copied())
                    .fold(*floor, f64::max)
                    * 1.15;
                let plot = column![
                    row![
                        ui::t(&look, Role::Label, *name),
                        Space::new().width(Length::Fill),
                        ui::t(&look, Role::Label, value.clone()),
                    ]
                    .spacing(ui::tokens::SP2),
                    Lines {
                        series: lines.clone(),
                        ceiling: top,
                        slots: COUNTER_POINTS,
                    }
                    .view(),
                    row![
                        muted(&look, "60 s ago"),
                        Space::new().width(Length::Fill),
                        muted(&look, format!("max {top:.0}{unit}")),
                        Space::new().width(Length::Fill),
                        muted(&look, "now"),
                    ],
                ]
                .spacing(ui::tokens::SP1);
                line = line.push(ui::tile(&look, ui::Tile::Well, plot).width(Length::Fill));
            }
            for _ in chunk.len()..columns {
                line = line.push(Space::new().width(Length::Fill));
            }
            grid = grid.push(line);
        }
        grid.into()
    })
    .height(Length::Shrink);
    column![head, figures, grid].spacing(ui::tokens::SP3).into()
}

/// The opened trace as a flame graph, with its legend and the frame under the pointer.
pub(super) fn flame<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let Some(data) = &state.flame else {
        return muted(
            look,
            "Record CPU or pick a trace to see where the time goes.",
        );
    };
    let p = look.p;
    let mut legend = row![].spacing(ui::tokens::SP3);
    for (label, color) in FRAME_KIND_LABELS
        .iter()
        .zip([p.accent, p.working, p.needs, p.text3])
    {
        legend = legend.push(
            row![
                ui::swatch(color, 10.0, 10.0, 2.0),
                ui::tc(look, Role::Secondary, Ink::Text3, *label)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    let search = ui::field(look, "Search frames", state.flame_search.clone())
        .search()
        .compact()
        .on_input(|words| act(FilesMsg::ProfilerSearch(words)));
    let mut tools = row![
        legend,
        Space::new().width(Length::Fill),
        container(search).width(Length::Fixed(200.0)),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    if state.flame_root != 0 {
        tools = tools.push(
            ui::btn(look, Kind::Default, "Reset zoom")
                .size(Size::Sm)
                .on_press(act(FilesMsg::ProfilerZoom(0))),
        );
    }
    let mut body = column![tools].spacing(ui::tokens::SP2);
    if data.truncated {
        body = body.push(muted(
            look,
            "Small branches are folded to keep this view fast; the hot-spot table still lists the biggest methods.",
        ));
    }
    body.push(chart(state, look))
        .push(detail(state, look))
        .into()
}

/// The picked frame's times and what can be done with it, or the frame under the pointer.
fn detail<'a>(state: &ProfilerState, look: &Look) -> Element<'a, Msg> {
    let picked = state.flame.as_ref().and_then(|data| {
        let node = state.flame_selected?;
        let row = data.rows.get(node)?;
        Some((node, data.names.get(row.0)?, row, data.total_ms))
    });
    let Some((node, name, row_data, total_ms)) = picked else {
        let words = state.hovered_frame.as_ref().map_or_else(
            || "Select a frame to see its time. Double-click or press Enter to zoom in.".to_owned(),
            |(frame, ms)| format!("{frame} · {} total", millis(*ms)),
        );
        return ui::tc(look, Role::Secondary, Ink::Text2, words)
            .wrapping(Wrapping::WordOrGlyph)
            .into();
    };
    let share = if total_ms > 0.0 {
        row_data.2 / total_ms * 100.0
    } else {
        0.0
    };
    let kind = FRAME_KIND_LABELS
        .get(usize::from(row_data.1))
        .copied()
        .unwrap_or("Runtime");
    let words = column![
        ui::t(look, Role::Label, name.clone()).wrapping(Wrapping::WordOrGlyph),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!(
                "{} total · {} self · {share:.1}% of samples · {kind}",
                millis(row_data.2),
                millis(row_data.3)
            )
        ),
    ]
    .spacing(2)
    .width(Length::Fill);
    let mut line = row![
        words,
        ui::btn(look, Kind::Default, "Zoom to frame")
            .size(Size::Sm)
            .on_press(act(FilesMsg::ProfilerZoom(node))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    if row_data.1 == 0 {
        line = line.push(
            ui::btn(look, Kind::Default, "Go to source")
                .size(Size::Sm)
                .on_press(act(FilesMsg::ProfilerFrameSelected(name.clone()))),
        );
    }
    line.into()
}

fn millis(ms: f64) -> String {
    if ms >= 1000.0 {
        format!("{:.2} s", ms / 1000.0)
    } else if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else {
        format!("{ms:.1} ms")
    }
}

pub(super) fn number<'a>(look: &Look, text: String, ink: Ink, width: f32) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Secondary, ink, text).wrapping(Wrapping::None))
        .width(Length::Fixed(width))
        .align_x(iced::alignment::Horizontal::Right)
        .into()
}

pub(super) fn name_cell<'a>(look: &Look, name: &str) -> Element<'a, Msg> {
    ui::t(look, Role::MonoSm, name.to_owned())
        .width(Length::Fill)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// The methods by time, sortable by name, own time and total time.
pub(super) fn hot<'a>(state: &ProfilerState, look: &Look, width: f32) -> Element<'a, Msg> {
    let Some(data) = &state.flame else {
        return Space::new().into();
    };
    let share = width >= 528.0;
    let kind = width >= 828.0;
    let sort = |key, label: &'static str| {
        ui::btn(
            look,
            Kind::Ghost,
            if state.sort == key {
                format!("{label} ↓")
            } else {
                label.to_owned()
            },
        )
        .size(Size::Xs)
        .on_press(act(FilesMsg::ProfilerSort(key)))
    };
    let right = |element: Element<'a, Msg>, width: f32| {
        container(element)
            .width(Length::Fixed(width))
            .align_x(iced::alignment::Horizontal::Right)
    };
    let mut head = row![
        container(sort(HotSort::Name, "Method")).width(Length::Fill),
        right(sort(HotSort::SelfTime, "Self").into(), 76.0),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    if share {
        head = head.push(number(look, "Self %".to_owned(), Ink::Text3, 56.0));
    }
    head = head.push(right(sort(HotSort::Total, "Total").into(), 76.0));
    if kind {
        head = head.push(container(muted(look, "Kind")).width(Length::Fixed(100.0)));
    }
    head = head.push(Space::new().width(Length::Fixed(70.0)));
    let mut spots: Vec<_> = data.hot.iter().collect();
    match state.sort {
        HotSort::Name => spots.sort_by(|a, b| a.name.cmp(&b.name)),
        HotSort::SelfTime => spots.sort_by(|a, b| b.self_ms.total_cmp(&a.self_ms)),
        HotSort::Total => spots.sort_by(|a, b| b.total_ms.total_cmp(&a.total_ms)),
    }
    let total = if data.total_ms > 0.0 {
        data.total_ms
    } else {
        1.0
    };
    let mut rows = column![head].spacing(2);
    for spot in spots.into_iter().take(HOT_ROWS) {
        let mut line = row![
            name_cell(look, &spot.name),
            number(look, millis(spot.self_ms), Ink::Text, 76.0),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
        if share {
            let percent = format!("{:.1}%", spot.self_ms / total * 100.0);
            line = line.push(number(look, percent, Ink::Text, 56.0));
        }
        line = line.push(number(look, millis(spot.total_ms), Ink::Text, 76.0));
        if kind {
            let label = FRAME_KIND_LABELS
                .get(usize::from(spot.kind))
                .copied()
                .unwrap_or("Runtime");
            line = line.push(container(muted(look, label)).width(Length::Fixed(100.0)));
        }
        let source: Element<'a, Msg> = if spot.kind == 0 {
            ui::btn(look, Kind::Ghost, "Source")
                .size(Size::Xs)
                .on_press(act(FilesMsg::ProfilerFrameSelected(spot.name.clone())))
                .into()
        } else {
            Space::new().into()
        };
        rows = rows.push(line.push(container(source).width(Length::Fixed(70.0))));
    }
    rows.into()
}
