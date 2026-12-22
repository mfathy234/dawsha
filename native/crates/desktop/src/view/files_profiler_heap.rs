//! The profiler's heap diff: two snapshots and what changed between them.

use super::files_profiler::{clock, grouped};
use super::files_profiler_results::{act, figure, muted, name_cell, number};
use crate::app::Msg;
use crate::files_ui::{FilesMsg, ProfilerState, ProfilerWork};
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use dawsha_profiler::model::ProfilerToolName;
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length};

const HEAP_ROWS: usize = 200;

fn bytes(value: i64) -> String {
    let sign = match value {
        v if v < 0 => "−",
        0 => "",
        _ => "+",
    };
    let size = value.unsigned_abs() as f64;
    if size >= 1_048_576.0 {
        format!("{sign}{:.1} MB", size / 1_048_576.0)
    } else if size >= 1024.0 {
        format!("{sign}{:.1} KB", size / 1024.0)
    } else {
        format!("{sign}{size} B")
    }
}

fn signed(value: i64) -> String {
    let sign = match value {
        v if v < 0 => "−",
        0 => "",
        _ => "+",
    };
    format!("{sign}{}", grouped(value.unsigned_abs()))
}

fn delta_ink(value: i64) -> Ink {
    match value {
        v if v > 0 => Ink::Needs,
        v if v < 0 => Ink::Accent,
        _ => Ink::Text,
    }
}

fn pickers<'a>(state: &ProfilerState, look: &Look, width: f32) -> Element<'a, Msg> {
    let take = ui::btn(
        look,
        Kind::Default,
        if state.work == Some(ProfilerWork::Heap) {
            "Taking snapshot…"
        } else {
            "Take snapshot"
        },
    )
    .size(Size::Sm)
    .on_press_maybe(
        (state.work.is_none()
            && state.selected().is_some()
            && state.has_tool(ProfilerToolName::DotnetGcdump))
        .then(|| act(FilesMsg::ProfilerHeapTake)),
    );
    if state.heaps.is_empty() {
        return take.into();
    }
    let field = width.min(320.0) - 76.0;
    let choices: Vec<ui::picker::Choice> = state
        .heaps
        .iter()
        .map(|heap| {
            let tail = format!(" · {} · {} MB", clock(heap.at), heap.megabytes);
            let room = field - 52.0 - ui::text_width(&tail, Role::Body, None);
            let label = ui::fit_width(&heap.label, room, Role::Body, None);
            ui::picker::Choice::new(heap.id.clone(), format!("{label}{tail}"))
        })
        .collect();
    let newest = state.heaps.len() - 1;
    let (before, after) = state.heap_diff_ids.clone().unwrap_or_else(|| {
        (
            newest
                .checked_sub(1)
                .map_or_else(String::new, |i| state.heaps[i].id.clone()),
            state.heaps[newest].id.clone(),
        )
    });
    let labelled = |name: &'static str, picker: Element<'a, Msg>| {
        row![
            container(muted(look, name)).width(Length::Fixed(64.0)),
            picker
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
    };
    let kept = after.clone();
    let baseline = ui::select_field(look, choices.clone(), &before, field, move |picked| {
        act(FilesMsg::ProfilerHeapDiff(picked, kept.clone()))
    });
    let compare = ui::select_field(look, choices, &after, field, move |picked| {
        act(FilesMsg::ProfilerHeapDiff(before.clone(), picked))
    });
    column![
        labelled("Baseline", baseline),
        labelled("Compare", compare),
        take
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

/// Two snapshots and what changed between them, by type.
pub(super) fn heap<'a>(state: &ProfilerState, look: &Look, width: f32) -> Element<'a, Msg> {
    let mut body = column![pickers(state, look, width)].spacing(ui::tokens::SP3);
    let diff = state.heap_diff.as_ref().filter(|_| state.heaps.len() > 1);
    let note = match (state.heaps.len(), diff) {
        (0, _) => Some("Take a snapshot now, use the app, then take another to compare."),
        (1, _) => Some("Take a second snapshot to compare against this one."),
        (_, Some(diff)) if diff.rows.is_empty() => Some("Nothing changed between these snapshots."),
        _ => None,
    };
    if let Some(diff) = diff {
        body = body.push(
            row![
                figure(
                    look,
                    "Heap change",
                    bytes(diff.bytes_delta),
                    delta_ink(diff.bytes_delta)
                ),
                figure(
                    look,
                    "Objects added",
                    signed(diff.objects_added).replace('+', ""),
                    Ink::Text
                ),
            ]
            .spacing(ui::tokens::SP6),
        );
    }
    if let Some(note) = note {
        body = body.push(muted(look, note));
    }
    let Some(diff) = diff else {
        return body.into();
    };
    let size = width >= 528.0;
    let cell = |text: &str| number(look, text.to_owned(), Ink::Text3, 64.0);
    let mut head = row![
        container(muted(look, "Type")).width(Length::Fill),
        cell("Before"),
        cell("After"),
        cell("Change")
    ]
    .spacing(ui::tokens::SP2);
    if size {
        head = head.push(number(look, "Size change".to_owned(), Ink::Text3, 80.0));
    }
    let mut rows = column![head].spacing(ui::tokens::SP1);
    for item in diff.rows.iter().take(HEAP_ROWS) {
        let mut line = row![
            name_cell(look, &item.name),
            number(
                look,
                grouped(item.count_before.unsigned_abs()),
                Ink::Text,
                64.0
            ),
            number(
                look,
                grouped(item.count_after.unsigned_abs()),
                Ink::Text,
                64.0
            ),
            number(
                look,
                signed(item.count_delta),
                delta_ink(item.count_delta),
                64.0
            ),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
        if size {
            line = line.push(number(
                look,
                bytes(item.bytes_delta),
                delta_ink(item.count_delta),
                80.0,
            ));
        }
        rows = rows.push(line);
    }
    body.push(rows).into()
}
