//! The Scheduled card on Home: the next runs and the state of the prompt queue.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::automation::schedules::{describe, when_text};
use crate::home_scheduled::{coming, queue_line, CARD_SHOWN};
use crate::services::now_millis;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use chrono::Local;
use iced::widget::{column, row};
use iced::{Alignment, Element, Length};

pub(super) fn scheduled_tools(p: Palette) -> Vec<Element<'static, Msg>> {
    vec![ui::btn(&Look::new(p), Kind::Ghost, "Manage")
        .size(ui::Size::Sm)
        .on_press(Msg::HomeBoard(HomeBoardMsg::ManageSchedules))
        .into()]
}

/// The name of the project a run belongs to.
pub(super) fn project_name(app: &App, id: &str) -> String {
    app.settings
        .sidebar
        .projects
        .iter()
        .find(|project| project.id == id)
        .map_or_else(|| "Missing project".to_string(), |p| p.name.clone())
}

pub(super) fn scheduled_body(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let clock = crate::home_clock::pattern();
    let automation = &app.settings.automation;
    let runs = coming(automation, now_millis(), &Local);
    let mut list = column![].spacing(ui::tokens::SP3);
    if runs.is_empty() {
        list = list.push(ui::empty_line(&look, "Nothing scheduled."));
    }
    for (at, schedule) in runs.into_iter().take(CARD_SHOWN) {
        let words = column![
            ui::fill_line(&look, Role::Body, Ink::Text, schedule.name.clone()),
            ui::fill_line(
                &look,
                Role::Secondary,
                Ink::Text3,
                format!(
                    "{}\u{200E} · {}",
                    project_name(app, &schedule.project),
                    describe(schedule, &Local, clock)
                ),
            ),
        ]
        .width(Length::Fill);
        list = list.push(
            row![
                words,
                ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::Text3,
                    when_text(at, &Local, clock)
                )
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center),
        );
    }
    list.push(ui::fill_line(
        &look,
        Role::Secondary,
        Ink::Text3,
        queue_line(automation),
    ))
    .into()
}
