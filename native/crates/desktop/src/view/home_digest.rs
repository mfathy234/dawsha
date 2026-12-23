//! The Day summary card: the day in words, active minutes by hour, time by project and the notes.

use crate::app::{day_facts, App, HomeCardMsg, Msg};
use crate::home::span_text;
use crate::home_summary::{hourly_minutes, sentences, DayFacts};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, dash, icons, BarSize, Ink, Kind, Level, Look, Role};
use chrono::Timelike;
use iced::widget::{column, row, Column};
use iced::Element;

const CHART_PX: f32 = 72.0;
const NOTE_PX: f32 = 76.0;

fn send(message: HomeCardMsg) -> Msg {
    Msg::HomeCard(message)
}

pub(super) fn summary_tools(p: Palette) -> Vec<Element<'static, Msg>> {
    let look = Look::new(p);
    vec![
        ui::btn(&look, Kind::Ghost, "Copy summary")
            .icon(icons::COPY)
            .size(ui::Size::Sm)
            .on_press(send(HomeCardMsg::CopySummary))
            .into(),
        ui::btn(&look, Kind::Ghost, "Copy standup")
            .size(ui::Size::Sm)
            .on_press(send(HomeCardMsg::CopyStandup))
            .into(),
    ]
}

/// The day in words and its minutes by hour.
fn day_words<'a>(
    app: &'a App,
    facts: &DayFacts,
    mut body: Column<'a, Msg>,
    look: &Look,
) -> Column<'a, Msg> {
    let mut words = sentences(facts).into_iter();
    if let Some(lead) = words.next() {
        body = body.push(ui::tc(look, Role::CardTitle, Ink::Text, lead));
    }
    let rest = words.collect::<Vec<_>>().join(" ");
    if !rest.is_empty() {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Text2, rest));
    }
    let now = now_millis();
    let start = crate::home_day::day_start(now);
    let minutes = app.home.reports.as_ref().map_or([0; 24], |reports| {
        hourly_minutes(&reports[1].items, start, now)
    });
    let hour = chrono::Local::now().hour() as usize;
    let columns = minutes
        .iter()
        .enumerate()
        .map(|(at, value)| dash::ChartColumn {
            label: if at % 3 == 0 {
                format!("{at:02}")
            } else {
                String::new()
            },
            share: *value as f32 / 60.0,
            current: at == hour,
        })
        .collect();
    body.push(ui::tc(
        look,
        Role::Caption,
        Ink::Text3,
        "Your day, hour by hour",
    ))
    .push(dash::column_chart(look, columns, CHART_PX))
}

pub(super) fn summary_body<'a>(app: &'a App, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let facts = day_facts(app);
    let mut body: Column<'a, Msg> = Column::new().spacing(ui::tokens::SP3);
    if let Some(error) = &app.home.recap_error {
        body = body.push(ui::card_failed(
            &look,
            error.clone(),
            send(HomeCardMsg::Reload),
        ));
    }
    if app.home.recap.is_none() && app.home.recap_error.is_none() {
        body = body
            .push(ui::card_loading(&look, ui::Shape::Lines))
            .push(ui::card_loading(&look, ui::Shape::Chart(CHART_PX)));
    } else if app.home.recap.is_some() {
        body = day_words(app, &facts, body, &look);
    }
    let total: i64 = facts.projects.iter().map(|(_, ms)| ms).sum();
    if total > 0 {
        body = body.push(ui::tc(&look, Role::Caption, Ink::Text3, "Time by project"));
        for (name, ms) in &facts.projects {
            body = body.push(
                column![
                    row![
                        ui::fill_line(&look, Role::Secondary, Ink::Text, name.clone()),
                        ui::line(
                            &look,
                            Role::Caption,
                            Ink::Text3,
                            format!("{} · {}%", span_text(*ms), (ms * 100 + total / 2) / total)
                        ),
                    ]
                    .spacing(ui::tokens::SP2),
                    ui::bar(
                        &look,
                        Some(*ms as f32 / total as f32),
                        BarSize::Sm,
                        Level::Normal,
                        false
                    ),
                ]
                .spacing(2),
            );
        }
    }
    let editor = ui::note_box(
        &look,
        &app.home.cards.note,
        "Notes for today: decisions, blockers, what to pick up tomorrow…",
        NOTE_PX,
        |action| send(HomeCardMsg::Note(action)),
    );
    body.push(ui::tc(&look, Role::Caption, Ink::Text3, "My notes"))
        .push(editor)
        .into()
}
