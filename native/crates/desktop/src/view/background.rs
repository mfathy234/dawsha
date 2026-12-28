//! The background picture: its Settings rows (show, file, dim, blur, preview) and the picture that
//! fills the session grid behind the panes.

use super::settings::{line, toggle, Item, Keys};
use crate::app::background::{can_remove, card_rows, shown_dim, CardRow};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::background_image::{BLUR_MAX, DIM_MAX};
use crate::ui::{self, icons, Kind, Look, Severity};
use iced::widget::{container, row};
use iced::Element;
use std::path::Path;

const PREVIEW_WIDTH: f32 = 240.0;
const PREVIEW_HEIGHT: f32 = 135.0;

/// The background picture's Settings rows, in Dawsha 1's order.
pub(super) fn background_rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    card_rows(app)
        .into_iter()
        .filter_map(|item| card_row(app, look, item))
        .collect()
}

fn card_row<'a>(app: &App, look: &Look, item: CardRow) -> Option<Item<'a>> {
    let image = &app.settings.background_image;
    let row = match item {
        CardRow::Show => toggle(
            look,
            "Show image behind terminals",
            None,
            image.enabled,
            Some(Msg::SetBackgroundShown(!image.enabled)),
        )
        .icon(icons::EYE),
        CardRow::File => file_row(app, look),
        CardRow::Error => Item::new(
            "background image error",
            padded(ui::callout(
                look,
                Severity::Warning,
                app.background_error.clone()?,
                None,
            )),
            Keys::default(),
        ),
        CardRow::Dim => {
            let track = ui::slider(
                look,
                0..=DIM_MAX,
                image.dim,
                "%",
                Msg::PreviewBackgroundDim,
                Msg::ReleaseBackgroundDim,
            );
            line(look, "Dim", None, track, nudge(SettingsMsg::NudgeDim)).icon(icons::DIM)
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
            line(look, "Blur", None, track, nudge(SettingsMsg::NudgeBlur)).icon(icons::CIRCLE_HALF)
        }
        CardRow::Preview => {
            let picture = app.background.as_ref()?;
            Item::new(
                "background image preview",
                padded(ui::picture_preview(
                    look,
                    &picture.handle,
                    PREVIEW_WIDTH,
                    PREVIEW_HEIGHT,
                )),
                Keys::default(),
            )
        }
    };
    Some(row)
}

fn nudge(step: fn(bool) -> SettingsMsg) -> Keys {
    Keys {
        activate: None,
        back: Some(Msg::SettingsScreen(step(false))),
        next: Some(Msg::SettingsScreen(step(true))),
    }
}

/// The inset of a setting row, for a row that is not one.
fn padded(item: Element<'static, Msg>) -> Element<'static, Msg> {
    container(item)
        .padding([ui::tokens::SP3, ui::tokens::SP4])
        .into()
}

fn file_row<'a>(app: &App, look: &Look) -> Item<'a> {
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
    line(
        look,
        name,
        None,
        buttons.spacing(ui::tokens::SP1),
        Keys {
            activate: Some(Msg::PickBackground),
            back: None,
            next: can_remove(app).then_some(Msg::RemoveBackground),
        },
    )
    .icon(icons::FILE)
}

/// The picture behind the session panes, when it shows. Without it the grid keeps its plain background.
pub(super) fn layer(app: &App) -> Option<Element<'_, Msg>> {
    shown_dim(app)?;
    let picture = app.background.as_ref()?;
    Some(ui::backdrop(&picture.handle))
}

/// What the ambient light shows: the full light on Home, and whether a session waits or nothing runs.
pub(super) fn scene(app: &App) -> ui::ambient::Scene {
    use crate::mini::{pill_for, Pill};
    use ui::ambient::Mood;
    let pills = || {
        app.panes
            .iter()
            .filter(|pane| pane.mine.snooze.is_none())
            .map(pill_for)
    };
    let mood = if pills().any(|pill| pill == Pill::NeedsYou) {
        Mood::Needs
    } else if pills().next().is_none() {
        Mood::Quiet
    } else {
        Mood::Calm
    };
    let paged = app.show_settings || app.recording_replay.is_some();
    ui::ambient::Scene {
        home: app.layout == crate::app::Layout::Home && !paged,
        mood,
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(
        || path.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
