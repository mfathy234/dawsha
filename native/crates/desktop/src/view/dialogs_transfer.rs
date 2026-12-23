//! The update offer and the settings import preview.

use crate::app::Msg;
use crate::settings_transfer::ImportPreview;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::update_check::Offer;
use iced::widget::{container, scrollable, Column};
use iced::{Element, Length};

/// The tallest the release notes get before they scroll.
const OFFER_NOTES_HEIGHT: f32 = 300.0;

/// The available release with its notes, and the Download, release-page and Dismiss actions.
pub(super) fn update_offer_dialog(
    version: &str,
    current: &str,
    offer: Option<&Offer>,
    portable: bool,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let release = format!("https://github.com/mfathy234/dawsha/releases/tag/native-v{version}");
    let released = offer
        .and_then(|offer| offer.released.as_ref())
        .map_or_else(String::new, |day| format!(" · released {day}"));
    let mut body = Column::new().spacing(crate::ui::tokens::SP3).push(ui::tc(
        &look,
        Role::Body,
        Ink::Text2,
        format!("You have {current}{released}"),
    ));
    if let Some(offer) = offer.filter(|offer| !offer.notes.trim().is_empty()) {
        body = body.push(
            container(scrollable(
                container(super::release_notes::notes(&look, &offer.notes))
                    .width(Length::Fill)
                    .padding(iced::Padding::ZERO.right(crate::ui::tokens::SP4)),
            ))
            .max_height(OFFER_NOTES_HEIGHT),
        );
    }
    let card = ui::dialog_frame(
        &look,
        format!("Dawsha Native {version} is available"),
        body.into(),
        vec![
            ui::btn(&look, Kind::Ghost, "Dismiss")
                .on_press(Msg::DismissUpdate)
                .into(),
            ui::btn(&look, Kind::Default, "Open release page")
                .on_press(Msg::OpenExternal(release.clone()))
                .into(),
            if portable {
                ui::btn(&look, Kind::Primary, "Download the new zip")
                    .on_press(Msg::OpenExternal(release))
                    .into()
            } else {
                ui::btn(&look, Kind::Primary, "Download")
                    .on_press(Msg::DownloadUpdate)
                    .into()
            },
        ],
    );
    ui::dialog_layer(&look, card)
}

/// The tallest the list of changes gets before it scrolls.
const IMPORT_LINES_HEIGHT: f32 = 320.0;

/// Shows the selected export path, what the file carries and, for Replace, what it overwrites.
pub(super) fn settings_import_dialog(preview: &ImportPreview, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let replacing = preview.replacing.as_deref();
    let cancel = ui::btn(&look, Kind::Ghost, "Cancel")
        .on_press(Msg::CancelSettingsImport)
        .into();
    if let Some(replacing) = replacing.filter(|r| r.asking) {
        let card = ui::dialog_frame(
            &look,
            "Replace your projects and layouts?",
            ui::t(&look, Role::Body, replacing.warning.clone()).into(),
            vec![
                cancel,
                ui::btn(&look, Kind::Danger, replacing.button.clone())
                    .on_press(Msg::ApplySettingsImport)
                    .into(),
            ],
        );
        return ui::dialog_layer(&look, card);
    }
    let mut lines = Column::new().spacing(crate::ui::tokens::SP1);
    let heading = if preview.changed.is_empty() {
        "These settings already match."
    } else {
        "What the file brings:"
    };
    lines = lines.push(ui::t(&look, Role::Body, heading));
    for line in &preview.lines {
        lines = lines.push(ui::t(&look, Role::Body, line.clone()));
    }
    let mut body = Column::new()
        .spacing(crate::ui::tokens::SP3)
        .push(ui::fit_line(
            &look,
            Role::Secondary,
            Ink::Text3,
            format!(
                "File: {}",
                preview
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            ),
        ))
        .push(
            container(crate::ui::layout::themed(
                &look,
                scrollable(lines.width(Length::Fill)),
            ))
            .max_height(IMPORT_LINES_HEIGHT),
        );
    if let Some(replacing) = replacing {
        body = body.push(ui::segmented(
            &look,
            ui::SegStyle::Quiet,
            false,
            [("Merge", false), ("Replace", true)]
                .into_iter()
                .map(|(label, on)| {
                    ui::segment(
                        label,
                        replacing.chosen == on,
                        Msg::SettingsImportReplace(on),
                    )
                })
                .collect(),
        ));
        body = body.push(ui::t(
            &look,
            Role::Secondary,
            if replacing.chosen {
                "Replace your projects, layouts and saved prompts with the ones in the file."
            } else {
                "Add what is new and keep what is already here. Preferences are applied."
            },
        ));
    }
    let card = ui::dialog_frame(
        &look,
        "Import settings",
        body.into(),
        vec![
            cancel,
            ui::btn(&look, Kind::Primary, "Import")
                .on_press(Msg::ApplySettingsImport)
                .into(),
        ],
    );
    ui::dialog_layer(&look, card)
}
