//! The saved race comparison and its row actions.

use crate::app::race::{CleanupDialog, RaceMsg};
use crate::app::{App, Msg};
use crate::race::{DiffStats, RaceEntry, RaceRecord, RaceState};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 860.0;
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
        ui::tc(look, Role::Label, Ink::Text2, middle(&row.folder, 64)),
        row.folder.clone(),
    );
    let reason = if dialog.done && row.safe {
        "Removed"
    } else {
        row.reason
            .as_deref()
            .unwrap_or("Could not check this folder.")
    };
    let ink = if row.safe { Ink::Text3 } else { Ink::Danger };
    column![path, ui::tc(look, Role::Secondary, ink, reason)]
        .spacing(ui::tokens::SP1)
        .into()
}

fn cleanup_layer<'a>(app: &'a App, look: &'a Look, dialog: &'a CleanupDialog) -> Element<'a, Msg> {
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

fn state(entry: &RaceEntry) -> (&'static str, Ink) {
    match &entry.state {
        RaceState::Starting => ("Starting", Ink::Text3),
        RaceState::Running if entry.worked => ("Working", Ink::Working),
        RaceState::Running => ("Waiting for you", Ink::Needs),
        RaceState::Finished => ("Finished", Ink::Done),
        RaceState::Failed => ("Failed", Ink::Danger),
    }
}

fn elapsed(seconds: Option<u64>) -> String {
    seconds.map_or_else(
        || "—".into(),
        |seconds| {
            let minutes = seconds / 60;
            if minutes == 0 {
                "<1 min".into()
            } else {
                format!("{minutes} min")
            }
        },
    )
}

fn money(cost: Option<f64>) -> String {
    cost.filter(|value| value.is_finite())
        .map_or_else(|| "—".into(), |value| format!("${value:.2}"))
}

fn lines(stats: Option<&DiffStats>) -> String {
    stats.map_or_else(
        || "—".into(),
        |stats| format!("+{} -{}", stats.lines_added, stats.lines_removed),
    )
}

fn agent<'a>(look: &Look, app: &App, entry: &RaceEntry) -> Element<'a, Msg> {
    let model = entry.model.clone().unwrap_or_else(|| "No model".into());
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
    if entry.state == RaceState::Failed {
        return Space::new().width(Length::Fill).into();
    }
    let open = ui::btn(look, Kind::Ghost, "Open")
        .size(ui::button::Size::Sm)
        .on_press(Msg::Race(RaceMsg::Open(id.into(), index)));
    let keep: Element<'a, Msg> = if entry.kept {
        ui::tc(look, Role::Label, Ink::Accent, "Kept").into()
    } else {
        ui::btn(look, Kind::Default, "Keep this one")
            .size(ui::button::Size::Sm)
            .on_press(Msg::Race(RaceMsg::Keep(id.into(), index)))
            .into()
    };
    row![open, keep]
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

fn files_fact<'a>(
    look: &Look,
    stats: Option<&DiffStats>,
    folder: &str,
    width: f32,
) -> Element<'a, Msg> {
    let Some(stats) = stats else {
        return fact(look, "—".into(), width, Ink::Text2);
    };
    ui::button::content_button(
        look,
        Kind::Ghost,
        ui::tc(
            look,
            Role::MonoSm,
            Ink::Text2,
            stats.files.len().to_string(),
        )
        .width(Length::Fixed(width))
        .align_x(iced::alignment::Horizontal::Right),
        Msg::Turn(crate::app::turns::TurnMsg::Review(folder.into())),
    )
}

fn facts<'a>(
    look: &Look,
    entry: &RaceEntry,
    stats: Option<&DiffStats>,
    narrow: bool,
) -> Element<'a, Msg> {
    let (status, ink) = state(entry);
    let (state_width, files_width, lines_width, time_width, cost_width) = if narrow {
        (88.0, 28.0, 54.0, 42.0, 48.0)
    } else {
        (108.0, 42.0, 78.0, 58.0, 70.0)
    };
    row![
        ui::tc(look, Role::Secondary, ink, status).width(Length::Fixed(state_width)),
        files_fact(look, stats, &entry.folder, files_width),
        fact(look, lines(stats), lines_width, Ink::Text2),
        fact(look, elapsed(entry.elapsed_seconds), time_width, Ink::Text2),
        fact(look, money(entry.cost), cost_width, Ink::Text2),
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
    let facts = facts(look, entry, stats, narrow);
    let who = agent(look, app, entry);
    let buttons = actions(look, &record.id, index, entry);
    let body: Element<'a, Msg> = if narrow {
        let head = row![who, Space::new().width(Length::Fill), buttons]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
        column![head, facts].spacing(ui::tokens::SP2).into()
    } else {
        row![who.width(Length::Fill), facts, buttons]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center)
            .into()
    };
    let body: Element<'a, Msg> = match &entry.state {
        RaceState::Failed => column![
            body,
            ui::tc(
                look,
                Role::Secondary,
                Ink::Danger,
                entry
                    .failure
                    .clone()
                    .unwrap_or_else(|| "This agent could not start.".into())
            )
        ]
        .spacing(ui::tokens::SP1)
        .into(),
        _ => body.into(),
    };
    container(body)
        .width(Length::Fill)
        .height(if entry.state == RaceState::Failed {
            Length::Shrink
        } else if narrow {
            Length::Fixed(76.0)
        } else {
            Length::Fixed(52.0)
        })
        .padding([ui::tokens::SP1, ui::tokens::SP2])
        .into()
}

fn compare_head<'a>(look: &Look, record: &RaceRecord, narrow: bool) -> Element<'a, Msg> {
    let title = row![
        ui::t(&look, Role::DialogTitle, "Compare"),
        Space::new().width(Length::Fill),
        ui::button::icon_btn(
            &look,
            icons::REFRESH,
            "Refresh comparison",
            ui::button::IconSize::Md,
            false,
            Some(Msg::Race(RaceMsg::RefreshStats))
        ),
        ui::button::icon_btn(
            &look,
            icons::CLOSE,
            "Close comparison",
            ui::button::IconSize::Md,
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
        &look,
        ui::tc(&look, Role::Body, Ink::Text2, short_task),
        record.task.clone(),
    );
    column![title, task].spacing(ui::tokens::SP3).into()
}

fn table_head(look: &Look) -> Element<'_, Msg> {
    row![
        ui::tc(look, Role::Caption, Ink::Text3, "Agent").width(Length::Fill),
        ui::tc(look, Role::Caption, Ink::Text3, "State").width(Length::Fixed(108.0)),
        ui::tc(look, Role::Caption, Ink::Text3, "Files").width(Length::Fixed(42.0)),
        ui::tc(look, Role::Caption, Ink::Text3, "Lines").width(Length::Fixed(78.0)),
        ui::tc(look, Role::Caption, Ink::Text3, "Time").width(Length::Fixed(58.0)),
        ui::tc(look, Role::Caption, Ink::Text3, "Cost").width(Length::Fixed(70.0)),
        Space::new().width(Length::Fixed(160.0)),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn footer(look: &Look, record: &RaceRecord) -> Element<'_, Msg> {
    let count = record
        .entries
        .iter()
        .filter(|entry| !entry.kept && !entry.folder.is_empty())
        .count();
    let remove: Element<'_, Msg> = if count > 0 && record.entries.iter().any(|entry| entry.kept) {
        ui::btn(
            look,
            Kind::DangerQuiet,
            format!("Remove the other {count}..."),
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

fn compare_dialog<'a>(
    app: &'a App,
    look: &'a Look,
    record: &'a RaceRecord,
    width: f32,
) -> Element<'a, Msg> {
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
    ui::dialog_card(look, width, body).into()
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
