//! The Files status bar with the active caret and project information.

use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Size};
use iced::widget::{row, Space};
use iced::{Element, Length};

/// Draws the one-line status bar below the editor and bottom panel.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let active = app
        .files
        .active_path()
        .and_then(|path| app.files.editors.get(path));
    let caret = active.map(|document| {
        document
            .editor
            .buffer()
            .position_of(document.editor.selections().primary().head)
    });
    let left: Element<'_, Msg> = if let Some(position) = caret {
        row![
            ui::t(
                &look,
                Role::Secondary,
                format!("Ln {}, Col {}", position.line + 1, position.column + 1)
            ),
            ui::t(
                &look,
                Role::Secondary,
                active.map_or("Text", |document| language_name(document.language)),
            ),
        ]
        .spacing(ui::tokens::SP2)
        .into()
    } else {
        ui::empty_line(&look, "")
    };
    let encoding = app
        .files
        .active_path()
        .and_then(|path| app.files.editors.get(path))
        .map(|document| document.encoding.as_str())
        .unwrap_or("UTF-8");
    let branch = if app
        .files
        .listing
        .as_ref()
        .is_some_and(|listing| listing.repo)
    {
        app.files
            .scm
            .status
            .as_ref()
            .and_then(|status| status.info.branch.as_deref())
            .unwrap_or("No Git branch")
    } else {
        ""
    };
    let project = app
        .files
        .folder
        .as_deref()
        .and_then(|folder| std::path::Path::new(folder).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let project_status = match (branch.is_empty(), project.is_empty()) {
        (false, false) => format!("{branch} · {project}"),
        (false, true) => branch.to_string(),
        (true, false) => project,
        (true, true) => String::new(),
    };
    let status = row![
        left,
        Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Ghost, encoding)
            .size(Size::Xs)
            .on_press_maybe(
                app.files
                    .active_path()
                    .map(|_| Msg::Files(FilesMsg::EncodingMenuToggle))
            ),
        ui::t(&look, Role::Secondary, project_status),
    ]
    .spacing(ui::tokens::SP2)
    .padding(iced::Padding::from([0.0, ui::tokens::SP2]))
    .align_y(iced::Alignment::Center)
    .height(Length::Fixed(27.0))
    .width(Length::Fill);
    status.into()
}

fn language_name(language: dawsha_editor::Language) -> &'static str {
    match language {
        dawsha_editor::Language::JavaScript => "JavaScript",
        dawsha_editor::Language::TypeScript => "TypeScript",
        dawsha_editor::Language::Jsx => "JSX",
        dawsha_editor::Language::Tsx => "TSX",
        dawsha_editor::Language::Json => "JSON",
        dawsha_editor::Language::Markdown => "Markdown",
        dawsha_editor::Language::Css => "CSS",
        dawsha_editor::Language::Html => "HTML",
        dawsha_editor::Language::Python => "Python",
        dawsha_editor::Language::Xml => "XML",
        dawsha_editor::Language::Yaml => "YAML",
        dawsha_editor::Language::Sql => "SQL",
        dawsha_editor::Language::CSharp => "C#",
        dawsha_editor::Language::Shell => "Shell",
        dawsha_editor::Language::PowerShell => "PowerShell",
        dawsha_editor::Language::Rust => "Rust",
        dawsha_editor::Language::Plain => "Plain text",
    }
}
