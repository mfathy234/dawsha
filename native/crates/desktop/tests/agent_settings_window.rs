//! Agent rules and Claude feature switch window behavior use isolated fake settings folders.

use dawsha_desktop::agent_settings::{self, FeatureId};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use std::fs;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "dawsha-agent-settings-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create isolated settings folder");
    root
}

#[test]
fn agent_rules_show_info_create_the_template_on_open_and_keep_the_last_good_rules() {
    let root = scratch("rules");
    let info = agent_settings::inspect_rules(&root);
    assert!(!info.exists);
    assert_eq!(info.built_in, 23);
    assert_eq!(info.loaded, 0);

    let path = agent_settings::ensure_rules_file(&root).expect("create rules template");
    let canonical_root = fs::canonicalize(&root).expect("canonicalize isolated settings folder");
    assert!(path.starts_with(canonical_root));
    let first = agent_settings::reload_rules(&root, &[]);
    assert!(first.info.errors.is_empty());
    assert_eq!(first.rules.len(), 0);

    fs::write(&path, r#"{"rules":[{"agent":"claude","id":"wait","state":"blocked","priority":10,"region":"recent","matchers":[{"contains":"hold"}]}]}"#)
        .expect("write a valid override");
    let good = agent_settings::reload_rules(&root, &first.rules);
    assert_eq!(good.rules.len(), 1);
    fs::write(&path, "not json").expect("damage the file after a valid read");
    let bad = agent_settings::reload_rules(&root, &good.rules);
    assert!(!bad.info.errors.is_empty());
    assert_eq!(bad.rules, good.rules);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn feature_switches_merge_only_the_selected_env_key_and_refuse_bad_json() {
    let root = scratch("features");
    fs::write(
        root.join("settings.json"),
        r#"{"model":"sonnet","enabledPlugins":{"one":true},"env":{"KEEP":"same","CLAUDE_CODE_ENABLE_TASKS":"true"}}"#,
    )
    .expect("write fake Claude settings");
    let result = agent_settings::set_feature(&root, FeatureId::TodoTools, true)
        .expect("enable one Claude feature");
    assert!(result
        .iter()
        .any(|feature| feature.id == FeatureId::TodoTools && feature.on));
    let saved: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root.join("settings.json")).expect("read fake settings"),
    )
    .expect("parse merged settings");
    assert_eq!(saved["model"], "sonnet");
    assert_eq!(saved["enabledPlugins"]["one"], true);
    assert_eq!(saved["env"]["KEEP"], "same");
    assert_eq!(saved["env"]["CLAUDE_CODE_ENABLE_TODO_TOOLS"], "1");

    fs::write(root.join("settings.json"), "broken").expect("break fake settings");
    assert!(agent_settings::set_feature(&root, FeatureId::Tasks, false).is_err());
    assert_eq!(
        fs::read_to_string(root.join("settings.json")).expect("settings remain"),
        "broken"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn settings_messages_render_rules_and_features_and_reload_updates_window_state() {
    let root = scratch("window");
    agent_settings::ensure_rules_file(&root).expect("create rules in fake user data");
    let mut app = App::new(None, String::new(), Settings::default());
    app.agent_settings.user_data = Some(root.clone());
    app.agent_settings.claude_config = Some(root.join("claude"));
    fs::create_dir_all(
        app.agent_settings
            .claude_config
            .as_ref()
            .expect("fake Claude folder"),
    )
    .expect("create fake Claude folder");
    fs::write(
        app.agent_settings
            .claude_config
            .as_ref()
            .expect("fake Claude folder")
            .join("settings.json"),
        "{}",
    )
    .expect("write fake settings");

    let _load_task = update(&mut app, Msg::ReadAgentSettings);
    assert!(app.agent_settings.loading);
    let loaded = agent_settings::load(&root, app.agent_settings.claude_config.as_deref(), &[]);
    let _ = update(&mut app, Msg::AgentSettingsLoaded(loaded));
    assert!(app.agent_settings.rules_info.is_some());
    assert_eq!(app.agent_settings.features.len(), 2);
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_view);

    let rules_path = root.join("agent-rules.json");
    fs::write(
        &rules_path,
        r#"{"rules":[{"agent":"claude","id":"arabic","state":"blocked","priority":10,"region":"recent","matchers":[{"contains":"انتظر"}]}]}"#,
    )
    .expect("write Arabic test rule");
    let _reload_task = update(&mut app, Msg::ReloadAgentRules);
    let previous = app.agent_settings.rules.clone();
    let _ = update(
        &mut app,
        Msg::AgentRulesReloaded(agent_settings::reload_rules(&root, &previous)),
    );
    assert!(app
        .agent_settings
        .rules_info
        .as_ref()
        .is_some_and(|info| info.exists));
    assert_eq!(app.agent_settings.rules.len(), 1);
    fs::write(&rules_path, "broken").expect("write invalid rule file");
    let _reload_task = update(&mut app, Msg::ReloadAgentRules);
    let previous = app.agent_settings.rules.clone();
    let _ = update(
        &mut app,
        Msg::AgentRulesReloaded(agent_settings::reload_rules(&root, &previous)),
    );
    assert_eq!(app.agent_settings.rules.len(), 1);
    assert!(!app
        .agent_settings
        .rules_info
        .as_ref()
        .expect("rules status")
        .errors
        .is_empty());
    let _ = update(
        &mut app,
        Msg::AgentFeatureUpdated(Ok(vec![
            agent_settings::FeatureState {
                id: FeatureId::TodoTools,
                on: true,
            },
            agent_settings::FeatureState {
                id: FeatureId::Tasks,
                on: false,
            },
        ])),
    );
    assert!(app.agent_settings.features[0].on);
    let _rules_view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    drop(_rules_view);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn startup_tick_loads_agent_rules_before_settings_opens() {
    let root = scratch("startup-rules");
    fs::write(
        root.join("agent-rules.json"),
        r#"{"rules":[{"agent":"claude","id":"startup","state":"blocked","priority":10,"region":"recent","matchers":[{"contains":"hold"}]}]}"#,
    )
    .expect("write fake user rules");
    let mut app = App::new(None, String::new(), Settings::default());
    app.agent_settings.user_data = Some(root.clone());
    app.agent_settings.claude_config = Some(root.clone());

    let _startup_task = update(&mut app, Msg::Tick);

    assert!(!app.show_settings);
    assert!(app.agent_settings.loading);
    let loaded = agent_settings::load(&root, Some(&root), &[]);
    let _ = update(&mut app, Msg::AgentSettingsLoaded(loaded));
    assert_eq!(app.agent_settings.rules.len(), 1);
    assert_eq!(app.agent_settings.rules[0].id, "startup");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn both_feature_switches_stay_disabled_while_one_save_is_running() {
    let root = scratch("feature-busy");
    let mut app = App::new(None, String::new(), Settings::default());
    app.agent_settings.claude_config = Some(root.clone());

    let _save_task = update(&mut app, Msg::SetAgentFeature(FeatureId::TodoTools, true));
    assert_eq!(app.agent_settings.busy, Some(FeatureId::TodoTools));
    let _ignored_task = update(&mut app, Msg::SetAgentFeature(FeatureId::Tasks, true));
    assert_eq!(app.agent_settings.busy, Some(FeatureId::TodoTools));

    let _ = fs::remove_dir_all(root);
}
