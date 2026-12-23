//! Integration checks for isolated Tools page state and late computation answers.

use dawsha_desktop::app::http::HttpState;
use dawsha_desktop::app::tools::{
    ConverterResult, DiffSummary, JsonToolError, JsonToolResult, KeyActionOutcome, ToolPage,
    ToolResult, ToolsMsg, ToolsState,
};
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
fn old_answer_is_rejected_and_answers_stay_with_their_tool() {
    let mut tools = ToolsState::default();
    let old_json = tools.next_generation(ToolPage::Json);
    let current_json = tools.next_generation(ToolPage::Json);
    let regex = tools.next_generation(ToolPage::Regex);

    assert!(!tools.accept_result(
        ToolPage::Json,
        old_json,
        ToolResult::Json(Ok(JsonToolResult::Formatted("stale JSON".into())))
    ));
    assert!(tools.accept_result(
        ToolPage::Regex,
        regex,
        ToolResult::Regex(dawsha_devtools::evaluate_regex("", "g", "", None))
    ));
    assert!(tools.accept_result(
        ToolPage::Json,
        current_json,
        ToolResult::Json(Ok(JsonToolResult::Formatted("current JSON".into())))
    ));
    assert_eq!(
        tools.for_page(ToolPage::Json).result.display_text(),
        "current JSON"
    );
    assert_eq!(
        tools.for_page(ToolPage::Regex).result.display_text(),
        "0 match(es)"
    );
    assert!(!tools.accept_result(
        ToolPage::Json,
        current_json,
        ToolResult::Regex(dawsha_devtools::evaluate_regex("", "g", "", None))
    ));
}

#[test]
fn json_parse_errors_stay_under_their_own_editor_and_ignore_stale_answers() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply_tools(&mut app, ToolsMsg::Select(ToolPage::Json));
    let old = app.tools.next_generation(ToolPage::Json);
    let current = app.tools.next_generation(ToolPage::Json);
    apply_tools(
        &mut app,
        ToolsMsg::Computed(
            ToolPage::Json,
            old,
            Box::new(ToolResult::Json(Err(JsonToolError::Modified(
                "Modified JSON is invalid.".into(),
            )))),
            Vec::new(),
            Vec::new(),
        ),
    );
    assert_eq!(app.tools.for_page(ToolPage::Json).json_errors, [None, None]);
    apply_tools(
        &mut app,
        ToolsMsg::Computed(
            ToolPage::Json,
            current,
            Box::new(ToolResult::Json(Err(JsonToolError::Modified(
                "Modified JSON is invalid.".into(),
            )))),
            Vec::new(),
            Vec::new(),
        ),
    );
    assert_eq!(
        app.tools.for_page(ToolPage::Json).json_errors[1].as_deref(),
        Some("Modified JSON is invalid.")
    );
    assert!(app.tools.for_page(ToolPage::Json).json_errors[0].is_none());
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
fn request_bearer_matches_electron_auth_and_header_precedence() {
    let token = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhIn0.sig";
    let mut http = HttpState {
        editor: dawsha_desktop::app::http::Held::with_text(&format!(
            r#"{{"auth":{{"type":"bearer","token":"{token}"}},"headers":[]}}"#
        )),
        ..HttpState::default()
    };
    assert_eq!(
        dawsha_desktop::app::tools::request_bearer(&http).as_deref(),
        Some(token)
    );

    http.editor =
        dawsha_desktop::app::http::Held::with_text(r#"{"auth":{"type":"inherit"},"headers":[]}"#);
    http.collection_id = Some("collection-1".into());
    http.workspace = Some(serde_json::json!({
        "collections": [{"id":"collection-1", "auth":{"type":"bearer", "token":"{{token}}"}}]
    }));
    assert_eq!(
        dawsha_desktop::app::tools::request_bearer(&http).as_deref(),
        Some("{{token}}")
    );

    http.editor = dawsha_desktop::app::http::Held::with_text(&format!(
        r#"{{"auth":{{"type":"none"}},"headers":[{{"key":"Authorization","value":"Bearer {token}","enabled":false}}]}}"#
    ));
    assert_eq!(dawsha_desktop::app::tools::request_bearer(&http), None);
}

#[test]
fn jwt_request_fill_resolves_workspace_variables_and_reports_missing_secrets() {
    let workspace = serde_json::json!({
        "activeEnvironmentId": "env-1",
        "environments": [{"id":"env-1", "variables":[
            {"key":"access_token", "currentValue":"token-مرحبا", "enabled":true},
            {"key":"secret_token", "type":"secret", "enabled":true}
        ]}],
        "collections": []
    });
    assert_eq!(
        dawsha_desktop::app::tools::resolve_request_token(
            "{{ access_token }}",
            Some(&workspace),
            None
        )
        .as_deref(),
        Ok("token-مرحبا")
    );
    let error = dawsha_desktop::app::tools::resolve_request_token(
        "{{secret_token}}",
        Some(&workspace),
        None,
    )
    .expect_err("unavailable secret");
    assert_eq!(
        error,
        "{{secret_token}} is a secret that could not be read. Paste the token here instead."
    );
}

fn apply_tools(app: &mut App, message: ToolsMsg) {
    drop(dawsha_desktop::app::tools::update(app, message));
}

#[test]
fn window_update_keeps_each_tools_text_when_switching_tabs() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply_tools(
        &mut app,
        ToolsMsg::Left(text_editor::Action::Edit(text_editor::Edit::Insert('J'))),
    );
    apply_tools(&mut app, ToolsMsg::Select(ToolPage::Json));
    apply_tools(
        &mut app,
        ToolsMsg::Left(text_editor::Action::Edit(text_editor::Edit::Insert('{'))),
    );
    apply_tools(&mut app, ToolsMsg::Select(ToolPage::Jwt));

    assert_eq!(app.tools.for_page(ToolPage::Jwt).left.text(), "J");
    assert_eq!(app.tools.for_page(ToolPage::Json).left.text(), "{");
}

#[test]
fn diff_actions_swap_and_clear_only_the_diff_inputs() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply_tools(&mut app, ToolsMsg::Select(ToolPage::Diff));
    apply_tools(
        &mut app,
        ToolsMsg::Left(text_editor::Action::Edit(text_editor::Edit::Insert('L'))),
    );
    apply_tools(
        &mut app,
        ToolsMsg::Right(text_editor::Action::Edit(text_editor::Edit::Insert('R'))),
    );
    apply_tools(&mut app, ToolsMsg::DiffSwap);
    assert_eq!(app.tools.for_page(ToolPage::Diff).left.text(), "R");
    assert_eq!(app.tools.for_page(ToolPage::Diff).right.text(), "L");

    apply_tools(&mut app, ToolsMsg::DiffClear);
    assert!(app.tools.for_page(ToolPage::Diff).left.is_empty());
    assert!(app.tools.for_page(ToolPage::Diff).right.is_empty());
}

#[test]
fn converter_keeps_each_section_input_and_rejects_an_old_typed_result() {
    let mut tools = ToolsState::default();
    let converter = tools.for_page_mut(ToolPage::Converter);
    converter.converter_timestamp = "now".into();
    converter.converter_cron = "*/15 * * * *".into();
    converter.converter_encoding = text_editor::Content::with_text("مرحبا");
    converter.converter_decode = true;
    converter.converter_mode = dawsha_devtools::Encoding::Base64Url;

    assert_eq!(converter.converter_timestamp, "now");
    assert_eq!(converter.converter_cron, "*/15 * * * *");
    assert_eq!(converter.converter_encoding.text(), "مرحبا");
    assert!(converter.converter_decode);
    assert_eq!(
        converter.converter_mode,
        dawsha_devtools::Encoding::Base64Url
    );

    let old = tools.next_generation(ToolPage::Converter);
    let current = tools.next_generation(ToolPage::Converter);
    let stale = ToolResult::Converter(ConverterResult {
        timestamp: None,
        cron: None,
        encoding: Some(Ok("stale".into())),
    });
    assert!(!tools.accept_result(ToolPage::Converter, old, stale));
    assert!(tools.accept_result(
        ToolPage::Converter,
        current,
        ToolResult::Converter(ConverterResult::default())
    ));
}

#[test]
fn typed_diff_result_copies_unified_rows_and_redacts_text_from_debug() {
    let diff = ToolResult::Diff(Ok(DiffSummary {
        added: 1,
        removed: 1,
        unchanged: 0,
        rows: dawsha_editor::side_by_side("secret old", "secret new"),
    }));
    assert_eq!(diff.display_text(), "-secret old\n+secret new");
    assert!(!format!("{diff:?}").contains("secret old"));
}

#[test]
fn saved_key_store_runs_real_dpapi_calls_in_a_temp_folder() {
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

#[test]
fn window_update_drops_a_jwt_fill_answer_after_newer_text_input() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply_tools(&mut app, ToolsMsg::JwtFromRequest);
    apply_tools(
        &mut app,
        ToolsMsg::Left(text_editor::Action::Edit(text_editor::Edit::Insert('x'))),
    );
    apply_tools(
        &mut app,
        ToolsMsg::JwtTokenLoaded(1, Ok("old-token".into())),
    );

    assert_eq!(app.tools.for_page(ToolPage::Jwt).left.text(), "x");
}

#[test]
fn jwt_request_errors_are_visible_when_the_token_box_is_empty() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply_tools(&mut app, ToolsMsg::JwtFromRequest);
    apply_tools(
        &mut app,
        ToolsMsg::JwtTokenLoaded(1, Err("This request has no Bearer token.".into())),
    );
    assert!(app.tools.for_page(ToolPage::Jwt).left.is_empty());
    assert_eq!(
        app.tools.jwt_source_error.as_deref(),
        Some("This request has no Bearer token.")
    );
}

#[test]
fn window_update_drops_a_late_json_rewrite_after_newer_text_input() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply_tools(&mut app, ToolsMsg::Select(ToolPage::Json));
    apply_tools(&mut app, ToolsMsg::JsonRewrite(false));
    let rewrite_generation = 2;
    apply_tools(
        &mut app,
        ToolsMsg::Left(text_editor::Action::Edit(text_editor::Edit::Insert('x'))),
    );
    apply_tools(
        &mut app,
        ToolsMsg::JsonRewritten(
            rewrite_generation,
            Ok("{\n  \"old\": true\n}".into()),
            Ok(String::new()),
        ),
    );
    assert_eq!(app.tools.for_page(ToolPage::Json).left.text(), "x");
}
