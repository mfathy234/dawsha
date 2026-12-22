//! The background picture: its Settings card (show, file, dim, blur, preview) and the picture that
//! fills the session grid behind the panes.

use crate::app::background::{can_remove, card_rows, shown_dim, CardRow};
use crate::app::{App, Msg};
use crate::background_image::{BLUR_MAX, DIM_MAX};
use crate::ui::{self, Kind, Look, SegStyle, Severity};
use iced::widget::{container, row};
use iced::Element;
use std::path::Path;

const PREVIEW_WIDTH: f32 = 240.0;
const PREVIEW_HEIGHT: f32 = 135.0;

/// The Settings card for the background picture, its rows in Electron's order.
pub(super) fn background_card(app: &App, look: Look) -> Element<'static, Msg> {
    let rows = card_rows(app)
        .into_iter()
        .filter_map(|item| card_row(app, &look, item))
        .collect();
    ui::card_headed(&look, "Background image", vec![], ui::panel(&look, rows)).into()
}

fn card_row(app: &App, look: &Look, item: CardRow) -> Option<Element<'static, Msg>> {
    let image = &app.settings.background_image;
    let row: Element<'static, Msg> = match item {
        CardRow::Show => {
            let shown = ui::segmented(
                look,
                SegStyle::Accent,
                true,
                vec![
                    ui::segment("On", image.enabled, Msg::SetBackgroundShown(true)),
                    ui::segment("Off", !image.enabled, Msg::SetBackgroundShown(false)),
                ],
            );
            ui::setting_row(look, "Show image behind terminals", None, shown)
        }
        CardRow::File => file_row(app, look),
        CardRow::Error => padded(ui::callout(
            look,
            Severity::Warning,
            app.background_error.clone()?,
            None,
        )),
        CardRow::Dim => {
            let track = ui::slider(
                look,
                0..=DIM_MAX,
                image.dim,
                "%",
                Msg::PreviewBackgroundDim,
                Msg::ReleaseBackgroundDim,
            );
            ui::setting_row(look, "Dim", None, track)
        }
        CardRow::Blur => {
            let track = ui::slider(
                look,
                0..=BLUR_MAX,
                image.blur,
                "px",
                Msg::PreviewBackgroundBlur,
                Msg::ReleaseBackgroundBlur,
            );
            ui::setting_row(look, "Blur", None, track)
        }
        CardRow::Preview => {
            let picture = app.background.as_ref()?;
            padded(ui::picture_preview(
                look,
                &picture.handle,
                PREVIEW_WIDTH,
                PREVIEW_HEIGHT,
            ))
        }
    };
    Some(row)
}

/// The inset of a setting row, for a row that is not one.
fn padded(item: Element<'static, Msg>) -> Element<'static, Msg> {
    container(item)
        .padding([ui::tokens::SP3, ui::tokens::SP4])
        .into()
}

fn file_row(app: &App, look: &Look) -> Element<'static, Msg> {
    let name = app
        .settings
        .background_image
        .path
        .as_deref()
        .map_or_else(|| "No image chosen".to_string(), file_name);
    let choose = ui::btn(look, Kind::Default, "Choose…").on_press(Msg::PickBackground);
    let mut buttons = row![choose];
    if can_remove(app) {
        buttons =
            buttons.push(ui::btn(look, Kind::Ghost, "Remove").on_press(Msg::RemoveBackground));
    }
    ui::setting_row(look, name, None, buttons.spacing(ui::tokens::SP1).wrap())
}

/// The picture behind the session panes, when it shows. Without it the grid keeps its plain background.
pub(super) fn layer(app: &App) -> Option<Element<'_, Msg>> {
    shown_dim(app)?;
    let picture = app.background.as_ref()?;
    Some(ui::backdrop(&picture.handle))
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
