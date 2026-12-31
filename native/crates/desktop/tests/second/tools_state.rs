//! Integration checks for isolated Tools page state and late computation answers.

use dawsha_desktop::app::http::{Held, HttpState};
use dawsha_desktop::app::tools::{KeyActionOutcome, ToolPage, ToolsMsg, ToolsState};
use dawsha_desktop::app::App;
use dawsha_desktop::settings::Settings;
use dawsha_devtools::SecretStore;
use iced::widget::text_editor;

#[test]
fn each_page_keeps_its_own_inputs_options_and_result() {
    let mut tools = ToolsState::default();
    tools.for_page_mut(ToolPage::Jwt).left = text_editor::Content::with_text("jwt-token");
    tools.for_page_mut(ToolPage::Json).left = text_editor::Content::with_text("{\"hello\":true}");
    tools.for_page_mut(ToolPage::Json).operation = "minify".into();

    assert_eq!(tools.for_page(ToolPage::Jwt).left.text(), "jwt-token");
    assert_eq!(
        tools.for_page(ToolPage::Json).left.text(),
        "{\"hello\":true}"
    );
    assert_eq!(tools.for_page(ToolPage::Json).operation, "minify");
    assert_eq!(tools.for_page(ToolPage::Jwt).operation, "");
}

#[test]
fn debug_output_redacts_editor_and_crypto_message_contents() {
    let mut tools = ToolsState::default();
    tools.for_page_mut(ToolPage::Encrypt).right = text_editor::Content::with_text("secret-token");
    let state_debug = format!("{tools:?}");
    let message_debug = format!(
        "{:?}",
        dawsha_desktop::app::tools::ToolsMsg::CryptoField("private", "private-key-material".into())
    );

    assert!(!state_debug.contains("secret-token"));
    assert!(!message_debug.contains("private-key-material"));
}

#[test]
fn request_bearer_matches_dawsha_1_auth_and_header_precedence() {
    let token = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhIn0.sig";
    let mut http = HttpState {
        editor: Held::with_text(&format!(
            r#"{{"auth":{{"type":"bearer","token":"{token}"}},"headers":[]}}"#
        )),
        ..HttpState::default()
    };
    assert_eq!(
        dawsha_desktop::app::tools::request_bearer(&http).as_deref(),
        Some(token)
    );

    http.editor = Held::with_text(r#"{"auth":{"type":"inherit"},"headers":[]}"#);
    http.collection_id = Some("collection-1".into());
    http.workspace = Some(serde_json::json!({
        "collections": [{"id":"collection-1", "auth":{"type":"bearer", "token":"{{token}}"}}]
    }));
    assert_eq!(
        dawsha_desktop::app::tools::request_bearer(&http).as_deref(),
        Some("{{token}}")
    );

    http.editor = Held::with_text(&format!(
        r#"{{"auth":{{"type":"none"}},"headers":[{{"key":"Authorization","value":"Bearer {token}","enabled":false}}]}}"#
    ));
    assert_eq!(dawsha_desktop::app::tools::request_bearer(&http), None);
}

fn apply_tools(app: &mut App, message: ToolsMsg) {
    drop(dawsha_desktop::app::tools::update(app, message));
}

#[test]
fn saved_key_store_runs_real_dpapi_calls_in_a_temp_folder() {
    #[cfg(target_os = "macos")]
    crate::keychain_support::ready();
    let folder = std::env::temp_dir().join(format!(
        "dawsha-tools-state-{}-saved-key-test",
        std::process::id()
    ));
    if folder.exists() {
        std::fs::remove_dir_all(&folder).expect("remove only this test's old temp folder");
    }
    let mut store = dawsha_desktop::secrets::WindowsSecretStore::new(folder.clone());
    let secret = r#"{"key":"مرحبا"}"#;
    store
        .save("Arabic key", "test-algorithm", secret.as_bytes())
        .expect("save through the real DPAPI store");
    assert_eq!(
        store
            .load_tool_key("Arabic key")
            .expect("read through the real DPAPI store"),
        Some(("test-algorithm".into(), secret.as_bytes().to_vec()))
    );
    assert_eq!(
        store.list_tool_keys().expect("list the temp key"),
        vec![("Arabic key".into(), "test-algorithm".into())]
    );
    store.delete("Arabic key").expect("delete the temp key");
    assert!(std::fs::remove_dir_all(folder).is_ok());
}

#[test]
fn window_update_drops_a_saved_key_answer_after_switching_away() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply_tools(&mut app, ToolsMsg::Select(ToolPage::Encrypt));
    let old_generation = 1;
    apply_tools(&mut app, ToolsMsg::Select(ToolPage::Json));
    apply_tools(
        &mut app,
        ToolsMsg::KeyActionDone(
            old_generation,
            Ok(KeyActionOutcome::Loaded {
                name: "stale".into(),
                algorithm: "aes-256-gcm".into(),
                value: serde_json::json!({"key":"stale secret"}),
            }),
        ),
    );

    assert_eq!(app.tools.page, ToolPage::Json);
    assert_eq!(app.tools.crypto_key_name, "");
    assert!(app.tools.for_page(ToolPage::Encrypt).right.is_empty());
}
