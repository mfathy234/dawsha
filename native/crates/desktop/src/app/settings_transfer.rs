//! The Settings export picker and validated import preview picker.

use super::{App, Msg};
use crate::settings_transfer::{export_to, read_import, suggested_folder};
use iced::Task;

/// Opens a Save dialog and writes a versioned settings export off the window thread.
pub(super) fn export(app: &App) -> Task<Msg> {
    let settings = app.settings.clone();
    let folder = suggested_folder(|key| std::env::var(key).ok());
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Export settings")
                .set_directory(folder)
                .set_file_name("dawsha-settings.json")
                .add_filter("JSON", &["json"])
                .save_file()
                .await
            else {
                return Ok(None);
            };
            export_to(file.path(), &settings).map(Some)
        },
        Msg::SettingsExported,
    )
}

/// Opens an existing JSON export and validates every native setting before showing a preview.
pub(super) fn import(app: &App) -> Task<Msg> {
    let current = app.settings.clone();
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Import settings")
                .add_filter("JSON", &["json"])
                .pick_file()
                .await
            else {
                return Ok(None);
            };
            read_import(file.path(), &current).map(Some)
        },
        |result| Msg::SettingsImported(result.map(|preview| preview.map(Box::new))),
    )
}
