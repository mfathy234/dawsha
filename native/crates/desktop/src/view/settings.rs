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
    let mut rows = column![ui::setting_row(&look, "Start with Windows", None, control)];
    if app.startup.is_some_and(|state| state.supported) {
        let hidden = ui::segmented(
            &look,
            SegStyle::Accent,
            true,
            vec![
                ui::segment("On", app.settings.start_hidden, Msg::SetStartHidden(true)),
                ui::segment(
                    "Off",
                    !app.settings.start_hidden,
                    Msg::SetStartHidden(false),
                ),
            ],
        );
        rows = rows.push(ui::setting_row(
            &look,
            "Start hidden in the tray",
            None,
            hidden,
        ));
    }
    rows.into()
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

fn notification_sound_row(app: &App, look: &Look) -> Element<'static, Msg> {
    let control = ui::segmented(
        look,
        SegStyle::Accent,
        true,
        vec![
            ui::segment(
                "On",
                app.settings.notification_sound,
                Msg::SetNotificationSound(true),
            ),
            ui::segment(
                "Off",
                !app.settings.notification_sound,
                Msg::SetNotificationSound(false),
            ),
        ],
    );
    ui::setting_row(
        look,
        "Notification sound",
        Some("Play the Windows notification sound".into()),
        control,
    )
}

fn long_command_notifications_row(app: &App, look: &Look) -> Element<'static, Msg> {
    let control = ui::segmented(
        look,
        SegStyle::Accent,
        true,
        vec![
            ui::segment(
                "On",
                app.settings.notify_long_commands,
                Msg::SetLongCommandNotifications(true),
            ),
            ui::segment(
                "Off",
                !app.settings.notify_long_commands,
                Msg::SetLongCommandNotifications(false),
            ),
        ],
    );
    ui::setting_row(
        look,
        "Long shell commands",
        Some("Notify after a shell command runs for 30 seconds".into()),
        control,
    )
}

fn catch_up_row(app: &App, look: &Look) -> Element<'static, Msg> {
    let control = ui::segmented(
        look,
        SegStyle::Accent,
        true,
        vec![
            ui::segment("On", app.settings.catch_up, Msg::SetCatchUp(true)),
            ui::segment("Off", !app.settings.catch_up, Msg::SetCatchUp(false)),
        ],
    );
    ui::setting_row(
        look,
        "Catch up after being away",
        Some("Show sessions that need you after 20 minutes away".into()),
        control,
    )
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

fn remote_access_section(app: &App, look: &Look) -> Element<'static, Msg> {
    let enabled = app.remote_access_enabled;
    let cap_row =
        |label: &'static str, permission: crate::remote_service::RemotePermission, value: bool| {
            ui::setting_row(
                look,
                label,
                None,
                ui::segmented(
                    look,
                    SegStyle::Accent,
                    true,
                    vec![
                        ui::segment("On", value, Msg::SetRemotePermission(permission, true)),
                        ui::segment("Off", !value, Msg::SetRemotePermission(permission, false)),
                    ],
                ),
            )
        };
    let mut body = column![
        ui::setting_row(
            look,
            "Remote access",
            Some(app.remote_status.clone()),
            ui::segmented(
                look,
                SegStyle::Accent,
                true,
                vec![
                    ui::segment("On", enabled, Msg::SetRemoteAccess(true)),
                    ui::segment("Off", !enabled, Msg::SetRemoteAccess(false)),
                ],
            ),
        ),
        ui::t(
            look,
            Role::Secondary,
            "Remote access is off by default. Pairing codes expire after five minutes and can be used once.",
        ),
    ]
    .spacing(ui::tokens::SP3);
    if enabled {
        body = body.push(cap_row(
            "Allow or deny commands",
            crate::remote_service::RemotePermission::Commands,
            app.remote_capabilities.commands,
        ));
        body = body.push(cap_row(
            "Answer questions and plan prompts",
            crate::remote_service::RemotePermission::Answers,
            app.remote_capabilities.answers,
        ));
        body = body.push(cap_row(
            "Send messages and terminal input",
            crate::remote_service::RemotePermission::Messages,
            app.remote_capabilities.messages,
        ));
        body = body.push(cap_row(
            "Start and stop sessions",
            crate::remote_service::RemotePermission::Sessions,
            app.remote_capabilities.sessions,
        ));
        body = body.push(cap_row(
            "Read full terminal output",
            crate::remote_service::RemotePermission::FullOutput,
            app.remote_capabilities.full_output,
        ));
        body = body.push(ui::setting_row(
            look,
            "Reconnect on its own when the tunnel drops",
            None,
            ui::segmented(
                look,
                SegStyle::Accent,
                true,
                vec![
                    ui::segment(
                        "On",
                        app.settings.remote_auto_reconnect,
                        Msg::SetRemoteAutoReconnect(true),
                    ),
                    ui::segment(
                        "Off",
                        !app.settings.remote_auto_reconnect,
                        Msg::SetRemoteAutoReconnect(false),
                    ),
                ],
            ),
        ));
        body = body.push(
            ui::btn(look, Kind::Primary, "Pair a phone")
                .on_press_maybe(enabled.then_some(Msg::CreateRemotePairingCode)),
        );
        if let Some(pairing) = &app.remote_pairing {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_millis())
                .ok()
                .and_then(|millis| u64::try_from(millis).ok())
                .unwrap_or(0);
            let remaining = pairing.expires_at.saturating_sub(now).saturating_add(999) / 1000;
            let mut pairing_content = column![
                ui::t(look, Role::Label, "One-time pairing code"),
                ui::t(look, Role::Mono, pairing.code.clone()),
                ui::t(
                    look,
                    Role::Secondary,
                    format!("Expires in {remaining} seconds.")
                ),
            ]
            .spacing(ui::tokens::SP1);
            if let Some(url) = &app.remote_public_url {
                let target = format!("{url}/#pair={}", pairing.code);
                if let Some(qr) = ui::qr_code::qr_code(&target, look) {
                    pairing_content = pairing_content.push(qr);
                }
                pairing_content = pairing_content.push(ui::t(look, Role::Secondary, url.clone()));
            }
            body = body.push(ui::card(look, pairing_content));
        }
        for device in app.remote_devices.iter().take(64) {
            let name = device.name.clone();
            let detail = format!(
                "Paired {} · last seen {}",
                remote_time(device.paired_at),
                remote_time(device.last_seen_at)
            );
            body = body.push(ui::setting_row(
                look,
                name,
                Some(detail),
                ui::btn(look, Kind::Default, "Remove")
                    .on_press(Msg::AskRemoveRemoteDevice(device.id.clone())),
            ));
        }
    }
    ui::card_headed(look, "Remote access", vec![], body).into()
}

fn remote_time(millis: u64) -> String {
    i64::try_from(millis)
        .ok()
        .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
        .map(|value| value.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| "unknown time".to_owned())
}

fn remote_remove_dialog(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    use crate::ui::Verb;
    let device = app.remote_remove_device.as_ref()?;
    let look = Look::new(p);
    Some(ui::dialog_layer(
        &look,
        ui::confirm(
            &look,
            Verb::Remove,
            "paired device",
            &device.name,
            "will be signed out and lose remote access.",
            Msg::ConfirmRemoveRemoteDevice,
            Msg::CancelRemoveRemoteDevice,
        ),
    ))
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
        notification_sound_row(app, &look),
        long_command_notifications_row(app, &look),
        catch_up_row(app, &look),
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
        remote_access_section(app, &look),
        transfer_card(&look),
        about_card(&look),
        setup_rows(app, look),
        mcp_section(app, p, look),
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
    let content: Element<'_, Msg> = if let Some(dialog) = remote_remove_dialog(app, p) {
        iced::widget::stack![page, dialog].into()
    } else if let Some(slot) = app.font_menu {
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

fn transfer_card(look: &Look) -> Element<'static, Msg> {
    ui::card_headed(
        look,
        "Settings file",
        vec![],
        column![
            ui::t(
                look,
                Role::Secondary,
                "Save a backup or preview settings from another Dawsha export."
            ),
            iced::widget::row![
                ui::btn(look, Kind::Default, "Export settings").on_press(Msg::ExportSettings),
                ui::btn(look, Kind::Default, "Import settings").on_press(Msg::ImportSettings),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        ]
        .spacing(ui::tokens::SP3),
    )
    .into()
}

fn about_card(look: &Look) -> Element<'static, Msg> {
    let info = crate::app_info::app_info();
    ui::card_headed(
        look,
        "About",
        vec![],
        iced::widget::column![
            ui::setting_row(
                look,
                info.name,
                None,
                ui::t(look, Role::Secondary, format!("Version {}", info.version))
            ),
            ui::setting_row(
                look,
                "Platform",
                None,
                ui::t(
                    look,
                    Role::Secondary,
                    format!("{} · {}", info.platform, info.architecture)
                )
            ),
        ]
        .spacing(ui::tokens::SP2),
    )
    .into()
}

/// The Settings page's scroll area.
pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-page")
}
