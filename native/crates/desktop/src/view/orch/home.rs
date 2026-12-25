//! The questions of the Orchestrators on Home, beside the sessions that need the person.

use super::{chip, mark, send};
use crate::app::{App, Msg};
use crate::orch::words::{self, Badge, Look as Tint};
use crate::orch::OrchUiMsg;
use crate::ui::tokens::SP2;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, row};
use iced::{Alignment, Element, Length};

/// The most questions Home lists.
const SHOWN: usize = 3;

pub(in crate::view) fn needs<'a>(app: &App, look: &Look) -> Vec<Element<'a, Msg>> {
    app.orch_asks()
        .take(SHOWN)
        .map(|(run, question)| {
            let asked = column![
                ui::fill_line(
                    look,
                    Role::CardTitle,
                    Ink::Text,
                    format!("Orchestrator · {}", crate::recent::label(&run.project))
                ),
                ui::fill_line(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    words::cut(question, words::GOAL_SHOWN)
                ),
            ]
            .width(Length::Fill);
            let waits = Badge {
                word: "Asks you".to_owned(),
                look: Tint::Asks,
                dot: false,
            };
            let head = row![mark(app, look, &run.planner), asked, chip(look, &waits)]
                .spacing(SP2)
                .align_y(Alignment::Center);
            let go = ui::btn(look, Kind::Primary, "Go there")
                .size(ui::Size::Sm)
                .on_press(send(OrchUiMsg::Open(run.id.clone())));
            column![head, go].spacing(SP2).into()
        })
        .collect()
}
