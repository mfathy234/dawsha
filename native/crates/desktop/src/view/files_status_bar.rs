//! The Files status bar with the active caret and project information.

use super::files_view::files_view_ide::typescript_switch;
use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role, Size};
use iced::widget::{container, responsive, row};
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
        ui::btn(
            &look,
            Kind::Ghost,
            format!(
                "Ln {}, Col {} · {}",
                position.line + 1,
                position.column + 1,
                active.map_or("Text", |document| language_name(document.language))
            ),
        )
        .size(Size::Xs)
        .on_press(Msg::Files(FilesMsg::Shell(
            crate::files_shell::ShellMsg::FinderOpen(
                crate::files_shell::FinderMode::Goto,
                crate::files_shell::FinderTab::All,
                ":".to_string(),
            ),
        )))
        .into()
    } else {
        iced::widget::Space::new().into()
    };
    let encoding = app
        .files
        .active_path()
        .and_then(|path| app.files.editors.get(path))
        .map(|document| encoding_label(&document.encoding));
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
    // A narrow window keeps the bar to one line: the explorer's header already names the project.
    let narrow = app.window.width <= 1100.0;
    let project = if narrow { String::new() } else { project };
    let project_status = match (branch.is_empty(), project.is_empty()) {
        (false, false) => format!("{branch} · {project}"),
        (false, true) => branch.to_string(),
        (true, false) => project,
        (true, true) => String::new(),
    };
    let mut status = row![left];
    if let Some(switch) = typescript_switch(&app.files, &look, narrow) {
        status = status.push(switch);
    }
    if let Some(encoding) = encoding {
        status = status.push(
            ui::btn(&look, Kind::Ghost, encoding)
                .size(Size::Xs)
                .on_press(Msg::Files(FilesMsg::EncodingMenuToggle)),
        );
    }
    let status = status
        .push(last_words(look, project_status))
        .spacing(ui::tokens::SP2)
        .padding(iced::Padding::from([0.0, ui::tokens::SP2]))
        .align_y(iced::Alignment::Center)
        .height(Length::Fixed(27.0))
        .width(Length::Fill);
    ui::region(p.chrome, status).into()
}

/// The branch and project at the far end, cut to the room left so the bar stays one line.
fn last_words<'a>(look: Look, words: String) -> Element<'a, Msg> {
    responsive(move |size| {
        let shown = ui::fit_width(&words, size.width, Role::Label, None);
        container(
            ui::tc(&look, Role::Label, ui::Ink::Text2, shown)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .align_right(Length::Fill)
        .center_y(Length::Fill)
        .into()
    })
    .into()
}

/// The name a person reads for an encoding id.
fn encoding_label(id: &str) -> &str {
    crate::file_encoding::CHOICES
        .iter()
        .find(|choice| choice.id == id)
        .map_or(id, |choice| choice.label)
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
        dawsha_editor::Language::GraphQl => "GraphQL",
    }
}
