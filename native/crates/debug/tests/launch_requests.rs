//! Direct tests for DAP launch request construction.

use dawsha_debug::configs::ResolvedConfig;
use dawsha_debug::launch::{build_launch_request, LaunchInput, LaunchResult};
use dawsha_debug::model::{ConfigKind, RunConfig, ToolchainId, ToolchainStatus};
use dawsha_debug::toolchain::{Toolchain, ToolchainPlace};

struct NoTools;

impl Toolchain for NoTools {
    fn status(&self, id: ToolchainId) -> ToolchainStatus {
        ToolchainStatus {
            id,
            label: id.as_str().into(),
            version: String::new(),
            size_bytes: 0,
            installed: false,
            platform_supported: true,
            note: None,
        }
    }

    fn location(&self, _id: ToolchainId) -> Option<ToolchainPlace> {
        None
    }

    fn dotnet_debugger(&self) -> ToolchainId {
        ToolchainId::NetCoreDbg
    }
}

fn config() -> ResolvedConfig {
    ResolvedConfig::new(RunConfig {
        id: "custom#echo".into(),
        name: "Echo".into(),
        app: "echo hello".into(),
        group: "Custom".into(),
        group_short: "Custom".into(),
        kind: ConfigKind::Custom,
        source: "custom".into(),
        cwd: ".".into(),
        url: None,
        can_debug: false,
        can_hot: false,
        custom: true,
        entry: None,
        command: "echo".into(),
        args: "hello".into(),
        env: Vec::new(),
    })
}

#[test]
fn fake_adapter_request_preserves_windows_paths_unicode_and_arguments() {
    let config = config();
    let tools = NoTools;
    let env = vec![("GREETING".into(), "مرحبا".into())];
    let input = LaunchInput {
        config: &config,
        root: "C:\\work\\dawsha",
        cwd: "C:\\work\\dawsha",
        app_id: "app-test",
        env: &env,
        dll: None,
        extra_args: "--name \"hello world\"",
        breakpoints: &[],
        exceptions: &[],
        toolchain: &tools,
        fake_adapter: Some("C:\\adapter.js"),
    };
    let LaunchResult::Ready(request) = build_launch_request(&input) else {
        panic!("expected launch request")
    };
    assert_eq!(request.root, "C:\\work\\dawsha");
    assert_eq!(request.adapter.args, vec!["C:\\adapter.js"]);
    assert_eq!(request.args["program"], "C:\\work\\dawsha\\custom");
    assert_eq!(
        request.args["args"],
        serde_json::json!(["--name", "hello world"])
    );
    assert_eq!(request.args["env"]["GREETING"], "مرحبا");
}

#[test]
fn non_debuggable_configuration_returns_user_message_without_fake_adapter() {
    let config = config();
    let tools = NoTools;
    let input = LaunchInput {
        config: &config,
        root: ".",
        cwd: ".",
        app_id: "app-test",
        env: &[],
        dll: None,
        extra_args: "",
        breakpoints: &[],
        exceptions: &[],
        toolchain: &tools,
        fake_adapter: None,
    };
    assert!(
        matches!(build_launch_request(&input), LaunchResult::Error(message) if message.contains("cannot be debugged"))
    );
}
