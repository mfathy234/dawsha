//! The dialogs of full access and session presets, and the presets in the New session menu.

use crate::app::presets::{PresetDialog, PresetMsg};
use crate::app::{App, Msg};
use crate::settings_start::{full_access_flag, SessionPreset};
use crate::theme::Palette;
use crate::ui::{self, Choice, Ink, Kind, Lead, Look, Role, Verb};
use iced::widget::column;
use iced::Element;

const AGENTS: [crate::pane::Kind; 4] = [
    crate::pane::Kind::Claude,
    crate::pane::Kind::Codex,
    crate::pane::Kind::Antigravity,
    crate::pane::Kind::Shell,
];
/// The width of a dialog's choice lists.
const LIST_WIDTH: f32 = ui::tokens::DIALOG - 2.0 * ui::tokens::SP6;

fn send(message: PresetMsg) -> Msg {
    Msg::Preset(message)
}

/// The presets and "Save as preset…" of the New session menu.
pub(super) fn menu_items<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    let linked = app.link.is_some();
    let mut items: Vec<Element<'a, Msg>> = app
        .settings
        .presets
        .iter()
        .map(|preset| {
            ui::menu_item(
                look,
                Lead::Icon(ui::icons::PLAY),
                format!("Start preset: {}", preset.name),
                None,
                false,
                linked.then(|| send(PresetMsg::Start(preset.id.clone()))),
            )
        })
        .collect();
    items.push(ui::menu_item(
        look,
        Lead::Icon(ui::icons::PLUS),
        "Save as preset…",
        None,
        false,
        Some(send(PresetMsg::AskSave)),
    ));
    items
}

fn save_body<'a>(app: &App, look: &Look, draft: &SessionPreset) -> Vec<Element<'a, Msg>> {
    let name = ui::field(look, "Fix a bug in a fresh worktree", draft.name.clone())
        .label("Name")
        .on_input(|text| send(PresetMsg::Name(text)))
        .on_submit(send(PresetMsg::Confirm));
    let projects = app
        .settings
        .sidebar
        .projects
        .iter()
        .map(|p| Choice::new(p.id.clone(), p.name.clone()))
        .collect();
    let project = ui::select_field(look, projects, &draft.project_id, LIST_WIDTH, |id| {
        send(PresetMsg::Project(id))
    });
    let agents = AGENTS
        .into_iter()
        .map(|kind| Choice::new(kind.label(), kind.label()))
        .collect();
    let agent = ui::select_field(look, agents, draft.agent.label(), LIST_WIDTH, |label| {
        let kind = AGENTS.into_iter().find(|kind| kind.label() == label);
        send(PresetMsg::Agent(kind.unwrap_or(crate::pane::Kind::Claude)))
    });
    let worktree = ui::check(
        look,
        "Start in a new git worktree on its own branch",
        draft.worktree,
        |on| send(PresetMsg::Worktree(on)),
    );
    let prompt = ui::field(
        look,
        "Optional. Typed into the session as soon as it starts.",
        draft.prompt.clone(),
    )
    .label("First prompt")
    .on_input(|text| send(PresetMsg::Prompt(text)))
    .on_submit(send(PresetMsg::Confirm));
    vec![
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "Start the same kind of session again from New session or the command palette.",
        )
        .into(),
        name.into(),
        column![ui::t(look, Role::Label, "Project"), project]
            .spacing(ui::tokens::SP1)
            .into(),
        column![ui::t(look, Role::Label, "Agent"), agent]
            .spacing(ui::tokens::SP1)
            .into(),
        worktree,
        prompt.into(),
    ]
}

pub(super) fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    let cancel = send(PresetMsg::Cancel);
    let confirm = send(PresetMsg::Confirm);
    let (title, rows, action, error) = match app.preset_dialog.as_ref()? {
        PresetDialog::Delete(id) => {
            let preset = app.settings.presets.iter().find(|p| &p.id == id)?;
            let question = ui::confirm(
                &look,
                Verb::Delete,
                "preset",
                &preset.name,
                "will be removed from New session and the command palette. Sessions already started from it are not affected.",
                confirm,
                cancel,
            );
            return Some(ui::dialog_layer(&look, question));
        }
        PresetDialog::FullAccess(kind) => {
            let flag = full_access_flag(*kind)?;
            let rows = vec![
                ui::t(
                    &look,
                    Role::Body,
                    format!("Runs without approval prompts ({flag}). Applies to new sessions."),
                )
                .into(),
                ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::Text2,
                    "With full access enabled, an agent can read and change files and run commands in the project.",
                )
                .into(),
            ];
            (
                format!("Start {} with full access?", kind.label()),
                rows,
                format!("Turn on full access for {}", kind.label()),
                None,
            )
        }
        PresetDialog::Save { draft, error } => (
            "Save as preset".to_string(),
            save_body(app, &look, draft),
            "Save preset".to_string(),
            error.clone(),
        ),
        PresetDialog::Rename { id, name, error } => {
            let preset = app.settings.presets.iter().find(|p| &p.id == id)?;
            let input = ui::field(&look, "Preset name", name.clone())
                .label("Preset name")
                .on_input(|text| send(PresetMsg::Name(text)))
                .on_submit(confirm.clone());
            (
                format!("Rename \u{200E}“{}”", preset.name),
                vec![input.into()],
                "Rename".to_string(),
                error.clone(),
            )
        }
    };
    let mut body = column(rows).spacing(ui::tokens::SP2);
    if let Some(error) = error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error));
    }
    let frame = ui::dialog_frame(
        &look,
        title,
        body.into(),
        vec![
            ui::btn(&look, Kind::Default, "Cancel")
                .on_press(cancel)
                .into(),
            ui::btn(&look, Kind::Primary, action)
                .on_press(confirm)
                .into(),
        ],
    );
    Some(ui::dialog_layer(&look, frame))
}
