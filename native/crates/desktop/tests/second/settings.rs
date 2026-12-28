use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::{parse, to_json, Settings, Theme};

#[test]
fn empty_or_broken_text_gives_defaults_and_a_warning_for_broken() {
    assert_eq!(parse(""), (Settings::default(), vec![]));
    let (s, warnings) = parse("{ not json");
    // Nothing is switched to another agent by itself from a file nobody could read.
    let mut asks = Settings::default();
    asks.limit_switch.how = dawsha_desktop::limit_switch::How::Ask;
    assert_eq!(s, asks);
    assert_eq!(warnings.len(), 1);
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
        ui_font: Some("Inter".into()),
        code_font: Some("JetBrains Mono".into()),
        arabic_font: Some("Arapça Özel".into()),
        remote_auto_reconnect: false,
        ..Settings::default()
    };
    assert_eq!(parse(&to_json(&s)), (s, vec![]));
    assert_eq!(
        parse(&to_json(&Settings::default())),
        (Settings::default(), vec![])
    );
}

#[test]
fn account_preferences_match_dawsha_1_keys_and_round_trip() {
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
