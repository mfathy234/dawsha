//! What the list of models needs from this PC and from Settings: where the programs are and where the servers listen.

use crate::agent_program;
use crate::missions_ui::locator::Search;
use crate::pane::Kind;
use crate::settings_more::More;
use dawsha_models::{Addresses, Program, Tool};
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map_or_else(std::env::temp_dir, PathBuf::from)
}

pub fn addresses(more: &More) -> Addresses {
    Addresses {
        lm_studio: Some(more.lm_studio_address.clone())
            .filter(|address| !address.is_empty())
            .or_else(|| lm_studio_port(&home()).map(|port| format!("http://127.0.0.1:{port}")))
            .unwrap_or_default(),
        ollama: more.ollama_address.clone(),
    }
}

/// The port LM Studio was set to, from its own settings file.
fn lm_studio_port(home: &Path) -> Option<u16> {
    const LARGEST: u64 = 64 * 1024;
    let file = home
        .join(".lmstudio")
        .join(".internal")
        .join("http-server-config.json");
    if std::fs::metadata(&file).ok()?.len() > LARGEST {
        return None;
    }
    let settings: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
    let port = u16::try_from(settings["port"].as_u64()?).ok()?;
    (port > 0).then_some(port)
}

/// The program of a tool, by its full path. For `dawsha_models::Search::locate`.
pub fn locate(tool: Tool) -> Option<Program> {
    let search = agent_program::this_pc();
    let (kind, configured, args): (_, _, &[&str]) = match tool {
        Tool::Codex => (Kind::Codex, None, &["debug", "models"]),
        Tool::Agy => (
            Kind::Antigravity,
            crate::settings_more::agy_override(),
            &["models"],
        ),
        Tool::Lms => return lms(&search),
    };
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let found = agent_program::find(kind, configured.as_deref(), &args, &search).ok()?;
    Some(Program {
        program: found.program,
        before: found.before,
    })
}

fn lms(search: &Search) -> Option<Program> {
    let installed = home().join(".lmstudio").join("bin");
    let file = if search.windows { "lms.exe" } else { "lms" };
    let dirs = search.path_dirs.iter().chain([&installed]);
    let path = dirs.map(|dir| dir.join(file)).find(|path| path.is_file())?;
    Some(Program {
        program: path.to_string_lossy().into_owned(),
        before: Vec::new(),
    })
}
