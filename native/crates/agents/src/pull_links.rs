//! Reads pull request links strictly: a GitHub or Azure DevOps address with every part checked.

const MOST_DIGITS: usize = 10;

fn named(part: &str, extra: &[char], max: usize) -> bool {
    !part.is_empty()
        && part.len() <= max
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || extra.contains(&ch))
}

fn number(part: &str) -> Option<u64> {
    let digits =
        !part.is_empty() && part.len() <= MOST_DIGITS && part.chars().all(|ch| ch.is_ascii_digit());
    part.parse().ok().filter(|value| digits && *value > 0)
}

/// The link of pull request `number` of a GitHub repository written `owner/name`.
pub(crate) fn github_link(repository: &str, id: u64) -> Option<String> {
    let (owner, name) = repository.split_once('/')?;
    let ok = named(owner, &['-'], 39) && named(name, &['.', '_', '-'], 100) && id > 0;
    ok.then(|| format!("https://github.com/{owner}/{name}/pull/{id}"))
}

/// The pull request `token` names, with anything after its number left out.
pub(crate) fn pull_url(token: &str) -> Option<String> {
    let clean = !token
        .chars()
        .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '\\' | '<' | '>' | '`'));
    let rest = token.strip_prefix("https://").filter(|_| clean)?;
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    let parts = path.split('/').collect::<Vec<_>>();
    match parts.as_slice() {
        ["github.com", owner, name, "pull", id, ..] => {
            github_link(&format!("{owner}/{name}"), number(id)?)
        }
        ["dev.azure.com", org, project, "_git", repository, "pullrequest", id, ..] => {
            let segment = |part: &str| named(part, &['.', '_', '-', '~', '%'], 200);
            let ok = segment(org) && segment(project) && segment(repository);
            let id = number(id)?;
            ok.then(|| {
                format!("https://dev.azure.com/{org}/{project}/_git/{repository}/pullrequest/{id}")
            })
        }
        _ => None,
    }
}

/// The text without its fenced blocks and inline code, which hold examples and pasted output.
fn prose(text: &str) -> String {
    let mut fenced = false;
    let mut out = String::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        for (at, piece) in line.split('`').enumerate() {
            if at % 2 == 0 {
                out.push_str(piece);
            } else {
                out.push(' ');
            }
        }
        out.push('\n');
    }
    out
}

/// The pull requests a sentence links, each written as a link of its own.
pub(crate) fn links_in_prose(text: &str) -> Vec<String> {
    if !text.contains("https://") {
        return Vec::new();
    }
    let text = prose(text);
    let mut found: Vec<String> = Vec::new();
    for (start, _) in text.match_indices("https://") {
        let before = text[..start].chars().next_back();
        if before.is_some_and(|ch| !(ch.is_whitespace() || "([<*_:;,-".contains(ch))) {
            continue;
        }
        let rest = &text[start..];
        let end = rest
            .find(|ch: char| ch.is_whitespace() || "<>)]\"'\\,".contains(ch))
            .unwrap_or(rest.len());
        // A link that runs into a quote or a backslash is part of code.
        if rest[end..].starts_with(['"', '\'', '\\']) {
            continue;
        }
        let token = rest[..end].trim_end_matches(['.', ';', ':', '!', '?', '*', '_']);
        if let Some(url) = pull_url(token) {
            if !found.iter().any(|known| known.eq_ignore_ascii_case(&url)) {
                found.push(url);
            }
        }
    }
    found
}
