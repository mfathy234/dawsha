use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::FilesMode;
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::Settings;

fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    root
}

#[test]
fn config_messages_mask_and_reveal_a_value_from_its_project_file() {
    let root = temp_root("config-window");
    std::fs::write(
        root.join("appsettings.json"),
        "{\n  \"Logging\": {\n    \"Level\": \"Info\",\n    \"ApiKey\": \"local-secret\"\n  }\n}\n",
    )
    .expect("config file should be writable");
    let folder = root.to_string_lossy().into_owned();
    let files = dawsha_desktop::file_config::read_config(&folder)
        .expect("project config should be readable");
    let secret = files[0]
        .entries
        .iter()
        .find(|entry| entry.key == "Logging:ApiKey")
        .expect("secret entry should be listed");
    let line = secret.line;
    assert!(secret.masked);
    assert!(secret.value.is_none());

    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(folder.clone());
    let _task = app::update(&mut app, Msg::Files(FilesMsg::SetMode(FilesMode::Config)));
    let _task = app::update(&mut app, Msg::Files(FilesMsg::ConfigLoaded(Ok(files))));
    let revealed =
        dawsha_desktop::file_config::reveal_config(&folder, "appsettings.json", "ApiKey", line)
            .expect("masked value should re-read from its source");
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::ConfigRevealed(
            "appsettings.json".into(),
            line,
            Ok(revealed),
        )),
    );

    assert_eq!(app.files.config.files.len(), 1);
    assert_eq!(
        app.files
            .config
            .revealed
            .get(&("appsettings.json".into(), line)),
        Some(&"local-secret".to_string())
    );
    assert_eq!(app.files.config.environment, "");
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn checkout_messages_show_entries_and_switch_only_after_revalidation() {
    let root = temp_root("checkouts-window");
    let checkout = root.join("linked");
    std::fs::create_dir_all(&checkout).expect("checkout should be available");
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(root.to_string_lossy().into_owned());
    let entry = dawsha_desktop::files_ui::CheckoutEntry {
        folder: checkout
            .canonicalize()
            .expect("checkout should canonicalize")
            .to_string_lossy()
            .into_owned(),
        branch: "feature".into(),
        head: "0123456789abcdef".into(),
        detached: false,
        unavailable: false,
        main: false,
        locked: false,
    };
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::WorkspacesLoaded(Ok((true, vec![entry.clone()])))),
    );
    assert_eq!(app.files.workspaces.entries, vec![entry.clone()]);
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::WorkspaceSelected(Ok(entry.folder.clone()))),
    );
    assert_eq!(app.files.folder.as_deref(), Some(entry.folder.as_str()));
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn config_parser_keeps_jsonc_lines_and_multiline_dotenv_values() {
    let root = temp_root("config-syntax");
    std::fs::write(
        root.join("appsettings.json"),
        "{\n  // Arabic remains readable: \u{0645}\u{0631}\u{062d}\u{0628}\u{0627}\n  \"Label\": \"hello\",\n}\n",
    )
    .expect("JSON config should be writable");
    std::fs::write(root.join(".env"), "MESSAGE=\"first\nsecond\"\n")
        .expect("dotenv config should be writable");
    let files = dawsha_desktop::file_config::read_config(&root.to_string_lossy())
        .expect("config files should be readable");
    let json = files
        .iter()
        .find(|file| file.path == "appsettings.json")
        .expect("JSON config should be listed");
    assert_eq!(json.entries[0].line, 3);
    assert_eq!(json.entries[0].value.as_deref(), Some("hello"));
    let dotenv = files
        .iter()
        .find(|file| file.path == ".env")
        .expect("dotenv config should be listed");
    assert_eq!(dotenv.entries[0].value.as_deref(), Some("first\nsecond"));
}

#[test]
fn config_environment_resolves_sources_in_electron_precedence_order() {
    let root = temp_root("config-precedence");
    std::fs::create_dir_all(root.join("Properties")).expect("launch config folder should exist");
    std::fs::write(root.join("appsettings.json"), "{\"Feature\": \"base\"}")
        .expect("base config should be writable");
    std::fs::write(
        root.join("appsettings.Development.json"),
        "{\"Feature\": \"dev\"}",
    )
    .expect("environment config should be writable");
    std::fs::write(root.join(".env"), "Feature=dotenv\n")
        .expect("dotenv config should be writable");
    std::fs::write(
        root.join("Properties/launchSettings.json"),
        "{\"profiles\": {\"Local\": {\"environmentVariables\": {\"ASPNETCORE_ENVIRONMENT\": \"Development\", \"Feature\": \"profile\"}}}}",
    )
    .expect("launch config should be writable");
    let files = dawsha_desktop::file_config::read_config(&root.to_string_lossy())
        .expect("config files should be readable");
    let rows = dawsha_desktop::file_config::config_rows(&files, "Development");
    let row = rows
        .iter()
        .find(|row| row.key == "Feature")
        .expect("feature row should resolve");
    assert_eq!(
        row.sources
            .last()
            .and_then(|source| source.value.as_deref()),
        Some("profile")
    );

    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(root.to_string_lossy().into_owned());
    let _task = app::update(&mut app, Msg::Files(FilesMsg::SetMode(FilesMode::Config)));
    let _task = app::update(&mut app, Msg::Files(FilesMsg::ConfigLoaded(Ok(files))));
    assert_eq!(app.files.config.environment, "Development");
    let _window = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}
