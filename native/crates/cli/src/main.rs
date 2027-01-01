//! The `dawsha` executable forwards commands to the native app.

use std::io::IsTerminal;

fn main() {
    #[cfg(target_os = "macos")]
    dawsha_core::mac_env::init(false);
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let server = match args.first().map(String::as_str) {
        Some("--missions-mcp" | "missions-mcp") => Some(McpServer::Missions),
        Some("--http-mcp" | "http-mcp") => Some(McpServer::Http),
        Some("--plan-mcp") => Some(McpServer::Plan),
        Some("--checks-mcp") => Some(McpServer::Checks),
        Some("--orchestrator-mcp") => Some(McpServer::Orchestrator),
        Some("--worker-mcp") => Some(McpServer::Worker),
        Some("--notes-mcp") => Some(McpServer::Notes),
        Some("--db-mcp") => Some(McpServer::Database),
        Some("--knowledge-mcp") => Some(McpServer::Knowledge),
        Some("--factory-mcp") => Some(McpServer::Factory),
        Some("--app-mcp") => Some(McpServer::App),
        _ => None,
    };
    if let Some(server) = server {
        run_mcp(server);
        return;
    }
    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let reply = match dawsha_cli::parse(&args, &cwd) {
        Ok(dawsha_cli::CliCommand::Help) => dawsha_cli::Reply {
            ok: true,
            exit: 0,
            out: dawsha_cli::HELP_TEXT.into(),
        },
        Ok(dawsha_cli::CliCommand::Version) => dawsha_cli::Reply {
            ok: true,
            exit: 0,
            out: format!("Dawsha {}", env!("CARGO_PKG_VERSION")),
        },
        Ok(dawsha_cli::CliCommand::Open) => connect_or_start(&args, &cwd),
        Ok(_) => connect_or_start(&args, &cwd),
        Err(error) => dawsha_cli::Reply {
            ok: false,
            exit: 2,
            out: format!("dawsha: {error}"),
        },
    };
    if !reply.out.is_empty() {
        println!("{}", reply.out);
    }
    std::process::exit(reply.exit);
}

/// The pane this command runs in. A pane whose supervisor gave it no secret sends an empty one, so the app can say why
/// it is refused.
fn pane_credential() -> Option<dawsha_cli::PaneCredential> {
    let id = std::env::var("DAWSHA_PANE_ID").ok()?;
    let token = std::env::var("DAWSHA_PANE_TOKEN").unwrap_or_default();
    Some(dawsha_cli::PaneCredential { id, token })
}

/// The MCP servers this program can be.
enum McpServer {
    Missions,
    Http,
    Plan,
    Checks,
    /// The Orchestrator's tools.
    Orchestrator,
    /// The tools of one of its tasks.
    Worker,
    Notes,
    Database,
    Knowledge,
    /// The inbox and the runs, for a session of the person's own.
    Factory,
    /// Costs, releases, limits, clean-up, mockups and what happened while the person was away.
    App,
}

fn run_mcp(server: McpServer) {
    let cwd = std::env::current_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    let pane = pane_credential();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let send = |args| {
        let request = dawsha_cli::Request {
            args,
            cwd: cwd.clone(),
            tty: Some(false),
            pane: pane.clone(),
        };
        dawsha_cli::send_request(&dawsha_cli::pipe_name(), &request)
            .map_err(|_| "Dawsha is not running.".to_string())
    };
    let (input, output) = (stdin.lock(), stdout.lock());
    let result = match server {
        McpServer::Missions => dawsha_cli::missions_mcp::serve_stdio(input, output, send),
        McpServer::Http => dawsha_cli::http_mcp::serve_stdio(input, output, send),
        McpServer::Plan => dawsha_cli::session_mcp::serve_plan(input, output, send),
        McpServer::Checks => {
            let ask = checks_start(cwd.clone(), pane.clone());
            dawsha_cli::session_mcp::serve_checks(input, output, send, ask)
        }
        McpServer::Orchestrator => {
            dawsha_cli::orchestrator_mcp::serve_stdio(input, output, send, true)
        }
        McpServer::Worker => dawsha_cli::orchestrator_mcp::serve_stdio(input, output, send, false),
        McpServer::Notes => dawsha_cli::notes_mcp::serve_notes(input, output, send),
        McpServer::Database => {
            dawsha_cli::db_mcp::serve_db(input, output, send, db_start(cwd.clone(), pane.clone()))
        }
        McpServer::Factory => dawsha_cli::factory_mcp::serve_factory(input, output, send),
        McpServer::App => dawsha_cli::app_mcp::serve_app(input, output, send),
        McpServer::Knowledge => {
            let ask = knowledge_start(cwd.clone(), pane.clone());
            dawsha_cli::knowledge_mcp::serve_knowledge(input, output, send, ask)
        }
    };
    if result.is_err() {
        std::process::exit(1);
    }
}

fn db_start(
    cwd: String,
    pane: Option<dawsha_cli::PaneCredential>,
) -> impl FnMut() -> Option<String> {
    use dawsha_cli::db_mcp::{quickly, start_args, told, QUICK};
    move || {
        let request = dawsha_cli::Request {
            args: start_args(),
            cwd: cwd.clone(),
            tty: Some(false),
            pane: pane.clone(),
        };
        Some(quickly(QUICK, move || {
            let reply = dawsha_cli::send_request(&dawsha_cli::pipe_name(), &request).ok()?;
            told(&reply)
        }))
    }
}

/// Asks the window what a session starting the facts server should be told, without keeping it waiting.
fn knowledge_start(
    cwd: String,
    pane: Option<dawsha_cli::PaneCredential>,
) -> impl FnMut() -> Option<String> {
    use dawsha_cli::knowledge_mcp::{quickly, start_args, told, QUICK};
    move || {
        let request = dawsha_cli::Request {
            args: start_args(),
            cwd: cwd.clone(),
            tty: Some(false),
            pane: pane.clone(),
        };
        Some(quickly(QUICK, move || {
            let reply = dawsha_cli::send_request(&dawsha_cli::pipe_name(), &request).ok()?;
            told(&reply)
        }))
    }
}

/// [`knowledge_start`] for the checks server, which has nothing to say unless the person turned pictures on.
fn checks_start(
    cwd: String,
    pane: Option<dawsha_cli::PaneCredential>,
) -> impl FnMut() -> Option<String> {
    use dawsha_cli::knowledge_mcp::{told, within, QUICK};
    move || {
        let request = dawsha_cli::Request {
            args: dawsha_cli::session_mcp::checks_start_args(),
            cwd: cwd.clone(),
            tty: Some(false),
            pane: pane.clone(),
        };
        within(QUICK, move || {
            let reply = dawsha_cli::send_request(&dawsha_cli::pipe_name(), &request).ok()?;
            told(&reply)
        })
    }
}

fn connect_or_start(args: &[String], cwd: &str) -> dawsha_cli::Reply {
    let pane = pane_credential();
    let request = dawsha_cli::Request {
        args: args.to_vec(),
        cwd: cwd.to_string(),
        tty: Some(std::io::stdout().is_terminal()),
        pane,
    };
    match dawsha_cli::send_request(&dawsha_cli::pipe_name(), &request) {
        Ok(reply) => reply,
        // An agent's command acts on the app that started its pane, so it never opens a new one.
        Err(_) if matches!(args.first().map(String::as_str), Some("agent" | "missions" | "http" | "plan" | "checks" | "db" | "knowledge" | "factory" | "app" | "orch")) => {
            dawsha_cli::Reply {
                ok: false,
                exit: 1,
                out: r#"{"ok":false,"error":{"code":"unavailable","message":"Dawsha is not running."}}"#
                    .into(),
            }
        }
        Err(_) => {
            // The terminal command is a link on macOS, and the app is beside the program it points at.
            let own = std::env::current_exe().and_then(|path| {
                if cfg!(windows) {
                    Ok(path)
                } else {
                    path.canonicalize()
                }
            });
            let native = match own {
                Ok(path) => path.with_file_name(if cfg!(windows) {
                    "dawsha-native.exe"
                } else {
                    "dawsha-native"
                }),
                Err(error) => {
                    return dawsha_cli::Reply {
                        ok: false,
                        exit: 1,
                        out: format!("dawsha: could not locate the native app: {error}"),
                    }
                }
            };
            if !native.is_file() {
                return dawsha_cli::Reply { ok: false, exit: 1, out: "dawsha: Dawsha is not running and its app executable is unavailable. Start Dawsha first.".into() };
            }
            if let Err(error) = std::process::Command::new(native).spawn() {
                return dawsha_cli::Reply {
                    ok: false,
                    exit: 1,
                    out: format!("dawsha: could not start Dawsha: {error}"),
                };
            }
            for _ in 0..50 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if let Ok(reply) = dawsha_cli::send_request(&dawsha_cli::pipe_name(), &request) {
                    return reply;
                }
            }
            dawsha_cli::Reply {
                ok: false,
                exit: 1,
                out: "dawsha: Dawsha did not start in time. Open it, then try again.".into(),
            }
        }
    }
}
