//! The program an agent pane starts: a full path, never a bare name. `cmd.exe` looks for a bare name in the project's
//! folder first, so a repository could bring its own `claude.cmd`.

use crate::missions_ui::locator::{locate, search_from_env, Search};
use crate::pane::Kind;
use crate::system_words::THIS_PC;
use std::path::{Path, PathBuf};

/// What to start, and the words that come before the agent's own arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProgram {
    pub program: String,
    pub before: Vec<String>,
}

/// The folders of this PC an agent may be in: PATH and the places its installers use.
pub fn this_pc() -> Search {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let lookup = |name: &str| std::env::var(name).ok();
    search_from_env(&path, &lookup, home.as_deref())
}

/// Finds the agent. The native program runs by itself. Only when there is none does npm's `.cmd` run, by its full path
/// and without anything `cmd.exe` would read as a command.
pub fn find(
    kind: Kind,
    configured: Option<&str>,
    args: &[String],
    search: &Search,
) -> Result<AgentProgram, String> {
    let name = match kind {
        Kind::Claude => "claude",
        Kind::Codex => "codex",
        Kind::Antigravity => "agy",
        Kind::Shell => return Err("A shell is not an agent.".into()),
    };
    if let Ok(path) = locate(name, configured, search) {
        return Ok(AgentProgram {
            program: path.to_string_lossy().into_owned(),
            before: Vec::new(),
        });
    }
    let label = kind.label();
    let script = script_of(configured.unwrap_or(name), search).ok_or_else(|| {
        format!("{label} was not found on {THIS_PC}. Settings, Agents can install it.")
    })?;
    let script = script.to_string_lossy().into_owned();
    if std::iter::once(&script)
        .chain(args)
        .any(|word| has_shell_syntax(word))
    {
        return Err(format!(
            "{label} is installed as a script, which cannot be started safely with these folders or arguments. Install its own program from Settings, Agents."
        ));
    }
    // After `call`, cmd.exe leaves the quotes round a path with spaces alone.
    let before = ["/d", "/c", "call", script.as_str()].map(str::to_string);
    Ok(AgentProgram {
        program: "cmd.exe".into(),
        before: before.into(),
    })
}

fn script_of(name: &str, search: &Search) -> Option<PathBuf> {
    if !search.windows {
        return None;
    }
    let is_script = |path: &Path| {
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
            && path.is_file()
    };
    let direct = Path::new(name);
    if direct.is_absolute() {
        return is_script(direct).then(|| direct.to_path_buf());
    }
    if name.contains(['\\', '/', ':']) {
        return None;
    }
    search
        .path_dirs
        .iter()
        .chain(&search.claude_dirs)
        .chain(&search.agy_dirs)
        .flat_map(|dir| ["cmd", "bat"].map(|ext| dir.join(format!("{name}.{ext}"))))
        .find(|path| is_script(path))
}

fn has_shell_syntax(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '"' | '&' | '|' | '<' | '>' | '^' | '%' | '!') || c.is_control())
}
