//! Settings page rows for appearance, startup, notifications, recordings, worktree setup and the MCP servers.

use super::mcp::mcp_body;
use crate::app::{App, Msg};
use crate::recordings::{link_records, unavailable_note};
use crate::services::now_millis;
use crate::settings::{Accent, Theme};
use crate::startup::StartupState;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle};
use crate::updates::{status_line, UpdateMode, UpdateStatus};
use iced::widget::{column, row};
use iced::{Element, Length};

fn font_values(app: &App, slot: ui::fonts::FontSlot) -> (String, Option<String>) {
    let (saved, default) = match slot {
        ui::fonts::FontSlot::Interface => (app.settings.ui_font.as_deref(), "Geist"),
        ui::fonts::FontSlot::Code => (app.settings.code_font.as_deref(), "JetBrains Mono"),
        ui::fonts::FontSlot::Arabic => (app.settings.arabic_font.as_deref(), "Dawsha Arabic"),
    };
    match app.font_families.as_deref() {
        Some(families) => {
            let resolved = crate::font_list::resolve_choice(saved, families, default);
            (resolved.family, resolved.warning)
        }
        None => (saved.unwrap_or(default).to_string(), None),
    }
}

fn font_row(
    app: &App,
    look: &Look,
    slot: ui::fonts::FontSlot,
    label: &'static str,
    hint: &'static str,
) -> Element<'static, Msg> {
    let (family, warning) = font_values(app, slot);
    let selected = ui::select_button(
        look,
        &family,
        app.font_menu == Some(slot),
        Msg::FontMenu(slot),
    );
    let mut parts = vec![ui::setting_row(look, label, Some(hint.into()), selected)];
    if let Some(message) = warning {
        parts.push(ui::callout(
            look,
            crate::ui::Severity::Warning,
            message,
            None,
        ));
    }
    iced::widget::column(parts).spacing(ui::tokens::SP1).into()
}

fn font_rows(app: &App, look: &Look) -> Element<'static, Msg> {
    let rows = vec![
        font_row(
            app,
            look,
            ui::fonts::FontSlot::Interface,
            "Interface font",
            "Menus, buttons, cards and lists",
        ),
        font_row(
            app,
            look,
            ui::fonts::FontSlot::Code,
            "Code and terminal font",
            "Terminals, the editor and code views",
        ),
        font_row(
            app,
            look,
            ui::fonts::FontSlot::Arabic,
            "Arabic font",
            "Arabic text in the interface and in panes",
        ),
    ];
    let reset = ui::setting_row(
        look,
        "Fonts go back to the ones Dawsha ships with.",
        None,
        ui::btn(look, Kind::Default, "Reset fonts").on_press(Msg::ResetFonts),
    );
    ui::card_headed(
        look,
        "Fonts",
        vec![],
        column![font_rows_panel(look, rows), font_preview(app, look), reset,]
            .spacing(ui::tokens::SP4),
    )
    .into()
}

fn connected_accounts(app: &App, p: Palette) -> Element<'static, Msg> {
    use dawsha_devops::model::{AccountState, ProviderKind, Via};

    let look = Look::new(p);
    let state = &app.devops_accounts;
    let mut rows = column![].spacing(ui::tokens::SP2);
    if let Some(error) = &state.error {
        rows = rows.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    if state.accounts.is_empty() && state.busy {
        rows = rows.push(ui::loading(&look, "Checking connections…"));
    } else if state.accounts.is_empty() {
        rows = rows.push(ui::empty_line(
            &look,
            "No provider accounts were found in the current projects.",
        ));
    }
    for account in &state.accounts {
        let provider = match account.provider {
            ProviderKind::Github => "GitHub",
            ProviderKind::Azure => "Azure DevOps",
        };
        let scope = account.org.as_ref().map_or_else(
            || account.host.clone(),
            |org| format!("{} / {org}", account.host),
        );
        let status = if account.invalid_token {
            "The personal access token is invalid or expired.".to_string()
        } else {
            match account.state {
                AccountState::Connected => format!(
                    "Connected through {}{}.",
                    if account.via == Some(Via::Token) {
                        "a personal access token"
                    } else {
                        "the CLI"
                    },
                    account
                        .account
                        .as_ref()
                        .map_or_else(String::new, |name| format!(" as {name}"))
                ),
                AccountState::SignedOut => "Signed out. Run the command and check again.".into(),
                AccountState::CliMissing => format!("CLI missing. Install the {provider} CLI."),
                AccountState::MissingPermission => "Missing permission to read the project.".into(),
                AccountState::Unavailable => "Connection unavailable. Check again.".into(),
            }
        };
        let target = crate::devops_accounts::target(account);
        let can_save = account.provider == ProviderKind::Github || account.org.is_some();
        let remove = ui::btn(&look, Kind::DangerQuiet, "Remove saved token")
            .on_press(Msg::AskRemoveDevopsToken(target.clone()));
        let edit = ui::btn(&look, Kind::Default, "Use a token instead")
            .on_press(Msg::EditDevopsToken(target.clone()));
        let controls: Element<'static, Msg> = match (account.has_token, can_save) {
            (true, true) => row![remove, edit].spacing(ui::tokens::SP2).wrap().into(),
            (true, false) => row![remove].spacing(ui::tokens::SP2).wrap().into(),
            (false, true) => row![edit].spacing(ui::tokens::SP2).wrap().into(),
            (false, false) => row![].spacing(ui::tokens::SP2).wrap().into(),
        };
        rows = rows.push(ui::setting_row(
            &look,
            format!("{provider} / {scope}"),
            Some(status),
            controls,
        ));
        if state.editing.as_ref() == Some(&target) {
            rows = rows.push(
                column![
                    ui::field(&look, "Personal access token", state.token.clone())
                        .label(format!("Token for {scope}"))
                        .help("The token stays encrypted on this computer and is checked before it is saved.")
                        .secure()
                        .on_input(Msg::DevopsTokenDraft),
                    row![
                        ui::btn(&look, Kind::Primary, "Check and save token")
                            .on_press_maybe((!state.busy).then_some(Msg::SaveDevopsToken)),
                        ui::btn(&look, Kind::Ghost, "Cancel")
                            .on_press(Msg::CancelDevopsTokenEdit),
                    ]
                    .spacing(ui::tokens::SP2)
                    .wrap(),
                ]
                .spacing(ui::tokens::SP2),
            );
        }
    }
    ui::card_headed(
        &look,
        "Connected accounts",
        vec![ui::btn(&look, Kind::Default, "Check again")
            .on_press_maybe((!state.busy).then_some(Msg::ReadDevopsAccounts))
            .into()],
        rows,
    )
    .into()
}

fn instructions_panel<'a>(app: &'a App, p: Palette) -> Element<'a, Msg> {
    let look = ui::Look::new(p);
    let state = &app.instructions;
    let mut rows = column![ui::t(
        &look,
        Role::Secondary,
        "Project instruction files read by Claude Code and Codex CLI."
    )]
    .spacing(ui::tokens::SP2);
    if app.settings.folder.is_none() {
        rows = rows.push(ui::empty_line(
            &look,
            "Choose a project folder to manage its instruction files.",
        ));
    }
    for name in [
        crate::instruction_files::FileName::Claude,
        crate::instruction_files::FileName::Agents,
    ] {
        let label = name.as_str();
        let entry = state.entries.iter().find(|entry| entry.name == name);
        let status = entry.map_or_else(
            || {
                if state.loading {
                    "Checking…".into()
                } else {
                    "Not read yet".into()
                }
            },
            |entry| {
                entry.error.clone().unwrap_or_else(|| {
                    if entry.exists {
                        format!("{} bytes", entry.stamp.map_or(0, |stamp| stamp.size))
                    } else {
                        "Missing".into()
                    }
                })
            },
        );
        let can_edit = entry.is_none_or(|item| item.error.is_none());
        let mut actions: Vec<Element<'static, Msg>> = Vec::new();
        if can_edit {
            actions.push(
                ui::btn(
                    &look,
                    Kind::Default,
                    if entry.is_some_and(|item| item.exists) {
                        "Edit"
                    } else {
                        "Create"
                    },
                )
                .on_press(Msg::EditInstruction(name))
                .into(),
            );
        }
        if entry.is_some_and(|item| item.exists && item.error.is_none()) {
            actions.push(
                ui::btn(&look, Kind::Default, "Open file")
                    .on_press(Msg::OpenInstruction(name))
                    .into(),
            );
        }
        rows = rows.push(ui::setting_row(
            &look,
            label,
            Some(status),
            iced::widget::Row::with_children(actions)
                .spacing(ui::tokens::SP2)
                .wrap(),
        ));
    }
    if let Some(name) = state.editing {
        rows = rows.push(ui::t(
            &look,
            Role::Label,
            format!("Editing {}", name.as_str()),
        ));
        rows = rows.push(ui::code_editor(
            &look,
            &state.editor,
            Msg::InstructionEdit,
            190.0,
        ));
        let mut actions: Vec<Element<'static, Msg>> = vec![
            ui::btn(&look, Kind::Primary, "Save")
                .on_press_maybe(
                    crate::instruction_files::is_dirty(state).then_some(Msg::SaveInstruction),
                )
                .into(),
            ui::btn(&look, Kind::Default, "Close")
                .on_press(Msg::AskDiscardInstruction)
                .into(),
        ];
        if let Some(message) = &state.conflict {
            rows = rows.push(ui::callout(
                &look,
                ui::Severity::Warning,
                message.clone(),
                None,
            ));
            actions.push(
                ui::btn(&look, Kind::Default, "Reload")
                    .on_press(Msg::ReloadInstruction)
                    .into(),
            );
            actions.push(
                ui::btn(&look, Kind::DangerQuiet, "Overwrite…")
                    .on_press(Msg::AskOverwriteInstruction)
                    .into(),
            );
        }
        rows = rows.push(
            iced::widget::Row::with_children(actions)
                .spacing(ui::tokens::SP2)
                .wrap(),
        );
    }
    if let Some(error) = &state.error {
        rows = rows.push(ui::error_block(
            &look,
            "Instruction file",
            error.clone(),
            None,
            vec![],
        ));
    }
    ui::card_headed(&look, "Project instructions", vec![], rows).into()
}

fn agent_rules_panel(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let state = &app.agent_settings;
    let mut rows = column![ui::t(
        &look,
        Role::Secondary,
        "Rules that recognize when an agent is waiting, working or idle."
    )]
    .spacing(ui::tokens::SP2);
    if let Some(info) = &state.rules_info {
        rows = rows.push(ui::setting_row(
            &look,
            "Rules file",
            Some(info.path.display().to_string()),
            row![
                ui::btn(&look, Kind::Default, "Open file").on_press(Msg::OpenAgentRules),
                ui::btn(&look, Kind::Default, "Reload")
                    .on_press_maybe((!state.rules_busy).then_some(Msg::ReloadAgentRules)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        ));
        rows = rows.push(ui::t(
            &look,
            Role::Caption,
            if info.exists {
                format!(
                    "{} built-in rules and {} loaded.",
                    info.built_in, info.loaded
                )
            } else {
                format!(
                    "{} built-in rules loaded. Your file is created when you press Open file.",
                    info.built_in
                )
            },
        ));
        for error in &info.errors {
            rows = rows.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
        }
    } else {
        rows = rows.push(ui::loading(&look, "Checking agent rules…"));
    }
    ui::card_headed(&look, "Agent rules", vec![], rows).into()
}

fn agent_features_panel(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let state = &app.agent_settings;
    let mut rows = column![ui::t(
        &look,
        Role::Secondary,
        "Claude Code feature switches saved in settings.json."
    )]
    .spacing(ui::tokens::SP2);
    for id in [
        crate::agent_settings::FeatureId::TodoTools,
        crate::agent_settings::FeatureId::Tasks,
    ] {
        let on = state
            .features
            .iter()
            .any(|feature| feature.id == id && feature.on);
        let toggle = ui::toggle(&look, on, move |enabled| Msg::SetAgentFeature(id, enabled));
        rows = rows.push(ui::setting_row(
            &look,
            id.label(),
            Some(id.description().into()),
            toggle,
        ));
    }
    if let Some(path) = &state.features_file {
        rows = rows.push(ui::t(&look, Role::Caption, path.display().to_string()));
    }
    if let Some(error) = &state.features_error {
        rows = rows.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    ui::card_headed(&look, "Claude Code features", vec![], rows).into()
}

fn agent_versions_panel(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let state = &app.agent_versions;
    let mut rows = column![].spacing(ui::tokens::SP2);
    if state.rows.is_empty() && state.checking {
        rows = rows.push(ui::loading(&look, "Checking installed agent versions…"));
    } else if state.rows.is_empty() {
        rows = rows.push(ui::empty_line(&look, "No version check has completed yet."));
    }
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
        rows = rows.push(ui::setting_row(
            &look,
            tool.name,
            Some(format!(
                "{status} · Installed: {installed} · Latest: {latest}"
            )),
            ui::chip(
                &look,
                if tool.update_available {
                    crate::ui::Tone::Needs
                } else {
                    crate::ui::Tone::Muted
                },
                status,
            ),
        ));
    }
    ui::card_headed(
        &look,
        "Agent versions",
        vec![ui::btn(
            &look,
            Kind::Default,
            if state.checking {
                "Checking…"
            } else {
                "Check again"
            },
        )
        .on_press_maybe((!state.checking).then_some(Msg::CheckAgentVersions))
        .into()],
        rows,
    )
    .into()
}

fn font_rows_panel(look: &Look, rows: Vec<Element<'static, Msg>>) -> Element<'static, Msg> {
    ui::panel(look, rows)
}

fn font_preview(app: &App, look: &Look) -> Element<'static, Msg> {
    let (interface, _) = font_values(app, ui::fonts::FontSlot::Interface);
    let (code, _) = font_values(app, ui::fonts::FontSlot::Code);
    let (arabic, _) = font_values(app, ui::fonts::FontSlot::Arabic);
    let size = app.settings.font_size;
    let interface_font = ui::fonts::named_font(ui::select::actual_family(&interface));
    let code_font = ui::fonts::named_font(ui::select::actual_family(&code));
    let arabic_font = ui::fonts::named_font(ui::select::actual_family(&arabic));
    let card = ui::card(
        look,
        column![
            ui::sample(
                look,
                Role::CardTitle,
                interface_font,
                size,
                "Good afternoon"
            ),
            ui::sample(
                look,
                Role::Secondary,
                interface_font,
                size,
                "3 sessions need you · 2 pull requests ready"
            ),
            row![
                ui::chip(look, ui::Tone::Accent, "Working"),
                ui::chip(look, ui::Tone::Needs, "Needs you")
            ]
            .spacing(ui::tokens::SP1)
            .wrap()
        ]
        .spacing(ui::tokens::SP2),
    );
    let terminal = ui::card(
        look,
        column![
            ui::sample(
                look,
                Role::Mono,
                code_font,
                size,
                "PS C:\\demo-project> cargo test -q"
            ),
            ui::sample(look, Role::Mono, code_font, size, "running 412 tests"),
            ui::sample(
                look,
                Role::Mono,
                code_font,
                size,
                "test result: ok. 412 passed; 0 failed"
            )
        ]
        .spacing(ui::tokens::SP1),
    );
    let arabic_text = ui::sample(
        look,
        Role::Body,
        arabic_font,
        size,
        "مرحبا، هذه الجلسة تنتظر ردك على سؤال الصلاحيات",
    );
    ui::card_headed(
        look,
        "Preview",
        vec![],
        column![
            card,
            terminal,
            iced::widget::container(arabic_text)
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Right)
        ]
        .spacing(ui::tokens::SP3),
    )
    .into()
}

fn font_popup(app: &App, look: &Look, slot: ui::fonts::FontSlot) -> Element<'static, Msg> {
    let (selected, _) = font_values(app, slot);
    ui::popup_layer(
        ui::select_menu(
            look,
            ui::select::MenuData {
                slot,
                families: app.font_families.as_deref(),
                loading: app.font_families_loading,
                query: &app.font_search,
                selected: &selected,
                show_all: app.show_all_fonts,
            },
            ui::select::MenuActions {
                on_search: Box::new(Msg::FontSearch),
                on_select: Box::new(move |name| Msg::PickFont(slot, name)),
                on_show_all: Box::new(Msg::ShowAllFonts),
                on_clear: Msg::FontSearch(String::new()),
            },
        ),
        ui::Anchor::TopEnd(ui::tokens::SP4),
        Msg::FontMenu(slot),
    )
}

/// The status bridge row: whether Claude Code reports session status to Dawsha, and a button to change it.
pub(super) fn bridge_row(app: &App, look: Look) -> Element<'static, Msg> {
    use crate::bridge::BridgeAction;
    let (state, action) = match &app.bridge {
        Some(b) if b.error.is_some() => ("Settings file has a problem", None),
        Some(b) if b.installed => ("Installed", Some(("Remove", BridgeAction::Remove))),
        Some(_) => ("Not installed", Some(("Install", BridgeAction::Install))),
        None => ("Claude Code folder not found", None),
    };
    let control: Element<'_, Msg> = if let Some((label, action)) = action {
        ui::btn(&look, Kind::Default, label)
            .size(ui::Size::Sm)
            .on_press(Msg::AskBridge(action))
            .into()
    } else {
        ui::t(&look, Role::Secondary, state).into()
    };
    ui::setting_row(
        &look,
        "Session status from Claude Code",
        Some(state.to_string()),
        control,
    )
}

fn update_row(app: &App, look: Look) -> Element<'static, Msg> {
    let state = &app.update;
    let busy = matches!(
        state.status,
        UpdateStatus::Checking | UpdateStatus::Downloading
    );
    let checkable = state.mode != UpdateMode::Dev && !busy;
    let now = u64::try_from(now_millis()).unwrap_or(0);
    ui::setting_row(
        &look,
        "Updates",
        Some(status_line(state, now)),
        ui::btn(&look, Kind::Default, "Check now")
            .size(ui::Size::Sm)
            .on_press_maybe(checkable.then_some(Msg::CheckUpdates)),
    )
}

fn startup_row(app: &App, look: Look) -> Element<'static, Msg> {
    let control: Element<'_, Msg> = match app.startup {
        Some(StartupState {
            supported: true,
            enabled,
        }) => ui::segmented(
            &look,
            SegStyle::Accent,
            true,
            vec![
                ui::segment("On", enabled, Msg::SetStartWithWindows(true)),
                ui::segment("Off", !enabled, Msg::SetStartWithWindows(false)),
            ],
        ),
        Some(_) => ui::t(&look, Role::Secondary, "Installed build only").into(),
        None => ui::loading(&look, "Checkingâ€¦"),
    };
    ui::setting_row(&look, "Start with Windows", None, control)
}

fn clipboard_row(app: &App, look: Look) -> Element<'static, Msg> {
    let control = ui::segmented(
        &look,
        SegStyle::Accent,
        true,
        vec![
            ui::segment(
                "On",
                app.settings.clipboard_history,
                Msg::SetClipboardHistory(true),
            ),
            ui::segment(
                "Off",
                !app.settings.clipboard_history,
                Msg::SetClipboardHistory(false),
            ),
        ],
    );
    ui::setting_row(
        &look,
        "Keep copied text in clipboard history",
        None,
        control,
    )
}

fn notify_row(app: &App, look: Look) -> Element<'static, Msg> {
    let control = ui::segmented(
        &look,
        SegStyle::Accent,
        true,
        vec![
            ui::segment("On", app.settings.notify_needs, Msg::SetNotifyNeeds(true)),
            ui::segment(
                "Off",
                !app.settings.notify_needs,
                Msg::SetNotifyNeeds(false),
            ),
        ],
    );
    ui::setting_row(&look, "Notify when a session needs you", None, control)
}

fn limit_warning_row(app: &App, look: Look) -> Element<'static, Msg> {
    let enabled = app.settings.warn_usage_limits;
    let control = ui::segmented(
        &look,
        SegStyle::Accent,
        true,
        vec![
            ui::segment("On", enabled, Msg::SetWarnUsageLimits(true)),
            ui::segment("Off", !enabled, Msg::SetWarnUsageLimits(false)),
        ],
    );
    ui::setting_row(&look, "Warn me before a usage limit", None, control)
}

fn record_row(app: &App, look: Look) -> Element<'static, Msg> {
    let on = app.settings.record_sessions;
    let supported = link_records(app.link.as_ref());
    let control: Element<'_, Msg> = if supported {
        ui::segmented(
            &look,
            SegStyle::Accent,
            true,
            vec![
                ui::segment("On", on, Msg::SetRecordSessions(true)),
                ui::segment("Off", !on, Msg::SetRecordSessions(false)),
            ],
        )
    } else {
        ui::t(&look, Role::Secondary, if on { "On" } else { "Off" }).into()
    };
    ui::setting_row(
        &look,
        "Record sessions",
        unavailable_note(supported).map(str::to_string),
        control,
    )
}

fn theme_rows(app: &App, look: Look) -> Element<'static, Msg> {
    let cards = Theme::ALL.into_iter().map(|theme| {
        ui::theme_card::theme_card(
            &look,
            crate::theme::palette(theme, app.settings.accent),
            theme.name(),
            app.settings.theme == theme,
            Msg::SetTheme(theme),
        )
    });
    ui::card_headed(
        &look,
        "Theme",
        vec![],
        iced::widget::Row::with_children(cards)
            .spacing(ui::tokens::SP3)
            .wrap()
            .vertical_spacing(ui::tokens::SP3),
    )
    .into()
}

fn setup_rows<'a>(app: &'a App, look: Look) -> Element<'a, Msg> {
    let setup_folder = app.settings.folder.as_deref();
    let mut suggestions = row![].spacing(ui::tokens::SP2);
    for choice in &app.setup_commands {
        suggestions = suggestions.push(
            ui::btn(&look, Kind::Default, choice.command.clone())
                .size(ui::Size::Sm)
                .on_press(Msg::SetupCommandSuggestion(choice.command.clone())),
        );
    }
    ui::card_headed(
        &look,
        "Worktree setup",
        vec![],
        column![
            ui::t(&look, Role::Secondary, "New worktrees get their own copies of your local files. Setup runs in the session terminal before the agent starts."),
            ui::code_editor(&look, &app.setup_patterns_editor, Msg::SetupPatternsEdit, 112.0),
            ui::t(&look, Role::Secondary, "Saved in .worktreeinclude in the main checkout. Use .gitignore patterns, # comments and ! exclusions. Only ignored files inside the repository are copied, up to 50 MB."),
            ui::btn(&look, Kind::Default, "Save local files")
                .on_press_maybe(setup_folder.map(|_| Msg::SaveWorktreeInclude)),
            ui::t(&look, Role::Label, "Setup command"),
            ui::code_editor(&look, &app.setup_command_editor, Msg::SetupCommandEdit, 112.0),
            suggestions.wrap(),
            ui::t(&look, Role::Secondary, if setup_folder.is_some() {
                "Type your commands, one per line. Commands run in Command Prompt. Clear this field to skip setup. This choice stays in Dawsha for this project."
            } else {
                "Choose a project folder to set its setup command."
            }),
            ui::t(&look, Role::Secondary, "Setup command must be 8,000 characters or fewer."),
            ui::btn(&look, Kind::Default, "Save setup")
                .on_press_maybe(setup_folder.map(|_| Msg::SaveSetupCommand)),
        ]
        .spacing(ui::tokens::SP3),
    )
    .into()
}

fn mcp_section(app: &App, p: Palette, look: Look) -> Element<'_, Msg> {
    ui::card_headed(
        &look,
        "MCP",
        vec![],
        column![
            ui::t(
                &look,
                Role::Secondary,
                "The MCP servers each agent is set up with."
            ),
            mcp_body(app, p),
        ]
        .spacing(ui::tokens::SP3),
    )
    .into()
}

pub(super) fn settings_panel(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let s = &app.settings;
    let accent = ui::setting_row(
        &look,
        "Accent",
        None,
        ui::segmented(
            &look,
            SegStyle::Accent,
            true,
            vec![
                ui::segment(
                    "Emerald",
                    s.accent == Accent::Emerald,
                    Msg::SetAccent(Accent::Emerald),
                ),
                ui::segment(
                    "Ember",
                    s.accent == Accent::Ember,
                    Msg::SetAccent(Accent::Ember),
                ),
            ],
        ),
    );
    let font = ui::setting_row(
        &look,
        "Font size",
        Some(format!("{}", s.font_size)),
        row![
            ui::btn(&look, Kind::Ghost, "âˆ’").on_press(Msg::FontSize(s.font_size - 1.0)),
            ui::btn(&look, Kind::Ghost, "+").on_press(Msg::FontSize(s.font_size + 1.0)),
        ]
        .spacing(ui::tokens::SP1),
    );
    let confirm = ui::setting_row(
        &look,
        "Ask before closing a running session",
        None,
        ui::segmented(
            &look,
            SegStyle::Accent,
            true,
            vec![
                ui::segment("On", s.confirm_close, Msg::SetConfirmClose(true)),
                ui::segment("Off", !s.confirm_close, Msg::SetConfirmClose(false)),
            ],
        ),
    );
    let companion = ui::setting_row(
        &look,
        "Pip, the companion",
        None,
        ui::segmented(
            &look,
            SegStyle::Accent,
            true,
            vec![
                ui::segment("On", s.companion, Msg::SetCompanion(true)),
                ui::segment("Off", !s.companion, Msg::SetCompanion(false)),
            ],
        ),
    );
    let shell = s
        .shell
        .clone()
        .unwrap_or_else(|| "PowerShell (default)".into());
    let rows = vec![
        accent,
        font,
        confirm,
        notify_row(app, look),
        limit_warning_row(app, look),
        clipboard_row(app, look),
        startup_row(app, look),
        record_row(app, look),
        update_row(app, look),
        companion,
        ui::setting_row(&look, "Shell", None, ui::t(&look, Role::Secondary, shell)),
        bridge_row(app, look),
    ];
    let body = column![
        theme_rows(app, look),
        font_rows(app, &look),
        ui::panel(&look, rows),
        setup_rows(app, look),
        mcp_section(app, p, look),
        connected_accounts(app, p),
        instructions_panel(app, p),
        agent_rules_panel(app, p),
        agent_features_panel(app, p),
        agent_versions_panel(app, p),
        ui::tc(
            &look,
            Role::Caption,
            Ink::Text3,
            "Saved to settings.json in the Dawsha Native data folder."
        )
    ]
    .spacing(ui::tokens::SP6)
    .max_width(ui::tokens::MEASURE + 160.0);
    let page = column![
        ui::page_header(
            &look,
            "Settings",
            Some("Preferences for Dawsha.".into()),
            vec![ui::btn(&look, Kind::Primary, "Done")
                .on_press(Msg::ToggleSettings)
                .into()]
        ),
        ui::page_scroll(
            &look,
            Some(scroll_id()),
            iced::widget::container(body).center_x(Length::Fill),
        )
    ];
    // A full page under the top bar, on the app background, so nothing behind shows through.
    let content: Element<'_, Msg> = if let Some(slot) = app.font_menu {
        iced::widget::stack![page, font_popup(app, &look, slot)].into()
    } else {
        page.into()
    };
    iced::widget::opaque(
        iced::widget::container(
            ui::region(p.bg, content)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .padding(iced::Padding {
            top: crate::theme::TOP_ROW,
            ..iced::Padding::ZERO
        }),
    )
}

/// The Settings page's scroll area.
pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-page")
}
