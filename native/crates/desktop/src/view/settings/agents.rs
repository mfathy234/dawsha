//! Settings > Agents: the installed agent tools and their versions.

use super::{action, line, toggle, Block, Item, Keys};
use crate::app::orchestrator::OrchestratorMsg;
use crate::app::presets::PresetMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::{MoreMsg, Typed};
use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::settings_start::{full_access_flag, preset_summary};
use crate::ui::{self, icons, Ink, Look, Role};
use iced::widget::{container, row};

fn access_rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    [Kind::Claude, Kind::Codex, Kind::Antigravity]
        .into_iter()
        .filter_map(|kind| {
            let flag = full_access_flag(kind)?;
            let on = app.settings.full_access.on(kind);
            let send = move |on| Msg::Preset(PresetMsg::FullAccess(kind, on));
            Some(line(
                look,
                kind.label(),
                Some(format!("Runs without approval prompts ({flag}).")),
                ui::check(look, "Start with full access", on, send),
                Keys::press(Some(send(!on))),
            ))
        })
        .collect()
}

fn note<'a>(look: &Look, words: &'static str) -> Item<'a> {
    Item::new(
        words,
        container(ui::tc(look, Role::Secondary, Ink::Text2, words))
            .padding([ui::tokens::SP3, ui::tokens::SP4]),
        Keys::default(),
    )
}

fn preset_rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let mut items = Vec::new();
    if app.settings.presets.is_empty() {
        items.push(note(look, "No presets yet."));
    }
    for preset in &app.settings.presets {
        let project = app
            .settings
            .sidebar
            .projects
            .iter()
            .find(|p| p.id == preset.project_id)
            .map(|p| p.name.as_str());
        let rename = Msg::Preset(PresetMsg::AskRename(preset.id.clone()));
        let delete = Msg::Preset(PresetMsg::AskDelete(preset.id.clone()));
        let buttons = row![
            ui::btn(look, ui::Kind::Ghost, "Rename").on_press(rename.clone()),
            ui::btn(look, ui::Kind::Ghost, "Delete").on_press(delete.clone()),
        ]
        .spacing(ui::tokens::SP2);
        items.push(line(
            look,
            preset.name.clone(),
            Some(preset_summary(preset, project)),
            buttons,
            Keys {
                activate: Some(rename),
                back: None,
                next: Some(delete),
            },
        ));
    }
    items
}

fn local_rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let checking = app.settings_screen.local_models.checking;
    let check = Msg::SettingsScreen(SettingsMsg::More(MoreMsg::CheckLocal));
    vec![
        super::behaviour::local_server(app, look, Typed::LmStudioAddress),
        super::behaviour::local_server(app, look, Typed::OllamaAddress),
        action(
            look,
            "Local servers",
            Some("Leave an address empty and Dawsha finds the server itself.".into()),
            if checking {
                "Checking\u{2026}"
            } else {
                "Check again"
            },
            (!checking).then_some(check),
        )
        .icon(icons::REFRESH),
    ]
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let state = &app.agent_versions;
    let on = app.settings.orchestrator.enabled;
    let tools = vec![
        toggle(
            look,
            "Orchestrator",
            Some(
                "Splits one goal of a project into tasks for several agents. Nothing starts until you press Start."
                    .into(),
            ),
            on,
            Some(Msg::Orchestrator(OrchestratorMsg::Enable(!on))),
        ).icon(icons::NAV_MISSIONS),
        super::behaviour::agy(app, look),
    ];
    let mut items = Vec::new();
    for tool in &state.rows {
        let installed = tool.installed.as_deref().unwrap_or("Not installed");
        let latest = if tool.name == "Antigravity CLI" {
            "Not checked for this agent"
        } else {
            tool.latest.as_deref().unwrap_or("Could not check")
        };
        let status = if tool.update_available {
            "Update available"
        } else if tool.installed.is_none() {
            "Not installed"
        } else if tool.name == "Antigravity CLI" {
            "Version checked"
        } else if tool.latest.is_some() {
            "Up to date"
        } else {
            "Could not check latest version"
        };
        items.push(line(
            look,
            tool.name,
            Some(match tool.installed {
                Some(_) => format!("Installed: {installed} · Latest: {latest}"),
                None => format!("Latest: {latest}"),
            }),
            ui::t(look, Role::Secondary, status),
            Keys::default(),
        ));
    }
    let hint = if state.rows.is_empty() && state.checking {
        "Checking installed agent versions…"
    } else if state.rows.is_empty() {
        "No version check has completed yet."
    } else {
        "Installed and latest versions of the command-line agents."
    };
    items.push(
        action(
            look,
            "Installs",
            Some(hint.into()),
            if state.checking {
                "Checking…"
            } else {
                "Check again"
            },
            (!state.checking).then_some(Msg::CheckAgentVersionsAgain),
        )
        .icon(icons::DOWNLOAD),
    );
    vec![
        Block::Group(
            "Full access",
            "Agents that start without asking you first. Applies to new sessions.",
            access_rows(app, look),
        ),
        Block::Group("Tools", "", tools),
        Block::Group("Versions", "", items),
        Block::Group(
            crate::system_words::on("Models on this PC", "Models on this Mac"),
            "Local model servers Dawsha can chat with.",
            local_rows(app, look),
        ),
        Block::Group(
            "Session presets",
            "Save one from New session. Presets start from New session and the command palette.",
            preset_rows(app, look),
        ),
    ]
}
