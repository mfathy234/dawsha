//! The Files activity rail and its navigation buttons.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMode, FilesMsg};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Look};
use iced::widget::column;
use iced::{Element, Length};

/// Draws Explorer, Search, Source control, Tests, Run & Debug, Profiler and History in order.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let rail = column![
        item(
            &look,
            ui::icons::FOLDER,
            "Explorer",
            app,
            FilesMode::Explorer
        ),
        item(&look, ui::icons::SEARCH, "Search", app, FilesMode::Search),
        source_control_item(&look, app),
        item(&look, ui::icons::CHECK, "Tests", app, FilesMode::Tests),
        item(&look, ui::icons::PLAY, "Run & Debug", app, FilesMode::Debug),
        item(
            &look,
            ui::icons::CHART,
            "Profiler",
            app,
            FilesMode::Profiler
        ),
        item(
            &look,
            ui::icons::HISTORY,
            "History",
            app,
            FilesMode::History
        ),
    ]
    .spacing(ui::tokens::SP1)
    .width(Length::Fill)
    .align_x(iced::Alignment::Center);
    ui::region(p.chrome, rail)
        .width(Length::Fixed(46.0))
        .height(Length::Fill)
        .padding(iced::Padding {
            top: ui::tokens::SP2,
            right: 5.0,
            bottom: ui::tokens::SP2,
            left: 5.0,
        })
        .into()
}

fn source_control_item(look: &Look, app: &App) -> Element<'static, Msg> {
    let count = app
        .files
        .scm
        .status
        .as_ref()
        .map_or(0, |status| status.info.files.len());
    ui::icon_btn_badged(
        look,
        ui::icons::BRANCH,
        "Source control",
        IconSize::Rail,
        app.files.mode == FilesMode::SourceControl,
        Some(Msg::Files(FilesMsg::SetMode(FilesMode::SourceControl))),
        count,
    )
}

fn item(
    look: &Look,
    icon: ui::icons::Icon,
    label: &'static str,
    app: &App,
    mode: FilesMode,
) -> Element<'static, Msg> {
    ui::icon_btn(
        look,
        icon,
        label,
        IconSize::Rail,
        app.files.mode == mode,
        Some(Msg::Files(FilesMsg::SetMode(mode))),
    )
}
