//! Settings > Import.

use super::{line, Block, Keys};
use crate::app::Msg;
use crate::ui::{self, Kind, Look};
use iced::widget::row;

pub(super) fn blocks<'a>(look: &Look) -> Vec<Block<'a>> {
    let buttons = row![
        ui::btn(look, Kind::Default, "Browse").on_press(Msg::ImportSettings),
        ui::btn(look, Kind::Default, "Export settings").on_press(Msg::ExportSettings),
    ]
    .spacing(ui::tokens::SP2);
    vec![Block::Panel(vec![line(
        look,
        "Settings file",
        Some(
            "Preview a file before importing. It carries projects, named layouts, saved prompts, highlight rules and preferences. It never carries full access, agent control, schedules, remote access, presets, program paths, run commands or recording limits."
                .into(),
        ),
        buttons,
        Keys {
            activate: Some(Msg::ImportSettings),
            back: None,
            next: Some(Msg::ExportSettings),
        },
    )])]
}
