//! Parsing and validation for GitHub and Azure DevOps remotes.

/// A GitHub repository remote.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GithubRemote {
    pub host: String,
    pub owner: String,
    pub repo: String,
}

/// An Azure DevOps Git repository remote.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AzureRemote {
    pub host: String,
    pub org: String,
    pub project: String,
    pub repo: String,
}

/// A supported DevOps remote.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DevopsRemote {
    Github(GithubRemote),
    Azure(AzureRemote),
}

fn valid_part(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.chars().any(|c| c == '/' || c == '\\' || c.is_control())
}
fn valid_name(s: &str) -> bool {
    valid_part(s) && !s.starts_with('-')
}
fn github_name(s: &str) -> bool {
    valid_name(s)
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Parses common HTTPS, HTTP, SSH and scp-style remotes without normalizing dot segments.
pub fn parse_remote(input: &str, enterprise_hosts: &[String]) -> Option<DevopsRemote> {
    let address =
        if let Some((host, path)) = input.strip_prefix("git@").and_then(|v| v.split_once(':')) {
            format!("ssh://{host}/{path}")
        } else if input.contains("://") {
            input.to_owned()
        } else {
            return None;
        };
    let (scheme, rest) = address.split_once("://")?;
    if !matches!(scheme, "https" | "http" | "ssh" | "git") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority
        .rsplit('@')
        .next()?
        .split(':')
        .next()?
        .to_ascii_lowercase();
    if host.is_empty() || host.contains('\\') {
        return None;
    }
    let raw_path = rest
        .strip_prefix(authority)?
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    let mut parts = Vec::new();
    for part in raw_path.split('/').filter(|s| !s.is_empty()) {
        let decoded = decode_component(part)?;
        if !valid_part(&decoded) {
            return None;
        }
        parts.push(decoded);
    }
    let repo = parts
        .last()
        .map(|part| part.strip_suffix(".git").unwrap_or(part.as_str()))?;
    if !valid_name(repo) {
        return None;
    }
    if host == "github.com"
        || host.ends_with(".ghe.com")
        || enterprise_hosts
            .iter()
            .any(|h| h.eq_ignore_ascii_case(&host))
    {
        if parts.len() != 2 {
            return None;
        }
        let owner = parts[0].strip_suffix(".git").unwrap_or(&parts[0]);
        if !github_name(owner) || !github_name(repo) {
            return None;
        }
        return Some(DevopsRemote::Github(GithubRemote {
            host,
            owner: owner.to_owned(),
            repo: repo.to_owned(),
        }));
    }
    let azure = |org: &str, project: &str| {
        DevopsRemote::Azure(AzureRemote {
            host: "dev.azure.com".into(),
            org: org.into(),
            project: project.into(),
            repo: repo.to_owned(),
        })
    };
    match host.as_str() {
        "dev.azure.com" if parts.len() == 4 && parts[2] == "_git" => {
            Some(azure(&parts[0], &parts[1]))
        }
        "dev.azure.com" if parts.len() == 3 && parts[1] == "_git" => Some(azure(&parts[0], repo)),
        "ssh.dev.azure.com" | "vs-ssh.visualstudio.com" if parts.len() == 4 && parts[0] == "v3" => {
            Some(azure(&parts[1], &parts[2]))
        }
        _ if host.ends_with(".visualstudio.com") => {
            let org = host.strip_suffix(".visualstudio.com")?;
            let path = if parts.first().map(String::as_str) == Some("DefaultCollection") {
                &parts[1..]
            } else {
                &parts[..]
            };
            if path.len() == 3 && path[1] == "_git" {
                Some(azure(org, &path[0]))
            } else if path.len() == 2 && path[0] == "_git" {
                Some(azure(org, repo))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn decode_component(value: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            let mut encoded = [0; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut encoded).as_bytes());
            continue;
        }
        let a = chars.next()?.to_digit(16)?;
        let b = chars.next()?.to_digit(16)?;
        let byte = u8::try_from(a * 16 + b).ok()?;
        bytes.push(byte);
    }
    String::from_utf8(bytes).ok()
}
