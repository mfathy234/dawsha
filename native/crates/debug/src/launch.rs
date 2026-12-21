//! The adapter and DAP launch arguments for a configuration (launchRequests.ts). A missing toolchain is reported by id so the UI can offer the install.

use std::net::TcpListener;
use std::path::{Path, PathBuf};

use dawsha_services::run_launch::resolve_executable;
use serde_json::{json, Map, Value};

use crate::config_detect::split_command_line;
use crate::configs::ResolvedConfig;
use crate::dap::launcher::{AdapterSpec, TransportKind};
use crate::model::{ExceptionFilter, SourceBreakpoint, ToolchainId};
use crate::session::{DebugLaunchRequest, Family, LaunchKind};
use crate::toolchain::Toolchain;

/// What a launch needs from the run service.
pub struct LaunchInput<'a> {
    pub config: &'a ResolvedConfig,
    pub root: &'a str,
    pub cwd: &'a str,
    pub app_id: &'a str,
    pub env: &'a [(String, String)],
    /// The built assembly of a .NET project.
    pub dll: Option<&'a str>,
    pub extra_args: &'a str,
    pub breakpoints: &'a [(String, Vec<SourceBreakpoint>)],
    pub exceptions: &'a [ExceptionFilter],
    pub toolchain: &'a dyn Toolchain,
    /// Path of the fake DAP adapter script when DAWSHA_FAKE_DAP is on.
    pub fake_adapter: Option<&'a str>,
}

/// The outcome of building a launch.
#[derive(Debug, Clone, PartialEq)]
pub enum LaunchResult {
    Ready(Box<DebugLaunchRequest>),
    Missing(ToolchainId),
    Error(String),
}

/// A free loopback port, chosen by binding and letting go.
pub fn free_port() -> Option<u16> {
    TcpListener::bind(("127.0.0.1", 0))
        .ok()?
        .local_addr()
        .ok()
        .map(|address| address.port())
}

/// `python3` where the system has it, `python` otherwise, and `python` on Windows.
pub fn resolve_python() -> String {
    if cfg!(windows) {
        return "python".to_string();
    }
    if resolve_executable("python3").is_some() {
        "python3".to_string()
    } else {
        "python".to_string()
    }
}

fn env_object(env: &[(String, String)]) -> Value {
    Value::Object(
        env.iter()
            .map(|(key, value)| (key.clone(), json!(value)))
            .collect::<Map<String, Value>>(),
    )
}

fn joined(root: &str, relative: &str) -> String {
    PathBuf::from(root)
        .join(relative)
        .to_string_lossy()
        .to_string()
}

fn stdio(command: String, args: Vec<String>, cwd: &str, env: Vec<(String, String)>) -> AdapterSpec {
    AdapterSpec {
        transport: TransportKind::Stdio,
        command,
        args,
        cwd: Some(cwd.to_string()),
        env,
        host: None,
        port: None,
    }
}

fn request(
    input: &LaunchInput<'_>,
    family: Family,
    adapter: AdapterSpec,
    args: Value,
) -> DebugLaunchRequest {
    DebugLaunchRequest {
        folder: input.root.to_string(),
        app_id: input.app_id.to_string(),
        name: input.config.base.name.clone(),
        adapter,
        family,
        request: LaunchKind::Launch,
        args,
        root: input.root.to_string(),
        breakpoints: input.breakpoints.to_vec(),
        exceptions: input.exceptions.to_vec(),
    }
}

fn dotnet_request(input: &LaunchInput<'_>, dll: &str, app_args: &[String]) -> LaunchResult {
    let cwd = input.cwd;
    let preferred = input.toolchain.dotnet_debugger();
    let order = if preferred == ToolchainId::SharpDbg {
        [ToolchainId::SharpDbg, ToolchainId::NetCoreDbg]
    } else {
        [ToolchainId::NetCoreDbg, ToolchainId::SharpDbg]
    };
    let dotnet = resolve_executable("dotnet")
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|| "dotnet".to_string());
    for id in order {
        let Some(place) = input.toolchain.location(id) else {
            continue;
        };
        let adapter = if id == ToolchainId::SharpDbg {
            stdio(
                dotnet.clone(),
                vec![place.entry.clone(), "--interpreter=vscode".to_string()],
                cwd,
                Vec::new(),
            )
        } else {
            stdio(
                place.entry.clone(),
                vec!["--interpreter=vscode".to_string()],
                cwd,
                Vec::new(),
            )
        };
        let args = json!({
            "program": dll,
            "args": app_args,
            "cwd": cwd,
            "env": env_object(input.env),
            "stopAtEntry": false,
            "console": "internalConsole",
            "justMyCode": true
        });
        return LaunchResult::Ready(Box::new(request(input, Family::Dotnet, adapter, args)));
    }
    LaunchResult::Missing(preferred)
}

fn node_request(input: &LaunchInput<'_>, place_entry: &str) -> LaunchResult {
    let config = input.config;
    let cwd = input.cwd;
    let Some(port) = free_port() else {
        return LaunchResult::Error("No free port is available for the debugger.".to_string());
    };
    let command = resolve_executable("node")
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|| "node".to_string());
    let adapter = AdapterSpec {
        transport: TransportKind::Tcp,
        command,
        args: vec![
            place_entry.to_string(),
            port.to_string(),
            "127.0.0.1".to_string(),
        ],
        cwd: Some(cwd.to_string()),
        env: Vec::new(),
        host: Some("127.0.0.1".to_string()),
        port: Some(port),
    };
    let base = json!({
        "type": "pwa-node",
        "name": config.base.name,
        "cwd": cwd,
        "env": env_object(input.env),
        "console": "internalConsole",
        "autoAttachChildProcesses": true,
        "skipFiles": ["<node_internals>/**"]
    });
    let mut args = base.as_object().cloned().unwrap_or_default();
    if let Some(test) = &config.test_launch {
        args.insert(
            "program".to_string(),
            json!(joined(input.root, &test.program)),
        );
        args.insert("args".to_string(), json!(test.args));
        return LaunchResult::Ready(Box::new(request(
            input,
            Family::Node,
            adapter,
            Value::Object(args),
        )));
    }
    let app_args = split_command_line(input.extra_args);
    if let Some(script) = &config.script {
        let mut runtime = vec!["run".to_string(), script.clone()];
        if !app_args.is_empty() {
            runtime.push("--".to_string());
            runtime.extend(app_args);
        }
        args.insert(
            "runtimeExecutable".to_string(),
            json!(config.manager.clone().unwrap_or_else(|| "npm".to_string())),
        );
        args.insert("runtimeArgs".to_string(), json!(runtime));
    } else {
        args.insert(
            "program".to_string(),
            json!(joined(input.root, &config.base.source)),
        );
    }
    LaunchResult::Ready(Box::new(request(
        input,
        Family::Node,
        adapter,
        Value::Object(args),
    )))
}

fn python_request(input: &LaunchInput<'_>, place_entry: &str) -> LaunchResult {
    let config = input.config;
    let interpreter = resolve_python();
    let python = resolve_executable(&interpreter)
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or(interpreter);
    let package_root = Path::new(place_entry)
        .parent()
        .and_then(Path::parent)
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default();
    let adapter = stdio(
        python.clone(),
        vec!["-m".to_string(), "debugpy.adapter".to_string()],
        input.cwd,
        vec![("PYTHONPATH".to_string(), package_root)],
    );
    let typed = split_command_line(&config.base.args);
    let program = config
        .py_file
        .clone()
        .or_else(|| typed.first().cloned())
        .unwrap_or_default();
    let args = json!({
        "type": "python",
        "name": config.base.name,
        "program": joined(input.root, &program),
        "args": typed.iter().skip(1).collect::<Vec<_>>(),
        "cwd": input.cwd,
        "env": env_object(input.env),
        "console": "internalConsole",
        "justMyCode": true,
        "python": python
    });
    LaunchResult::Ready(Box::new(request(input, Family::Python, adapter, args)))
}

/// The adapter and launch arguments for a configuration.
pub fn build_launch_request(input: &LaunchInput<'_>) -> LaunchResult {
    let config = input.config;
    let typed = split_command_line(input.extra_args);
    let app_args: Vec<String> = if config.base.kind == crate::model::ConfigKind::Net {
        config.app_args.clone()
    } else if config.script.is_some() {
        typed.iter().skip(2).cloned().collect()
    } else {
        typed
    };
    if let Some(fake) = input.fake_adapter {
        let adapter = stdio(
            "node".to_string(),
            vec![fake.to_string()],
            input.cwd,
            Vec::new(),
        );
        let program = input.dll.map(str::to_string).unwrap_or_else(|| {
            joined(
                input.root,
                config.project.as_deref().unwrap_or(&config.base.source),
            )
        });
        let args = json!({ "program": program, "cwd": input.cwd, "env": env_object(input.env), "args": app_args });
        return LaunchResult::Ready(Box::new(request(input, Family::Fake, adapter, args)));
    }
    match config.base.kind {
        crate::model::ConfigKind::Net => match input.dll {
            None => LaunchResult::Error("The project has not been built.".to_string()),
            Some(dll) => dotnet_request(input, dll, &app_args),
        },
        crate::model::ConfigKind::Node => match input.toolchain.location(ToolchainId::JsDebug) {
            None => LaunchResult::Missing(ToolchainId::JsDebug),
            Some(place) => node_request(input, &place.entry),
        },
        crate::model::ConfigKind::Python => match input.toolchain.location(ToolchainId::DebugPy) {
            None => LaunchResult::Missing(ToolchainId::DebugPy),
            Some(place) => python_request(input, &place.entry),
        },
        _ => LaunchResult::Error("This configuration cannot be debugged.".to_string()),
    }
}
