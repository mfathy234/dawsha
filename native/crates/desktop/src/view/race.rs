//! The saved race comparison and its row actions.

use crate::app::race::{CleanupDialog, Doing, RaceMsg};
use crate::app::{App, Msg};
use crate::race::{DiffStats, RaceEntry, RaceRecord, RaceState};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 900.0;
const NARROW: f32 = 700.0;
const CLEANUP_WIDTH: f32 = 720.0;

fn middle(path: &str, limit: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= limit {
        return path.into();
    }
    let side = limit.saturating_sub(1) / 2;
    format!(
        "{}…{}",
        chars.iter().take(side).collect::<String>(),
        chars
            .iter()
            .skip(chars.len().saturating_sub(side))
            .collect::<String>()
    )
}

fn cleanup_row<'a>(
    look: &Look,
    dialog: &CleanupDialog,
    row: &crate::race::CleanupRow,
) -> Element<'a, Msg> {
    let path = ui::tip_on(
        look,
        ui::tc(look, Role::Label, Ink::Text, middle(&row.folder, 160)),
        row.folder.clone(),
    );
    let reason = if dialog.done && row.safe {
        "Removed".to_string()
    } else {
        let why = row.reason.clone();
        why.unwrap_or_else(|| "Could not check this folder.".into())
    };
    let ink = if row.safe { Ink::Text3 } else { Ink::Danger };
    column![path, ui::tc(look, Role::Secondary, ink, reason)]
        .spacing(ui::tokens::SP1)
        .into()
}

fn cleanup_layer<'a>(app: &App, look: &Look, dialog: &CleanupDialog) -> Element<'a, Msg> {
    let mut body = column![ui::t(look, Role::DialogTitle, "Remove the other copies?")]
        .spacing(ui::tokens::SP3);
    if let Some(error) = &dialog.error {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    if let Some(rows) = &dialog.rows {
        for row in rows {
            body = body.push(cleanup_row(look, dialog, row));
        }
    } else if dialog.busy {
        body = body.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Checking folders…",
        ));
    } else {
        body = body.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "No folders to check.",
        ));
    }
    let safe = dialog
        .rows
        .as_ref()
        .map_or(0, |rows| rows.iter().filter(|row| row.safe).count());
    let plural = if safe == 1 { "folder" } else { "folders" };
    let label = if dialog.done {
        "Removed".into()
    } else {
        format!("Remove {safe} {plural}")
    };
    let remove = ui::btn(look, Kind::Danger, label).on_press_maybe(
        (safe > 0 && !dialog.busy && !dialog.done)
            .then(|| Msg::Race(RaceMsg::RemoveOthers(dialog.id.clone()))),
    );
    let cancel_label = if dialog.done { "Close" } else { "Cancel" };
    let close = ui::btn(look, Kind::Ghost, cancel_label).on_press(Msg::Race(RaceMsg::CancelRemove));
    let actions = row![Space::new().width(Length::Fill), close, remove].spacing(ui::tokens::SP2);
    ui::dialog_card(
        look,
        CLEANUP_WIDTH
            .min(app.window.width - ui::tokens::SP6 * 2.0)
            .max(320.0),
        body.push(actions),
    )
}

fn state(doing: Doing) -> (&'static str, Ink) {
    match doing {
        Doing::Starting => ("Starting", Ink::Text3),
        Doing::Working => ("Working", Ink::Working),
        Doing::Waiting => ("Waiting for you", Ink::Needs),
        Doing::Finished => ("Finished", Ink::Done),
        Doing::Closed => ("Closed", Ink::Text3),
        Doing::Removed => ("Removed", Ink::Text3),
        Doing::Failed => ("Failed", Ink::Danger),
    }
}

/// How long it has been at the task, or was until it finished.
fn elapsed(entry: &RaceEntry, now: i64) -> String {
    let Some(start) = entry.started_at else {
        return "–".into();
    };
    let end = match entry.state {
        RaceState::Finished => entry.finished_at.unwrap_or(now),
        _ => now,
    };
    crate::live_info::session_length(u64::try_from(end - start).unwrap_or(0))
}

fn money(cost: Option<f64>) -> String {
    cost.filter(|value| value.is_finite())
        .map_or_else(|| "–".into(), |value| format!("${value:.2}"))
}

fn agent<'a>(look: &Look, app: &App, entry: &RaceEntry) -> Element<'a, Msg> {
    let models = app.models.now().models;
    let model = entry.model.as_ref().map_or("Default model".into(), |id| {
        models
            .iter()
            .find(|model| model.id == *id)
            .map_or(id.clone(), crate::model_list::short_name)
    });
    let shown_model = middle(&model, 32);
    let words = column![
        ui::t(look, Role::Label, entry.agent.clone()),
        ui::tip_on(
            look,
            ui::tc(look, Role::Caption, Ink::Text3, shown_model),
            model
        ),
    ]
    .spacing(ui::tokens::SP1);
    row![
        super::home_marks::agent_mark(look, entry.kind, app.settings.theme),
        words
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn actions<'a>(look: &Look, id: &str, index: usize, entry: &RaceEntry) -> Element<'a, Msg> {
    if entry.state == RaceState::Failed || entry.folder.is_empty() {
        return Space::new().into();
    }
    let open = ui::btn(look, Kind::Ghost, "Open")
        .size(ui::Size::Sm)
        .on_press(Msg::Race(RaceMsg::Open(id.into(), index)));
    let keep: Element<'a, Msg> = if entry.kept {
        container(ui::line(look, Role::Label, Ink::Accent, "Kept"))
            .padding([0.0, ui::tokens::SP3])
            .into()
    } else {
        ui::btn(look, Kind::Default, "Keep this one")
            .size(ui::Size::Sm)
            .on_press(Msg::Race(RaceMsg::Keep(id.into(), index)))
            .into()
    };
    let changes = ui::btn(look, Kind::Ghost, "Changes")
        .size(ui::Size::Sm)
        .on_press(Msg::Race(RaceMsg::Changes(entry.folder.clone())));
    row![changes, open, right(KEEP, keep)]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center)
        .into()
}

fn fact<'a>(look: &Look, text: String, width: f32, ink: Ink) -> Element<'a, Msg> {
    ui::tc(look, Role::MonoSm, ink, text)
        .width(Length::Fixed(width))
        .align_x(iced::alignment::Horizontal::Right)
        .into()
}

/// The widths of the facts: state, files, lines, time, cost.
const WIDE: [f32; 5] = [112.0, 40.0, 88.0, 64.0, 56.0];
const SLIM: [f32; 5] = [112.0, 28.0, 80.0, 56.0, 52.0];
/// What the buttons of a row take.
const BUTTONS: f32 = 264.0;
/// The last of them, so the others stand in line when one says "Kept".
const KEEP: f32 = 116.0;

fn right<'a>(width: f32, content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content).align_right(Length::Fixed(width)).into()
}

fn facts<'a>(
    app: &App,
    look: &Look,
    entry: &RaceEntry,
    stats: Option<&DiffStats>,
    widths: [f32; 5],
) -> Element<'a, Msg> {
    let (status, ink) = state(crate::app::race::doing(app, entry));
    let now = crate::services::now_millis();
    let files = stats.map_or("–".into(), |stats| stats.files.len().to_string());
    let lines = match stats {
        Some(stats) => super::merge_back::counts(look, stats.lines_added, stats.lines_removed),
        None => ui::line(look, Role::MonoSm, Ink::Text3, "–").into(),
    };
    row![
        ui::line(look, Role::Secondary, ink, status).width(Length::Fixed(widths[0])),
        fact(look, files, widths[1], Ink::Text2),
        right(widths[2], lines),
        fact(look, elapsed(entry, now), widths[3], Ink::Text2),
        fact(look, money(entry.cost), widths[4], Ink::Text2),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn row_view<'a>(
    app: &App,
    look: &Look,
    record: &RaceRecord,
    index: usize,
    narrow: bool,
) -> Element<'a, Msg> {
    let entry = &record.entries[index];
    let stats = app
        .races
        .stats
        .get(&record.id)
        .and_then(|rows| rows.get(index))
        .and_then(Option::as_ref);
    let facts = facts(app, look, entry, stats, if narrow { SLIM } else { WIDE });
    let who = agent(look, app, entry);
    let buttons = actions(look, &record.id, index, entry);
    let body: Element<'a, Msg> = if narrow {
        let head = row![who, Space::new().width(Length::Fill), buttons]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
        column![head, facts].spacing(ui::tokens::SP2).into()
    } else {
        row![
            container(who).width(Length::Fill),
            facts,
            right(BUTTONS, buttons)
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .into()
    };
    let body: Element<'a, Msg> = match &entry.state {
        RaceState::Failed => column![
            body,
            // Under the agent's name, past its mark.
            container(ui::tc(
                look,
                Role::Secondary,
                Ink::Danger,
                entry
                    .failure
                    .clone()
                    .unwrap_or_else(|| "This agent could not start.".into())
            ))
            .padding(iced::Padding::ZERO.left(ui::tokens::ICON_XL + ui::tokens::SP2))
        ]
        .spacing(ui::tokens::SP1)
        .into(),
        _ => body,
    };
    container(body)
        .width(Length::Fill)
        .padding([ui::tokens::SP2, 0.0])
        .into()
}

fn compare_head<'a>(look: &Look, record: &RaceRecord, narrow: bool) -> Element<'a, Msg> {
    let title = row![
        ui::t(look, Role::DialogTitle, "Compare"),
        Space::new().width(Length::Fill),
        ui::icon_btn(
            look,
            icons::REFRESH,
            "Refresh comparison",
            ui::IconSize::Md,
            false,
            Some(Msg::Race(RaceMsg::RefreshStats))
        ),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Close comparison",
            ui::IconSize::Md,
            false,
            Some(Msg::Race(RaceMsg::CloseCompare))
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let short_task: String = record
        .task
        .chars()
        .take(if narrow { 72 } else { 120 })
        .collect();
    let short_task = if short_task.chars().count() < record.task.chars().count() {
        format!("{short_task}…")
    } else {
        short_task
    };
    let task = ui::tip_on(
        look,
        ui::tc(look, Role::Body, Ink::Text2, short_task),
        record.task.clone(),
    );
    column![title, task].spacing(ui::tokens::SP3).into()
}

fn table_head<'a>(look: &Look) -> Element<'a, Msg> {
    let head = |label: &'static str| ui::line(look, Role::Caption, Ink::Text3, label);
    row![
        head("Agent").width(Length::Fill),
        head("State").width(Length::Fixed(WIDE[0])),
        right(WIDE[1], head("Files")),
        right(WIDE[2], head("Lines")),
        right(WIDE[3], head("Time")),
        right(WIDE[4], head("Cost")),
        Space::new().width(Length::Fixed(BUTTONS)),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn footer<'a>(look: &Look, record: &RaceRecord) -> Element<'a, Msg> {
    let count = record
        .entries
        .iter()
        .filter(|entry| !entry.kept && !entry.folder.is_empty())
        .count();
    let remove: Element<'a, Msg> = if count > 0 && record.entries.iter().any(|entry| entry.kept) {
        ui::btn(
            look,
            Kind::DangerQuiet,
            if count == 1 {
                "Remove the other copy…".to_string()
            } else {
                format!("Remove the other {count}…")
            },
        )
        .on_press(Msg::Race(RaceMsg::AskRemove(record.id.clone())))
        .into()
    } else {
        Space::new().into()
    };
    row![
        remove,
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Close").on_press(Msg::Race(RaceMsg::CloseCompare))
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn compare_dialog<'a>(app: &App, look: &Look, record: &RaceRecord, width: f32) -> Element<'a, Msg> {
    let narrow = width < NARROW;
    let mut body = column![compare_head(look, record, narrow)].spacing(ui::tokens::SP3);
    if !narrow {
        body = body.push(table_head(look));
    }
    if record.entries.is_empty() {
        body = body.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "No agents to compare yet.",
        ));
    } else {
        for index in 0..record.entries.len() {
            body = body.push(row_view(app, look, record, index, narrow));
        }
    }
    body = body.push(footer(look, record));
    ui::dialog_card(look, width, body)
}

pub(super) fn layer(app: &App, palette: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(palette);
    if let Some(dialog) = &app.races.cleanup {
        return Some(ui::dialog_layer_closing(
            &look,
            cleanup_layer(app, &look, dialog),
            Msg::Race(RaceMsg::CancelRemove),
        ));
    }
    let id = app.races.compare.as_ref()?;
    let record = app.races.records.iter().find(|record| &record.id == id)?;
    let width = WIDTH
        .min(app.window.width - ui::tokens::SP6 * 2.0)
        .max(320.0);
    Some(ui::dialog_layer_closing(
        &look,
        compare_dialog(app, &look, record, width),
        Msg::Race(RaceMsg::CloseCompare),
    ))
}
