use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::{parse, to_json, Settings, Theme};

#[test]
fn defaults() {
    let d = Settings::default();
    assert_eq!(d.shell, None);
    assert_eq!(d.font_size, 14.0);
    assert_eq!(d.theme, Theme::Dark);
    assert!(d.confirm_close);
    assert!(d.notify_needs);
    assert!(!d.notification_sound);
    assert!(!d.catch_up);
    assert!(!d.start_hidden);
    assert!(!d.record_sessions);
    assert!(d.remote_auto_reconnect);
    assert_eq!(d.ui_font, None);
    assert_eq!(d.code_font, None);
    assert_eq!(d.arabic_font, None);
}

#[test]
fn remote_auto_reconnect_persists_and_defaults_to_enabled() {
    let (settings, warnings) = parse(r#"{"remoteAccessAutoReconnect":false}"#);
    assert!(warnings.is_empty());
    assert!(!settings.remote_auto_reconnect);
    assert_eq!(parse(&to_json(&settings)), (settings, vec![]));
    assert!(parse(r#"{"remoteAccessAutoReconnect":"yes"}"#)
        .1
        .iter()
        .any(|warning| warning.contains("remoteAccessAutoReconnect")));
}

#[test]
fn font_choices_round_trip_and_old_values_are_optional() {
    let text = r#"{"uiFont":"Inter","codeFont":"JetBrains Mono","arabicFont":"Cairo"}"#;
    let (settings, warnings) = parse(text);
    assert!(warnings.is_empty());
    assert_eq!(settings.ui_font.as_deref(), Some("Inter"));
    assert_eq!(settings.code_font.as_deref(), Some("JetBrains Mono"));
    assert_eq!(settings.arabic_font.as_deref(), Some("Cairo"));
    assert_eq!(parse(&to_json(&settings)).0, settings);

    let (old, warnings) = parse(r#"{"fontSize":15}"#);
    assert!(warnings.is_empty());
    assert_eq!(old.ui_font, None);
    assert_eq!(old.code_font, None);
    assert_eq!(old.arabic_font, None);
}

#[test]
fn empty_and_null_font_choices_use_defaults_and_unknown_names_are_kept() {
    let (settings, warnings) = parse(r#"{"uiFont":"","codeFont":null,"arabicFont":"Arapça Özel"}"#);
    assert!(warnings.is_empty());
    assert_eq!(settings.ui_font, None);
    assert_eq!(settings.code_font, None);
    assert_eq!(settings.arabic_font.as_deref(), Some("Arapça Özel"));
}

#[test]
fn empty_or_broken_text_gives_defaults_and_a_warning_for_broken() {
    assert_eq!(parse(""), (Settings::default(), vec![]));
    let (s, warnings) = parse("{ not json");
    assert_eq!(s, Settings::default());
    assert_eq!(warnings.len(), 1);
}

#[test]
fn reads_known_keys_and_ignores_unknown_ones() {
    let (s, warnings) = parse(
        r#"{"shell":"pwsh.exe","fontSize":16,"theme":"light","confirmClose":false,"extra":1}"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        s,
        Settings {
            shell: Some("pwsh.exe".into()),
            font_size: 16.0,
            theme: Theme::Light,
            confirm_close: false,
            ..Settings::default()
        }
    );
}

#[test]
fn bad_values_fall_back_with_a_warning_each() {
    let (s, warnings) =
        parse(r#"{"shell":"","fontSize":99,"theme":"purple","confirmClose":"yes"}"#);
    assert_eq!(s.shell, None);
    assert_eq!(s.font_size, 32.0);
    assert_eq!(s.theme, Theme::Dark);
    assert!(s.confirm_close);
    assert_eq!(warnings.len(), 4, "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("fontSize")));
}

#[test]
fn small_font_is_raised_to_the_minimum() {
    assert_eq!(parse(r#"{"fontSize":2}"#).0.font_size, 8.0);
}

#[test]
fn a_non_object_is_a_warning() {
    let (s, warnings) = parse("[1,2]");
    assert_eq!(s, Settings::default());
    assert_eq!(warnings.len(), 1);
}

#[test]
fn round_trips_through_json() {
    let s = Settings {
        shell: Some("cmd.exe".into()),
        font_size: 12.0,
        theme: Theme::Light,
        confirm_close: false,
        folder: Some("C:\\Work".into()),
        recent_folders: vec!["C:\\Work".into(), "D:\\".into()],
        notify_needs: false,
        notification_sound: true,
        catch_up: true,
        start_hidden: true,
        mini_folded: true,
        mini_compact: true,
        mini_idle_open: true,
        record_sessions: true,
        ..Settings::default()
    };
    assert_eq!(parse(&to_json(&s)), (s, vec![]));
    assert_eq!(
        parse(&to_json(&Settings::default())),
        (Settings::default(), vec![])
    );
}

#[test]
fn account_preferences_match_electron_keys_and_round_trip() {
    let (settings, warnings) = parse(
        r#"{"accounts":{"nearLimit":"auto","threshold":82,"window":"seven_day","pickBy":"order","openTabs":"leave","showInTopbar":false,"fetchLimits":false}}"#,
    );
    assert!(warnings.is_empty());
    let prefs = &settings.account_settings;
    assert_eq!(prefs.near_limit, dawsha_accounts::NearLimit::Auto);
    assert_eq!(prefs.threshold, 82.0);
    assert_eq!(prefs.window, dawsha_accounts::WindowChoice::SevenDay);
    assert_eq!(prefs.pick_by, dawsha_accounts::PickBy::Order);
    assert_eq!(prefs.open_tabs, dawsha_accounts::OpenTabs::Leave);
    assert!(!prefs.show_in_topbar);
    assert!(!prefs.fetch_limits);
    assert_eq!(parse(&to_json(&settings)).0, settings);
}

#[test]
fn settings_section_selection_changes_the_visible_section_in_the_window() {
    let mut app = App::new(None, String::new(), Settings::default());
    let _ = update(
        &mut app,
        Msg::SettingsSectionChanged(dawsha_desktop::app::SettingsSection::Accounts),
    );
    assert_eq!(
        app.settings_section,
        dawsha_desktop::app::SettingsSection::Accounts
    );
    let window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(window);
}

#[test]
fn session_baselines_round_trip_and_ignore_invalid_session_ids() {
    let (settings, warnings) = parse(
        r#"{"sessionBaselines":{"41":{"ref":"abc123","at":1730000000,"untracked":["ملاحظات.txt"]},"bad":{"ref":"no"}}}"#,
    );
    assert!(warnings.is_empty());
    assert_eq!(settings.session_baselines.len(), 1);
    assert_eq!(
        settings.session_baselines["41"]["untracked"][0],
        "ملاحظات.txt"
    );
    assert_eq!(parse(&to_json(&settings)), (settings, vec![]));
}

#[test]
fn folders_are_read_cleaned_and_written_back() {
    let (s, warnings) = parse(
        r#"{"folder": "C:/Work/dawsha/", "recentFolders": ["C:\\Work\\dawsha", "c:/work/DAWSHA", "D:\\x"]}"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(s.folder.as_deref(), Some("C:\\Work\\dawsha"));
    assert_eq!(
        s.recent_folders,
        vec!["C:\\Work\\dawsha".to_string(), "D:\\x".to_string()]
    );
    assert_eq!(parse(&to_json(&s)), (s.clone(), vec![]));
}

#[test]
fn cli_project_names_round_trip_and_invalid_values_warn() {
    let text =
        r#"{"recentFolders":["C:\\Work\\app"],"projectNames":{"C:\\Work\\app":"Arabic مشروع"}}"#;
    let (settings, warnings) = parse(text);
    assert!(warnings.is_empty());
    assert_eq!(
        settings
            .project_names
            .get("C:\\Work\\app")
            .map(String::as_str),
        Some("Arabic مشروع")
    );
    assert_eq!(parse(&to_json(&settings)), (settings, vec![]));

    let (bad, warnings) = parse(r#"{"projectNames":{"C:\\Work\\app":"  ","C:\\Other":4}}"#);
    assert!(bad.project_names.is_empty());
    assert_eq!(
        warnings,
        vec!["projectNames must map folders to non-empty names"]
    );
}

#[test]
fn cli_project_name_keys_follow_recent_folder_normalization() {
    let (settings, warnings) =
        parse(r#"{"recentFolders":["C:/Work/app"],"projectNames":{"C:/Work/app":"Named"}}"#);

    assert!(warnings.is_empty());
    assert_eq!(settings.recent_folders, vec!["C:\\Work\\app"]);
    assert_eq!(
        settings
            .project_names
            .get("C:\\Work\\app")
            .map(String::as_str),
        Some("Named")
    );
}

#[test]
fn bad_folder_values_warn_and_keep_defaults() {
    let (s, warnings) = parse(r#"{"folder": 5, "recentFolders": "C:\\x"}"#);
    assert_eq!(s.folder, None);
    assert!(s.recent_folders.is_empty());
    assert_eq!(warnings.len(), 2);
}

#[test]
fn saved_local_run_commands_round_trip_and_bad_entries_are_dropped() {
    let text = r#"{"runCommands":[{"projectId":"C:\\Work\\web","folder":"C:\\Work\\web","commands":[{"id":"local-1","name":"Dev","cwd":".","shellCommand":"npm run dev"},{"id":"bad","name":"Up","cwd":"..\\out","shellCommand":"x"}]}]}"#;
    let (parsed, warnings) = parse(text);
    assert!(warnings.is_empty());
    assert_eq!(parsed.run_commands.len(), 1);
    assert_eq!(parsed.run_commands[0].commands.len(), 1);
    assert_eq!(
        parsed.run_commands[0].commands[0].shell_command,
        "npm run dev"
    );
    let (again, _) = parse(&to_json(&parsed));
    assert_eq!(again.run_commands, parsed.run_commands);
}

#[test]
fn run_commands_that_are_not_a_list_give_a_warning() {
    let (parsed, warnings) = parse(r#"{"runCommands":"nope"}"#);
    assert!(parsed.run_commands.is_empty());
    assert_eq!(warnings, vec!["runCommands must be a list".to_string()]);
}

#[test]
fn a_setting_that_cannot_be_saved_goes_back_and_says_so() {
    let folder = std::env::temp_dir().join(format!("dawsha-settings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = Some(folder.clone());
    app.show_settings = true;

    let _ = update(&mut app, Msg::SetConfirmClose(false));

    assert!(app.settings.confirm_close);
    assert!(app.settings_screen.error.is_some());
    let _ = std::fs::remove_dir_all(folder);
}
