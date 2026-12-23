//! Settings > Import.

use super::{line, Block, Keys};
use crate::app::Msg;
use crate::data_import::ImportMsg;
use crate::ui::{self, Kind, Look};
use iced::widget::row;

fn open() -> Msg {
    Msg::DataImport(Box::new(ImportMsg::Open))
}

pub(super) fn blocks<'a>(look: &Look) -> Vec<Block<'a>> {
    let buttons = row![
        ui::btn(look, Kind::Default, "Browse").on_press(Msg::ImportSettings),
        ui::btn(look, Kind::Default, "Export settings").on_press(Msg::ExportSettings),
    ]
    .spacing(ui::tokens::SP2);
    let everything = ui::btn(look, Kind::Default, "Bring over").on_press(open());
    vec![Block::Panel(vec![line(
        look,
        "Bring everything over from Dawsha",
        Some(
            "Lists what the released app has on this PC and copies what you tick. Its files are only read, and you can undo."
                .into(),
        ),
        everything,
        Keys {
            activate: Some(open()),
            back: None,
            next: None,
        },
    ), line(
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
