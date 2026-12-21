//! Text helpers behind run-configuration detection: entry lines, addresses, compose services and command lines (configs.ts).

use std::sync::OnceLock;

use regex::Regex;

static MAIN: OnceLock<Option<Regex>> = OnceLock::new();
static SPLIT_ARGS: OnceLock<Option<Regex>> = OnceLock::new();
static SCRIPT_PORT: OnceLock<Option<Regex>> = OnceLock::new();

fn cached<'a>(cell: &'a OnceLock<Option<Regex>>, pattern: &str) -> Option<&'a Regex> {
    cell.get_or_init(|| Regex::new(pattern).ok()).as_ref()
}

/// The 1-based line a C# program starts on: `Main`, or the first top-level statement. None for a namespace or type first.
pub fn find_entry_line(source: &str) -> Option<usize> {
    let lines: Vec<&str> = source
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let main = cached(
        &MAIN,
        r"\bstatic\s+(?:async\s+)?(?:void|int|Task|Task<int>)\s+Main\s*\(",
    )?;
    if let Some(index) = lines.iter().position(|line| main.is_match(line)) {
        return Some(index + 1);
    }
    let mut in_block = false;
    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if in_block {
            if line.contains("*/") {
                in_block = false;
            }
            continue;
        }
        if line.starts_with("/*") {
            in_block = !line.contains("*/");
            continue;
        }
        if line.is_empty()
            || line.starts_with("//")
            || line.starts_with('#')
            || is_using(line)
            || is_file_namespace(line)
        {
            continue;
        }
        if is_type_declaration(line) || line.starts_with("namespace") {
            return None;
        }
        return Some(index + 1);
    }
    None
}

fn is_using(line: &str) -> bool {
    let rest = line.strip_prefix("global ").unwrap_or(line).trim_start();
    rest.strip_prefix("using")
        .is_some_and(|after| after.is_empty() || after.starts_with(char::is_whitespace))
}

/// `namespace X.Y;` with a file-scoped body.
fn is_file_namespace(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("namespace") else {
        return false;
    };
    let Some(name) = rest.trim().strip_suffix(';') else {
        return false;
    };
    let parts: Vec<&str> = name.trim().split('.').collect();
    parts
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

fn is_type_declaration(line: &str) -> bool {
    let mut words = line.split_whitespace().peekable();
    while let Some(word) = words.peek() {
        if matches!(
            *word,
            "public" | "internal" | "static" | "sealed" | "abstract" | "partial"
        ) {
            words.next();
        } else {
            break;
        }
    }
    matches!(
        words.next(),
        Some("class" | "record" | "struct" | "interface" | "enum")
    )
}

/// The first `http(s)://` address in a `;`-separated list.
pub fn first_url(value: &str) -> Option<String> {
    value
        .split(';')
        .map(str::trim)
        .find(|part| {
            let lower = part.to_ascii_lowercase();
            lower.starts_with("http://") || lower.starts_with("https://")
        })
        .map(str::to_string)
}

/// The address a package script is likely to listen on, from its command text.
pub fn guess_script_url(command: &str) -> Option<String> {
    let explicit = cached(&SCRIPT_PORT, r"(?:--port|-p)[ =](\d{2,5})\b")
        .and_then(|re| re.captures(command))
        .and_then(|found| found.get(1))
        .and_then(|port| port.as_str().parse::<u32>().ok());
    let port = explicit.or_else(|| {
        let guesses: [(&str, u32); 4] = [
            (r"\bng\s+serve\b", 4200),
            (r"\bvite\b", 5173),
            (r"\bnext\b", 3000),
            (r"\bnuxt\b", 3000),
        ];
        guesses
            .iter()
            .find(|(pattern, _)| Regex::new(pattern).is_ok_and(|re| re.is_match(command)))
            .map(|(_, port)| *port)
    })?;
    Some(format!("http://localhost:{port}"))
}

fn is_services_key(line: &str) -> bool {
    line.strip_prefix("services")
        .is_some_and(|rest| rest.trim_start().starts_with(':'))
}

/// Service names under `services:` in a compose file, at most 40.
pub fn parse_compose_services(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let Some(begin) = lines.iter().position(|line| is_services_key(line)) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut indent: Option<usize> = None;
    for line in &lines[begin + 1..] {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let spaces = line.len() - line.trim_start().len();
        if spaces == 0 {
            break;
        }
        let level = *indent.get_or_insert(spaces);
        if spaces == level {
            if let Some(name) = service_name(line.trim()) {
                names.push(name);
            }
        }
    }
    names.truncate(40);
    names
}

fn service_name(line: &str) -> Option<String> {
    let unquoted = line.trim_start_matches(['"', '\'']);
    let name: String = unquoted
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        .collect();
    let first_ok = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    let rest = unquoted[name.len()..]
        .trim_start_matches(['"', '\''])
        .trim_start();
    (first_ok && rest.starts_with(':')).then_some(name)
}

/// Splits a command line like a shell would for plain words and double or single quotes.
pub fn split_command_line(value: &str) -> Vec<String> {
    let Some(re) = cached(&SPLIT_ARGS, r#""([^"]*)"|'([^']*)'|(\S+)"#) else {
        return Vec::new();
    };
    re.captures_iter(value)
        .filter_map(|found| {
            found
                .get(1)
                .or_else(|| found.get(2))
                .or_else(|| found.get(3))
                .map(|part| part.as_str().to_string())
        })
        .collect()
}

/// Wraps a word in double quotes when it holds whitespace, escaping quotes and backslashes.
pub fn quote(value: &str) -> String {
    if value.chars().any(char::is_whitespace) {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        value.to_string()
    }
}

/// Forward slashes for a path.
pub fn slash(value: &str) -> String {
    value.replace('\\', "/")
}
