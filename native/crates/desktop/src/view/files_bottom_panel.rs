//! The Files screen's bottom panel tabs and their existing native content.

use crate::app::{App, Msg};
use crate::files_ui::{diagnostics_counts, FilesBottomPanel, FilesMsg};
use crate::theme::Palette;
use crate::ui::{self, Look};
use iced::widget::{column, row};
use iced::{Element, Length};

/// Draws the closed tab strip or the selected panel with its tab strip.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let counts = diagnostics_counts(&app.files.diagnostics);
    let tabs = [
        (FilesBottomPanel::Run, "Run", None),
        (
            FilesBottomPanel::Problems,
            "Problems",
            Some(app.files.diagnostics.len()),
        ),
        (FilesBottomPanel::Config, "Config", None),
        (FilesBottomPanel::TestResults, "Test results", None),
        (FilesBottomPanel::Browser, "Browser", None),
    ];
    let mut tab_items = Vec::new();
    for (tab, label, count) in tabs {
        let label = count
            .filter(|count| *count > 0)
            .map_or_else(|| label.to_string(), |count| format!("{label} {count}"));
        tab_items.push(ui::tab(
            label,
            app.files.bottom_panel == tab,
            Msg::Files(FilesMsg::BottomPanelSelect(tab)),
        ));
    }
    let tabs = ui::tabs(&look, false, tab_items);
    let tab_row = row![
        tabs,
        iced::widget::Space::new().width(Length::Fill),
        ui::icon_btn(
            &look,
            if app.files.bottom_panel_open {
                ui::icons::CHEVRON_DOWN
            } else {
                ui::icons::CHEVRON_UP
            },
            if app.files.bottom_panel_open {
                "Close bottom panel"
            } else {
                "Open bottom panel"
            },
            ui::IconSize::Sm,
            false,
            Some(Msg::Files(FilesMsg::BottomPanelToggle)),
        )
    ]
    .align_y(iced::Alignment::Center);
    let mut panel = column![
        ui::seam(&look),
        ui::region(p.chrome, tab_row)
            .align_y(iced::Alignment::Center)
            .height(Length::Fixed(38.0))
            .width(Length::Fill)
    ];
    if app.files.bottom_panel_open {
        let body = match app.files.bottom_panel {
            FilesBottomPanel::Run => {
                super::files_debug::panel(&app.files.debug, app.files.active_path(), p)
            }
            FilesBottomPanel::Problems => super::files_view::problems(&app.files, &look, counts),
            FilesBottomPanel::Config => super::files_explorer::config(&app.files, p),
            FilesBottomPanel::TestResults => {
                super::files_testing::testing_view(&app.files.testing, p)
            }
            FilesBottomPanel::Browser => super::files_browser::view(app, p),
        };
        panel = panel.push(
            iced::widget::mouse_area(
                ui::region(p.chrome, iced::widget::Space::new())
                    .height(Length::Fixed(5.0))
                    .width(Length::Fill),
            )
            .on_press(Msg::Files(FilesMsg::BottomPanelResizeStart))
            .on_release(Msg::Files(FilesMsg::BottomPanelResizeEnd)),
        );
        panel = panel.push(
            ui::region(p.chrome, body)
                .height(Length::Fixed(
                    app.files
                        .bottom_panel_height
                        .clamp(160.0, (app.window.height * 0.7).max(160.0)),
                ))
                .width(Length::Fill),
        );
    }
    panel.into()
}
