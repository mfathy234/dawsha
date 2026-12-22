//! The MCP servers section of Settings through `update`: add, edit, switch and remove servers in fake config files in a temp folder. Every path comes
//! from the locations the test sets; nothing reads or writes the real home folder.

use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::mcp_form::{FormEdit, Pair, PairGroup, PairPart};
use dawsha_desktop::mcp_service::{
    add_mcp, edit_mcp, load_mcp, open_mcp_config_with, read_for_edit, remove_mcp, toggle_mcp,
    McpLocations, Projects,
};
use dawsha_desktop::panel::PanelTab;
use dawsha_desktop::services::Locations;
use dawsha_desktop::settings::Settings;
use dawsha_mcp::McpPaths;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct FakeLauncher(std::sync::Mutex<Vec<(String, Vec<String>)>>);

impl dawsha_desktop::file_actions::ProgramLauncher for FakeLauncher {
    fn launch(&self, program: &str, args: &[String]) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "The fake launcher is unavailable.".to_string())?
            .push((program.to_string(), args.to_vec()));
        Ok(())
    }
}

fn window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.window = iced::Size::new(1280.0, 800.0);
    app.locations = Locations::default();
    app
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-mcp-tab-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    dir
}

/// Config files under `root`: Claude's `.claude.json`, Codex's `codex/config.toml`, and one recent project folder.
fn setup(root: &Path) -> (McpLocations, Projects) {
    let paths = McpPaths {
        claude_json: root.join(".claude.json"),
        codex_toml: root.join("codex").join("config.toml"),
    };
    let project = root.join("proj");
    std::fs::create_dir_all(&project).expect("project folder");
    let locations = McpLocations {
        paths,
        home: root.to_path_buf(),
    };
    (locations, vec![("proj".into(), project)])
}

fn write_claude(root: &Path, text: &str) {
    std::fs::write(root.join(".claude.json"), text).expect("claude config");
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("config file")
}

fn row_id(locations: &McpLocations, projects: &Projects, name: &str) -> String {
    load_mcp(Some(locations), projects)
        .expect("list")
        .rows
        .into_iter()
        .find(|row| row.server.name == name)
        .map(|row| row.server.id)
        .expect("listed server")
}

fn app_with(locations: &McpLocations, projects: &Projects) -> App {
    let mut app = window();
    app.locations.mcp = Some(locations.clone());
    app.settings.recent_folders = projects
        .iter()
        .map(|(_, folder)| folder.display().to_string())
        .collect();
    app
}

#[test]
fn the_side_panel_has_no_mcp_tab() {
    assert_eq!(PanelTab::from_name("mcp"), None);
    assert_eq!(PanelTab::from_name("skills"), Some(PanelTab::Skills));
}

#[test]
fn mcp_open_config_message_uses_the_safe_file_launcher_and_settings_view() {
    let root = scratch("open-config");
    write_claude(
        &root,
        "{\n  \"mcpServers\": {\"local\": {\"command\": \"npx\"}}\n}\n",
    );
    let (locations, projects) = setup(&root);
    let id = row_id(&locations, &projects, "local");
    let launcher = FakeLauncher::default();
    open_mcp_config_with(&launcher, Some(&locations), &projects, &id)
        .expect("the listed config file should open");
    let calls = launcher.0.lock().expect("fake calls should be readable");
    assert_eq!(calls.len(), 1);
    assert_eq!(
        Path::new(&calls[0].1[0]),
        dawsha_desktop::path_utils::plain_path(
            &locations
                .paths
                .claude_json
                .canonicalize()
                .expect("config path should canonicalize"),
        )
    );
    drop(calls);

    let mut app = app_with(&locations, &projects);
    app.show_settings = true;
    app.panel.mcp.snapshot =
        Some(load_mcp(Some(&locations), &projects).expect("servers should load"));
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}

#[test]
fn adding_a_server_from_the_form_writes_it_to_the_claude_file() {
    let root = scratch("add");
    write_claude(&root, "{\n  \"mcpServers\": {}\n}\n");
    let (locations, projects) = setup(&root);
    let mut app = app_with(&locations, &projects);

    let _ = update(&mut app, Msg::OpenAddMcp);
    assert!(app.panel.mcp.form.is_some(), "Add opens the form");
    let _ = update(&mut app, Msg::McpForm(FormEdit::Name("context7".into())));
    let _ = update(&mut app, Msg::McpForm(FormEdit::Command("npx".into())));
    let _ = update(&mut app, Msg::McpForm(FormEdit::AddArg));
    let _ = update(
        &mut app,
        Msg::McpForm(FormEdit::Arg {
            index: 0,
            text: "-y".into(),
        }),
    );
    let _ = update(&mut app, Msg::McpForm(FormEdit::AddPair(PairGroup::Env)));
    let _ = update(
        &mut app,
        Msg::McpForm(FormEdit::Pair {
            group: PairGroup::Env,
            index: 0,
            part: PairPart::Key,
            text: "CONTEXT_KEY".into(),
        }),
    );
    let _ = update(
        &mut app,
        Msg::McpForm(FormEdit::Pair {
            group: PairGroup::Env,
            index: 0,
            part: PairPart::Value,
            text: "abc123".into(),
        }),
    );
    let _ = update(&mut app, Msg::SaveMcpForm);
    assert!(app.panel.mcp.busy, "saving runs off the window thread");

    let new = app.panel.mcp.form.as_ref().expect("form").new_server();
    let snapshot = add_mcp(Some(&locations), &projects, &new).expect("add");
    let _ = update(&mut app, Msg::McpSaved(Ok(snapshot)));

    assert!(app.panel.mcp.form.is_none(), "a saved form closes");
    let text = read(&root.join(".claude.json"));
    assert!(text.contains("\"context7\""));
    assert!(text.contains("\"CONTEXT_KEY\": \"abc123\""));
    let rows = &app.panel.mcp.snapshot.as_ref().expect("list").rows;
    assert!(rows.iter().any(|row| row.server.name == "context7"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_empty_form_is_refused_with_electron_sentences_and_writes_nothing() {
    let root = scratch("validate");
    write_claude(&root, "{}\n");
    let (locations, projects) = setup(&root);
    let mut app = app_with(&locations, &projects);

    let _ = update(&mut app, Msg::OpenAddMcp);
    let _ = update(&mut app, Msg::SaveMcpForm);
    let form = app.panel.mcp.form.as_ref().expect("form stays open");
    assert!(!form.saving && !app.panel.mcp.busy);
    assert_eq!(
        form.errors.get("name").map(String::as_str),
        Some("Enter a name for the server.")
    );
    assert_eq!(
        form.errors.get("command").map(String::as_str),
        Some("Enter the program to run, for example npx or uvx.")
    );
    assert_eq!(read(&root.join(".claude.json")), "{}\n");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn editing_keeps_unchanged_values_and_rewrites_the_server() {
    let root = scratch("edit");
    write_claude(
        &root,
        "{\n  \"mcpServers\": {\n    \"docs\": {\n      \"type\": \"stdio\",\n      \"command\": \"npx\",\n      \"args\": [\"-y\", \"docs\"],\n      \"env\": {\"API_TOKEN\": \"secret123\"}\n    }\n  }\n}\n",
    );
    let (locations, projects) = setup(&root);
    let mut app = app_with(&locations, &projects);
    let id = row_id(&locations, &projects, "docs");

    let _ = update(&mut app, Msg::EditMcp(id.clone()));
    let target = read_for_edit(Some(&locations), &projects, &id).expect("definition");
    let _ = update(&mut app, Msg::McpEditLoaded(Ok(target)));
    let form = app.panel.mcp.form.as_ref().expect("edit form");
    assert_eq!(form.name, "docs");
    assert_eq!(
        form.env[0].value, "secret123",
        "the form holds the stored value"
    );

    let _ = update(&mut app, Msg::McpForm(FormEdit::Command("uvx".into())));
    let _ = update(&mut app, Msg::SaveMcpForm);
    let draft = app.panel.mcp.form.as_ref().expect("form").draft();
    let snapshot = edit_mcp(Some(&locations), &projects, &id, &draft).expect("edit");
    let _ = update(&mut app, Msg::McpSaved(Ok(snapshot)));

    let text = read(&root.join(".claude.json"));
    assert!(text.contains("\"command\": \"uvx\""));
    assert!(text.contains("\"API_TOKEN\": \"secret123\""));
    assert!(app.panel.mcp.form.is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn switching_a_project_server_off_and_on_changes_only_its_entry() {
    let root = scratch("toggle");
    let project = root.join("proj");
    let key = project.display().to_string().replace('\\', "/");
    write_claude(
        &root,
        &format!(
            "{{\n  \"mcpServers\": {{\"user-one\": {{\"command\": \"x\"}}}},\n  \"projects\": {{\"{key}\": {{\"mcpServers\": {{\"local\": {{\"command\": \"y\"}}}}}}}}\n}}\n"
        ),
    );
    let (locations, projects) = setup(&root);
    let mut app = app_with(&locations, &projects);
    let id = row_id(&locations, &projects, "local");

    let _ = update(&mut app, Msg::ToggleMcp(id.clone(), false));
    assert!(app.panel.mcp.busy);
    let off = toggle_mcp(Some(&locations), &projects, &id, false).expect("switch off");
    let _ = update(&mut app, Msg::McpChanged(Ok(off)));
    assert!(!app.panel.mcp.busy);
    assert!(read(&root.join(".claude.json")).contains("\"disabledMcpServers\""));

    let on = toggle_mcp(Some(&locations), &projects, &id, true).expect("switch on");
    let _ = update(&mut app, Msg::McpChanged(Ok(on)));
    let text = read(&root.join(".claude.json"));
    assert!(!text.contains("disabledMcpServers"));
    assert!(text.contains("\"user-one\""));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn removing_waits_for_confirmation_and_then_removes_only_that_server() {
    let root = scratch("remove");
    write_claude(
        &root,
        "{\n  \"mcpServers\": {\n    \"keep\": {\"command\": \"a\"},\n    \"gone\": {\"command\": \"b\"}\n  }\n}\n",
    );
    let (locations, projects) = setup(&root);
    let mut app = app_with(&locations, &projects);
    let id = row_id(&locations, &projects, "gone");
    let listed = load_mcp(Some(&locations), &projects);
    let _ = update(&mut app, Msg::McpLoaded(listed));

    let _ = update(&mut app, Msg::AskRemoveMcp(id.clone()));
    let question = app.panel.mcp.confirm_remove.clone().expect("question open");
    assert_eq!(question.name, "gone", "the question names the server");

    let _ = update(&mut app, Msg::CancelRemoveMcp);
    assert!(app.panel.mcp.confirm_remove.is_none());
    let _ = update(&mut app, Msg::ConfirmRemoveMcp);
    assert!(!app.panel.mcp.busy, "nothing runs without a question");
    assert!(read(&root.join(".claude.json")).contains("\"gone\""));

    let _ = update(&mut app, Msg::AskRemoveMcp(id.clone()));
    let _ = update(&mut app, Msg::ConfirmRemoveMcp);
    assert!(app.panel.mcp.busy);
    let snapshot = remove_mcp(Some(&locations), &projects, &id).expect("remove");
    let _ = update(&mut app, Msg::McpChanged(Ok(snapshot)));

    let text = read(&root.join(".claude.json"));
    assert!(!text.contains("\"gone\""));
    assert!(text.contains("\"keep\""));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_pair_helpers_leave_other_rows_alone() {
    let mut form = dawsha_desktop::mcp_form::new_form(Vec::new());
    form.apply(FormEdit::AddPair(PairGroup::Headers));
    form.apply(FormEdit::AddPair(PairGroup::Headers));
    form.apply(FormEdit::RemovePair(PairGroup::Headers, 0));
    assert_eq!(
        form.headers,
        vec![Pair {
            key: String::new(),
            value: String::new()
        }]
    );
}
