//! The Files right inspector with Outline and Activity tabs.

use crate::app::{App, Msg};
use crate::files_ui::{FilesInspectorTab, FilesMsg};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Kind, Look};
use iced::widget::row;
use iced::{Element, Length};

/// Draws the inspector and its hide or show control.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut controls: Vec<Element<'_, Msg>> = Vec::new();
    let mut tabs = Vec::new();
    if !app.files.inspector_hidden {
        for (tab, label) in [
            (FilesInspectorTab::Outline, "Outline"),
            (FilesInspectorTab::Activity, "Activity"),
        ] {
            tabs.push(ui::tab(
                label,
                app.files.inspector_tab == tab,
                Msg::Files(FilesMsg::InspectorSelect(tab)),
            ));
        }
        if app.files.inspector_tab == FilesInspectorTab::Outline {
            controls.push(ui::icon_btn(
                &look,
                ui::icons::REFRESH,
                "Refresh outline",
                IconSize::Sm,
                false,
                Some(Msg::Files(FilesMsg::OutlineRefresh)),
            ));
        }
    }
    controls.push(ui::icon_btn(
        &look,
        if app.files.inspector_hidden {
            ui::icons::PANEL_LEFT
        } else {
            ui::icons::PANEL_RIGHT
        },
        if app.files.inspector_hidden {
            "Show inspector"
        } else {
            "Hide inspector"
        },
        IconSize::Sm,
        false,
        Some(Msg::Files(FilesMsg::InspectorToggle)),
    ));
    let header = row![ui::tabs_fill(&look, false, tabs)]
        .push(iced::widget::Space::new().width(Length::Fill))
        .push(row(controls).spacing(ui::tokens::SP1))
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center)
        .height(Length::Fixed(38.0));
    let narrow_hidden = app.window.width < 900.0;
    let content = if app.files.inspector_hidden || narrow_hidden {
        ui::empty_line(&look, "")
    } else if app.files.inspector_tab == FilesInspectorTab::Activity {
        super::files_explorer::history(&app.files, p)
    } else {
        outline(app, &look)
    };
    ui::region(p.chrome, iced::widget::column![header, content])
        .width(Length::Fixed(if narrow_hidden {
            0.0
        } else if app.files.inspector_hidden {
            36.0
        } else if app.window.width <= 1100.0 {
            app.files.inspector_width.clamp(200.0, 220.0)
        } else {
            app.files.inspector_width.clamp(200.0, 520.0)
        }))
        .height(Length::Fill)
        .into()
}

fn outline(app: &App, look: &Look) -> Element<'static, Msg> {
    if app.files.outline_loading {
        return ui::loading(look, "Reading the file outline…");
    }
    if let Some(error) = &app.files.outline_error {
        return ui::callout(
            look,
            ui::Severity::Info,
            error.clone(),
            Some(
                ui::btn(look, Kind::Ghost, "Try again")
                    .on_press(Msg::Files(FilesMsg::OutlineRefresh))
                    .into(),
            ),
        );
    }
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return ui::empty_line(look, "Open a file to see its outline.");
    };
    if app.files.outline_symbols.is_empty() {
        return ui::empty_line(look, "Nothing to outline in this file.");
    }
    let rows = app.files.outline_symbols.iter().map(|symbol| {
        let indent = "  ".repeat(symbol.depth);
        ui::list_row(look, format!("{indent}{}", symbol.name))
            .lead(ui::Lead::Element(
                ui::chip(look, ui::Tone::Muted, symbol_mark(&symbol.kind)).into(),
            ))
            .compact()
            .meta(symbol.line.to_string())
            .on_press(Msg::Files(FilesMsg::OutlineOpen(path.clone(), symbol.line)))
            .into()
    });
    ui::scroll(look, iced::widget::column(rows).width(Length::Fill))
}

fn symbol_mark(kind: &str) -> &'static str {
    match kind {
        "class" | "struct" => "C",
        "function" | "method" | "constructor" => "ƒ",
        "interface" | "enum" | "type parameter" => "T",
        "constant" | "variable" => "=",
        _ => "•",
    }
}
