//! The saved race comparison and its row actions.

use crate::app::race::RaceMsg;
use crate::app::{App, Msg};
use crate::race::{DiffStats, RaceEntry, RaceRecord, RaceState};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 860.0;
const NARROW: f32 = 700.0;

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
        |stats| format!("+{} −{}", stats.lines_added, stats.lines_removed),
    )
}

fn agent<'a>(look: &Look, app: &App, entry: &RaceEntry) -> Element<'a, Msg> {
    let words = column![
        ui::t(look, Role::Label, entry.agent.clone()),
        ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            entry.model.clone().unwrap_or_else(|| "No model".into())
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
    let (status, ink) = state(entry);
    let facts = row![
        ui::tc(look, Role::Secondary, ink, status),
        fact(
            look,
            stats.map_or_else(|| "—".into(), |stats| stats.files.len().to_string()),
            42.0,
            Ink::Text2
        ),
        fact(look, lines(stats), 78.0, Ink::Text2),
        fact(look, elapsed(entry.elapsed_seconds), 58.0, Ink::Text2),
        fact(look, money(entry.cost), 70.0, Ink::Text2),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let head = row![
        agent(look, app, entry),
        Space::new().width(Length::Fill),
        actions(look, &record.id, index, entry)
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let body: Element<'a, Msg> = if narrow {
        column![head, facts].spacing(ui::tokens::SP2).into()
    } else {
        row![head.width(Length::FillPortion(4)), facts]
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
        .height(Length::Fixed(if entry.state == RaceState::Failed {
            72.0
        } else if narrow {
            76.0
        } else {
            52.0
        }))
        .padding([ui::tokens::SP1, ui::tokens::SP2])
        .into()
}

pub(super) fn layer(app: &App, palette: Palette) -> Option<Element<'_, Msg>> {
    let id = app.races.compare.as_ref()?;
    let record = app.races.records.iter().find(|record| &record.id == id)?;
    let look = Look::new(palette);
    let width = WIDTH
        .min(app.window.width - ui::tokens::SP6 * 2.0)
        .max(320.0);
    let narrow = width < NARROW;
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
    let short_task: String = record.task.chars().take(180).collect();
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
    let mut body = column![title, task].spacing(ui::tokens::SP3);
    if !narrow {
        body = body.push(
            row![
                ui::tc(&look, Role::Caption, Ink::Text3, "Agent").width(Length::FillPortion(4)),
                ui::tc(&look, Role::Caption, Ink::Text3, "State").width(Length::Fixed(108.0)),
                ui::tc(&look, Role::Caption, Ink::Text3, "Files").width(Length::Fixed(42.0)),
                ui::tc(&look, Role::Caption, Ink::Text3, "Lines").width(Length::Fixed(78.0)),
                ui::tc(&look, Role::Caption, Ink::Text3, "Time").width(Length::Fixed(58.0)),
                ui::tc(&look, Role::Caption, Ink::Text3, "Cost").width(Length::Fixed(70.0)),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    for index in 0..record.entries.len() {
        body = body.push(row_view(app, &look, record, index, narrow));
    }
    let footer = row![
        Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Ghost, "Close").on_press(Msg::Race(RaceMsg::CloseCompare))
    ]
    .spacing(ui::tokens::SP2);
    body = body.push(footer);
    Some(ui::dialog_layer_closing(
        &look,
        ui::dialog_card(&look, width, body),
        Msg::Race(RaceMsg::CloseCompare),
    ))
}
