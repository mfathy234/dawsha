//! Settings > Import.

use super::{line, Block, Item, Keys};
use crate::app::{App, Msg};
use crate::data_import::ImportMsg;
use crate::ui::{self, icons, Kind, Look};
use iced::widget::row;

fn open() -> Msg {
    Msg::DataImport(Box::new(ImportMsg::Open))
}

fn ask_remove() -> Msg {
    Msg::DataImport(Box::new(ImportMsg::AskRemove))
}

/// The row that removes Dawsha 1, only while it is installed.
fn remove<'a>(look: &Look, name: &str) -> Item<'a> {
    line(
        look,
        "Remove Dawsha 1",
        Some(format!(
            "Runs the uninstaller of {name} after asking. Its data folder stays."
        )),
        ui::btn(look, Kind::Default, "Remove").on_press(ask_remove()),
        Keys {
            activate: Some(ask_remove()),
            back: None,
            next: None,
        },
    )
    .icon(icons::ERASER)
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let buttons = row![
        ui::btn(look, Kind::Default, "Browse").on_press(Msg::ImportSettings),
        ui::btn(look, Kind::Default, "Export settings").on_press(Msg::ExportSettings),
    ]
    .spacing(ui::tokens::SP2);
    let everything = ui::btn(look, Kind::Default, "Bring over").on_press(open());
    let mut rows = vec![line(
        look,
        "Bring everything over from Dawsha 1",
        Some(
            crate::system_words::on("Lists what Dawsha 1 has on this PC and copies what you tick. Its files are only read, and you can undo.", "Lists what Dawsha 1 has on this Mac and copies what you tick. Its files are only read, and you can undo.")
                .into(),
        ),
        everything,
        Keys {
            activate: Some(open()),
            back: None,
            next: None,
        },
    ).icon(icons::DOWNLOAD)];
    rows.extend(app.old_app.as_deref().map(|name| remove(look, name)));
    let file = line(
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
    ).icon(icons::FILE);
    vec![
        Block::Group("Dawsha 1", "", rows),
        Block::Group(
            crate::system_words::on("Another PC", "Another Mac"),
            "",
            vec![file],
        ),
    ]
}
