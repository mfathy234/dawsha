//! The Files screen's bottom panel tabs and their existing native content.

use crate::app::{App, Msg};
use crate::files_ui::{diagnostics_counts, FilesBottomPanel, FilesMsg, ToolTabMsg};
use crate::theme::Palette;
use crate::ui::{self, Look};
use iced::widget::{column, responsive, row};
use iced::{Element, Length};

/// The room the "…" button takes.
const MORE_WIDTH: f32 = 32.0;

/// The tabs that fit; the others are listed behind a "…" button, and the open one always shows.
fn strip<'a>(
    look: Look,
    tabs: Vec<(FilesBottomPanel, String)>,
    open: FilesBottomPanel,
) -> Element<'a, Msg> {
    responsive(move |size| {
        let widths: Vec<f32> = tabs
            .iter()
            .map(|(_, label)| {
                ui::text_width(label, ui::Role::Label, None)
                    + ui::tokens::SP3 * 2.0
                    + ui::tokens::SP_H
            })
            .collect();
        let mut shown = vec![true; tabs.len()];
        if widths.iter().sum::<f32>() > size.width {
            let chosen = tabs.iter().position(|(tab, _)| *tab == open);
            let mut used = MORE_WIDTH + chosen.map_or(0.0, |at| widths[at]);
            let mut full = false;
            for (at, width) in widths.iter().enumerate() {
                if Some(at) == chosen {
                    continue;
                }
                full |= used + width > size.width;
                shown[at] = !full;
                if !full {
                    used += width;
                }
            }
        }
        let mut items = Vec::new();
        let mut hidden = Vec::new();
        for ((tab, label), shown) in tabs.iter().zip(shown) {
            if shown {
                items.push(ui::tab(
                    label.clone(),
                    *tab == open,
                    Msg::Files(FilesMsg::BottomPanelSelect(*tab)),
                ));
            } else {
                hidden.push(*tab);
            }
        }
        let mut line = row![ui::tabs(&look, false, items)].align_y(iced::Alignment::Center);
        if !hidden.is_empty() {
            line = line.push(ui::icon_btn(
                &look,
                ui::icons::MORE,
                "More panels",
                ui::IconSize::Sm,
                false,
                Some(Msg::Files(FilesMsg::ToolTab(ToolTabMsg::TabsMenu(hidden)))),
            ));
        }
        iced::widget::container(line).center_y(Length::Fill).into()
    })
    .into()
}

/// The name of a panel in the list of the tabs that did not fit.
pub(super) fn panel_name(tab: FilesBottomPanel) -> &'static str {
    match tab {
        FilesBottomPanel::Run => "Run",
        FilesBottomPanel::Problems => "Problems",
        FilesBottomPanel::Config => "Config",
        FilesBottomPanel::TestResults => "Test results",
        FilesBottomPanel::Dependencies => "Dependencies",
        FilesBottomPanel::PullRequest => "Pull request",
        FilesBottomPanel::Browser => "Browser",
    }
}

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
        (FilesBottomPanel::Dependencies, "Dependencies", None),
        (FilesBottomPanel::PullRequest, "Pull request", None),
    ];
    let tabs: Vec<(FilesBottomPanel, String)> = tabs
        .into_iter()
        .map(|(tab, label, count)| {
            let label = count
                .filter(|count| *count > 0)
                .map_or_else(|| label.to_string(), |count| format!("{label} {count}"));
            (tab, label)
        })
        .collect();
    let tab_row = row![
        strip(look, tabs, app.files.bottom_panel),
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
    // An open panel is resized by its top edge, like the columns beside it.
    let edge: Element<'_, Msg> = if app.files.bottom_panel_open {
        ui::region(
            p.chrome,
            ui::splitter(
                &look,
                ui::SplitAxis::Horizontal,
                ui::SeamEdge::Start,
                "Resize panel",
                Msg::Files(FilesMsg::BottomPanelResizeStart),
                Msg::Files(FilesMsg::BottomPanelResizeEnd),
            ),
        )
        .width(Length::Fill)
        .into()
    } else {
        ui::seam(&look)
    };
    let mut panel = column![
        edge,
        ui::region(p.chrome, tab_row)
            .align_y(iced::Alignment::Center)
            .height(Length::Fixed(38.0))
            .width(Length::Fill)
    ];
    if app.files.bottom_panel_open {
        let body = match app.files.bottom_panel {
            FilesBottomPanel::Run => {
                iced::widget::container(super::files_debug::panel(&app.files.debug, p))
                    .padding(iced::Padding::from([ui::tokens::SP2, 0.0]).left(ui::tokens::SP4))
                    .into()
            }
            FilesBottomPanel::Problems => super::files_view::problems(&app.files, &look, counts),
            FilesBottomPanel::Config => super::files_explorer::config(&app.files, p),
            FilesBottomPanel::Dependencies => super::files_side_tools::dependencies(app, p),
            FilesBottomPanel::PullRequest => super::files_pr_tab::pull_request(app, p),
            FilesBottomPanel::TestResults => {
                super::files_testing::results_view(&app.files.testing, p)
            }
            FilesBottomPanel::Browser => super::files_browser::view(app, p),
        };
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
