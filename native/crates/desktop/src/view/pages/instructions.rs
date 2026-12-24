//! The Instructions tab: the two instruction files, the editor and the shared text.

use crate::app::pages::{plan, InstructionsMsg, PageMsg, FILES};
use crate::app::{App, Msg};
use crate::instruction_files::{self, FileName};
use crate::projects_page;
use crate::ui::tokens::{SP1, SP2, SP3, SP4};
use crate::ui::{self, Ground, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length, Padding};

/// The width the "Project" label and its gap take before the picker.
const PROJECT_LABEL: f32 = 56.0;
const NAME: f32 = 200.0;
const EDITOR: f32 = 320.0;
const SHARED: f32 = 132.0;

fn send(message: InstructionsMsg) -> Msg {
    Msg::Page(PageMsg::Instructions(message))
}

fn agent(name: FileName) -> &'static str {
    match name {
        FileName::Claude => "Claude Code",
        FileName::Agents => "Codex CLI",
    }
}

fn size_text(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        _ => format!("{:.1} KB", bytes as f64 / 1024.0),
    }
}

pub(super) fn tab<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let lede = ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        "The instruction files your agents read from the project folder: CLAUDE.md and AGENTS.md.",
    );
    let projects = crate::app::sidebar::projects(app);
    let Some(folder) = app.pages.instructions.folder.clone() else {
        return column![
            lede,
            ui::empty_line(look, "Add a project to edit its instructions.")
        ]
        .spacing(SP3)
        .into();
    };
    let choices = projects
        .iter()
        .map(|p| ui::Choice::new(p.folder.clone(), ui::ltr(&p.name)))
        .collect();
    let pick = row![
        ui::line(look, Role::Label, Ink::Text, "Project"),
        ui::select_field(
            look,
            choices,
            &folder,
            super::content_width(app) - PROJECT_LABEL,
            |folder| send(InstructionsMsg::Project(folder))
        ),
    ]
    .spacing(SP3)
    .align_y(Vertical::Center);
    let state = &app.instructions;
    let mut body = column![lede, pick].spacing(SP3);
    if let Some(error) = &state.error {
        body = body.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    body = body.push(rows(app, look));
    if state.editing.is_some() {
        body = body.push(editor(app, look));
    }
    body.push(shared(app, look)).into()
}

fn rows(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut rows = Column::new();
    for name in FILES {
        let entry = app.instructions.entries.iter().find(|e| e.name == name);
        let detail = match entry {
            None => "Reading…".to_string(),
            Some(entry) => match (&entry.error, entry.stamp) {
                (Some(error), _) => error.clone(),
                (None, Some(stamp)) if entry.exists => format!(
                    "{} · {}",
                    size_text(stamp.size),
                    projects_page::when(i64::try_from(stamp.modified_ms).unwrap_or(0))
                ),
                _ => "missing".to_string(),
            },
        };
        let exists = entry.is_some_and(|e| e.exists);
        let label = if exists { "Edit" } else { "Create" };
        let mut line = row![
            column![
                ui::line(look, Role::CardTitle, Ink::Text, name.as_str()),
                ui::line(look, Role::Secondary, Ink::Text2, agent(name)),
            ]
            .spacing(SP1)
            .width(Length::Fixed(NAME)),
            container(ui::fill_line(look, Role::Body, Ink::Text2, detail)).width(Length::Fill),
            ui::btn(look, Kind::Ghost, label)
                .on_press_maybe(entry.map(|_| Msg::EditInstruction(name))),
        ]
        .spacing(SP2)
        .align_y(Vertical::Center);
        if exists {
            line = line
                .push(ui::btn(look, Kind::Ghost, "Open file").on_press(Msg::OpenInstruction(name)));
        }
        rows = rows
            .push(container(line).padding(Padding::from([SP3, 0.0])))
            .push(ui::seam(look));
    }
    rows.into()
}

fn editor<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.instructions;
    let Some(name) = state.editing else {
        return Space::new().into();
    };
    let exists = state.stamp.is_some();
    let title = if exists {
        name.as_str().to_string()
    } else {
        format!("{} (new file)", name.as_str())
    };
    let dirty = instruction_files::is_dirty(state);
    let head = row![
        ui::line(look, Role::CardTitle, Ink::Text, title),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            if dirty {
                "Unsaved changes"
            } else {
                "No changes"
            }
        ),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Revert")
            .size(Size::Sm)
            .on_press_maybe(dirty.then_some(Msg::ReloadInstruction)),
        ui::btn(look, Kind::Primary, "Save")
            .size(Size::Sm)
            .on_press_maybe((dirty || !exists).then_some(Msg::SaveInstruction)),
        ui::btn(look, Kind::Ghost, "Close")
            .size(Size::Sm)
            .on_press(Msg::AskDiscardInstruction),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let mut body = column![head].spacing(SP2);
    if let Some(conflict) = &state.conflict {
        body = body.push(
            row![
                ui::tc(
                    look,
                    Role::Body,
                    Ink::Danger,
                    format!("{conflict} Your edits were not saved.")
                ),
                ui::btn(look, Kind::Ghost, "Reload")
                    .size(Size::Sm)
                    .on_press(Msg::ReloadInstruction),
                ui::btn(look, Kind::DangerQuiet, "Overwrite")
                    .on_press(Msg::AskOverwriteInstruction),
            ]
            .spacing(SP2)
            .align_y(Vertical::Center),
        );
    }
    body.push(ui::area(
        look,
        &state.editor,
        "",
        Msg::InstructionEdit,
        EDITOR,
        Ground::Well,
    ))
    .into()
}

fn shared<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.pages.instructions;
    let text = state.shared.text();
    let mut body = column![
        ui::t(look, Role::SectionTitle, "Shared instructions"),
        ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            "Write it once. Dawsha keeps it between dawsha:shared markers in each file; text outside the markers is never touched."
        ),
        ui::area(
            look,
            &state.shared,
            "",
            |action| send(InstructionsMsg::Shared(action)),
            SHARED,
            Ground::Well,
        ),
    ]
    .spacing(SP3);
    let mut checks = row![].spacing(SP4);
    for (index, (name, file)) in state.files.iter().enumerate() {
        if file.as_ref().is_ok_and(|read| !read.exists) {
            checks = checks.push(ui::check(
                look,
                format!("Create {}", name.as_str()),
                state.create.get(index).copied().unwrap_or_default(),
                move |on| send(InstructionsMsg::Create(index, on)),
            ));
        }
    }
    body = body.push(checks);
    let mut preview = Column::new().spacing(SP1);
    let mut writes = false;
    for ((name, file), create) in state.files.iter().zip(state.create) {
        let (words, next) = plan(file, &text, create);
        writes |= next.is_some();
        preview = preview.push(
            row![
                ui::line(look, Role::CardTitle, Ink::Text, name.as_str()),
                ui::fill_line(look, Role::Body, Ink::Text, words),
            ]
            .spacing(SP1),
        );
    }
    body = body.push(preview);
    match &state.applied {
        Some(Ok(count)) => {
            body = body.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                format!("Shared instructions written to {count} file(s)."),
            ))
        }
        Some(Err(error)) => {
            body = body.push(ui::callout(look, ui::Severity::Error, error.clone(), None))
        }
        None => {}
    }
    body.push(row![ui::btn(look, Kind::Primary, "Apply to all files")
        .on_press_maybe(
            (writes && !state.applying).then(|| send(InstructionsMsg::Apply))
        )])
    .into()
}
