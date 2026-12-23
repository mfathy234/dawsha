//! What a command row says: its description or the command without its folder `cd`, and how a test run went.

use crate::tools::flat;
use crate::ToolCall;
use dawsha_timeline::test_run;

/// The row says what a command is for, or the command without its leading `cd` into the session folder.
pub(crate) fn shell_label(call: &mut ToolCall, command: &str, description: &str, folder: &str) {
    let described = !description.trim().is_empty();
    let shown = flat(if described {
        description
    } else {
        without_cd(command, folder)
    });
    call.described = described;
    call.label = (shown != call.target).then_some(shown);
}

/// A path as one comparable form: forward slashes, git-bash `/c/` as `c:/`, no trailing slash, lower case.
fn comparable(path: &str) -> String {
    let slashed = path.trim().trim_matches(['"', '\'']).replace('\\', "/");
    let drive = slashed
        .strip_prefix('/')
        .filter(|rest| rest.chars().nth(1).is_none_or(|c| c == '/'));
    let slashed = match drive.and_then(|rest| Some((rest.chars().next()?, rest.get(1..)?))) {
        Some((letter, rest)) if letter.is_ascii_alphabetic() => format!("{letter}:{rest}"),
        _ => slashed,
    };
    slashed.trim_end_matches('/').to_lowercase()
}

fn without_cd<'a>(command: &'a str, folder: &str) -> &'a str {
    let Some(rest) = command.trim_start().strip_prefix("cd ") else {
        return command;
    };
    let rest = rest.trim_start();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
    let end = match quote {
        Some(mark) => rest[1..].find(mark).map(|at| at + 2),
        None => rest.find([' ', ';', '&', '\n']),
    };
    let Some((path, after)) = end.and_then(|end| rest.split_at_checked(end)) else {
        return command;
    };
    let after = after.trim_start();
    let Some(next) = after.strip_prefix("&&").or_else(|| after.strip_prefix(';')) else {
        return command;
    };
    let (target, root) = (comparable(path), comparable(folder));
    let inside = !root.is_empty() && (target == root || target.starts_with(&format!("{root}/")));
    if inside && !next.trim().is_empty() {
        next.trim_start()
    } else {
        command
    }
}

/// "12 passed" for a test run; "failed" for a call that failed.
pub(crate) fn note_of(call: &ToolCall, output: &str, failed: bool) -> Option<String> {
    if call.verb == "Ran" && test_run::is_test_command(&call.target) {
        if let Some(counts) = test_run::parse_test_counts(output) {
            return Some(test_run::test_summary(&counts, failed.then_some(false)));
        }
    }
    failed.then(|| "failed".to_string())
}
