//! The numbers at the top of In this chat.

use crate::app::Msg;
use crate::panel::SessionState;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, row, Column};
use iced::{Alignment, Element, Length};

/// The numbers at a glance.
pub(super) fn tiles(look: &Look, state: &SessionState, running: usize) -> Element<'static, Msg> {
    let inventory = &state.inventory;
    let done = inventory
        .plan
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    let calls: usize = inventory.connectors.iter().map(|entry| entry.calls).sum();
    let todo = if inventory.plan.is_empty() {
        "-".to_string()
    } else {
        format!("{done}/{}", inventory.plan.len())
    };
    let values = [
        (todo, "done", inventory.plan.is_empty()),
        (calls.to_string(), "calls", calls == 0),
        number(inventory.files.len(), "files"),
        number(inventory.skills.len(), "skills"),
        number(inventory.artifacts.len(), "artifacts"),
        number(inventory.pulls.len(), "pull requests"),
        number(running, "running"),
    ];
    let mut grid = Column::new().spacing(ui::tokens::SP2);
    for line in values.chunks(4) {
        let mut cells = row![].spacing(ui::tokens::SP2);
        for (value, label, muted) in line {
            let ink = if *muted { Ink::Text3 } else { Ink::Text };
            cells = cells.push(
                column![
                    ui::tc(look, Role::DialogTitle, ink, value.clone()),
                    ui::tc(look, Role::Caption, Ink::Text3, *label)
                ]
                .align_x(Alignment::Center)
                .width(Length::Fill),
            );
        }
        for _ in line.len()..4 {
            cells = cells.push(iced::widget::space().width(Length::Fill));
        }
        grid = grid.push(cells);
    }
    ui::card(look, grid)
        .padding(ui::tokens::SP3)
        .width(Length::Fill)
        .into()
}

fn number(count: usize, label: &'static str) -> (String, &'static str, bool) {
    (count.to_string(), label, count == 0)
}
