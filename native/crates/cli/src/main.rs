//! The `dawsha` executable forwards commands to the native app.

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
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

fn connect_or_start(args: &[String], cwd: &str) -> dawsha_cli::Reply {
    let pane = match (
        std::env::var("DAWSHA_PANE_ID"),
        std::env::var("DAWSHA_PANE_TOKEN"),
    ) {
        (Ok(id), Ok(token)) => Some(dawsha_cli::PaneCredential { id, token }),
        _ => None,
    };
    let request = dawsha_cli::Request {
        args: args.to_vec(),
        cwd: cwd.to_string(),
        tty: Some(true),
        pane,
    };
    match dawsha_cli::send_request(&dawsha_cli::pipe_name(), &request) {
        Ok(reply) => reply,
        Err(_) => {
            let native = match std::env::current_exe() {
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
                return dawsha_cli::Reply { ok: false, exit: 1, out: "dawsha: Dawsha Native is not running and its app executable is unavailable. Start Dawsha Native first.".into() };
            }
            if let Err(error) = std::process::Command::new(native).spawn() {
                return dawsha_cli::Reply {
                    ok: false,
                    exit: 1,
                    out: format!("dawsha: could not start Dawsha Native: {error}"),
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
                out: "dawsha: Dawsha Native did not start in time. Open it, then try again.".into(),
            }
        }
    }
}
