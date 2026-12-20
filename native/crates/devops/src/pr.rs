//! Pull request input checks and the guarded merge command: plain gh flags only, never a repository override.

const MERGE_TOKEN_CHARS: &str = "._:=@/-";

/// Validates a PR title according to the Electron UI limits.
pub fn title_problem(title: &str) -> Option<&'static str> {
    if title.trim().is_empty() {
        return Some("Give the pull request a title.");
    }
    if title.chars().count() > 256 {
        return Some("Keep the title under 256 characters.");
    }
    if title.chars().any(|c| c.is_control()) {
        return Some("The title cannot contain line breaks or control characters.");
    }
    None
}

/// Validates a PR description.
pub fn body_problem(body: &str) -> Option<&'static str> {
    if body.chars().count() > 20_000 {
        return Some("Keep the description under 20000 characters.");
    }
    if body.contains('\0') {
        return Some("The description cannot contain null characters.");
    }
    None
}

/// Validates an optional base branch name.
pub fn base_problem(base: &str) -> Option<&'static str> {
    if base.is_empty() {
        return None;
    }
    let valid = base
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        && base
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && !base.contains("..")
        && !base.ends_with('/')
        && !base.ends_with(".lock");
    if base.chars().count() > 200 || !valid {
        Some("That is not a valid branch name.")
    } else {
        None
    }
}

/// Whether a value is a plausible pull request number.
pub fn is_pr_number(number: u64) -> bool {
    number > 0 && number < 1_000_000_000
}

/// Whether a value is a full 40-character commit id.
pub fn is_commit_sha(value: &str) -> bool {
    value.len() == 40 && value.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_merge_token(token: &str) -> bool {
    !token.is_empty()
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || MERGE_TOKEN_CHARS.contains(c))
}

/// Parses a project's merge command into `gh pr merge` arguments, and whether it asks for `--admin`.
///
/// The command runs without a shell, so only plain flags are accepted. The number in the command, if any, must be this pull request.
pub fn parse_merge_command(
    command: &str,
    number: u64,
    head_sha: &str,
) -> Result<(Vec<String>, bool), String> {
    let template = if command.trim().is_empty() {
        "gh pr merge <n> --squash"
    } else {
        command.trim()
    };
    let tokens: Vec<&str> = template.split_whitespace().collect();
    if tokens.first() != Some(&"gh")
        || tokens.get(1) != Some(&"pr")
        || tokens.get(2) != Some(&"merge")
    {
        return Err("The merge command must start with \"gh pr merge\".".into());
    }
    if !is_pr_number(number) {
        return Err("That is not a pull request number.".into());
    }
    let flags: Vec<&str> = tokens[3..]
        .iter()
        .copied()
        .filter(|token| *token != "<n>" && *token != "{n}")
        .collect();
    if flags.iter().any(|token| !is_merge_token(token)) {
        return Err("Use only plain flags in the merge command, like --squash or --admin.".into());
    }
    if flags
        .iter()
        .any(|token| token.starts_with("--repo") || token.starts_with("-R"))
    {
        return Err("Leave out --repo: Dawsha merges the pull request of this session.".into());
    }
    let numbers: Vec<&str> = flags
        .iter()
        .copied()
        .filter(|token| token.chars().all(|c| c.is_ascii_digit()) && !token.is_empty())
        .collect();
    if numbers.iter().any(|token| *token != number.to_string()) {
        return Err("The merge command names a different pull request.".into());
    }
    let others: Vec<String> = flags
        .iter()
        .filter(|token| !numbers.contains(token))
        .map(|token| (*token).to_owned())
        .collect();
    let admin = others.iter().any(|flag| flag == "--admin");
    let has_head = others
        .iter()
        .any(|flag| flag.starts_with("--match-head-commit"));
    let mut args = vec!["pr".to_owned(), "merge".to_owned(), number.to_string()];
    args.extend(others);
    if is_commit_sha(head_sha) && !has_head {
        args.push(format!("--match-head-commit={head_sha}"));
    }
    Ok((args, admin))
}
