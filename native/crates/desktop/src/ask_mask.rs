//! Hides passwords, tokens and connection strings before text goes to an agent.

use regex::Regex;
use std::sync::OnceLock;

type Rules = OnceLock<Option<Vec<(Regex, &'static str)>>>;

static EXTRA_RULES: Rules = OnceLock::new();
static CODE_RULES: Rules = OnceLock::new();

const FAILED: &str = "[omitted because secret masking failed]";

/// A URL with a user and password, of any scheme.
const URL_LOGIN: (&str, &str) = (
    r"\b([A-Za-z][A-Za-z0-9+.-]*://)[^\s/:@]*:[^\s/@]+@",
    "${1}[masked]@",
);
/// Named keys of cloud connection strings, which have no separator before "Key" or "Secret".
const CLOUD_KEY: (&str, &str) = (
    r#"(?i)\b(AccountKey|SharedAccessKey|SharedAccessSignature|ApiKey|ClientSecret|AccessToken)(=)[^;\s"']+"#,
    "${1}${2}[masked]",
);
const SK_KEY: (&str, &str) = (r"\bsk-[A-Za-z0-9_-]{16,}", "sk-[masked]");

/// Queries and errors: connection strings, SQL passwords and logins in URLs of any scheme.
const EXTRA: &[(&str, &str)] = &[
    (
        r#"(?i)\b(password|pwd)(\s*=\s*)(?:\{[^}]*\}|[^;\s"'{][^;\r\n"']*)(;)"#,
        "${1}${2}[masked]${3}",
    ),
    (r#"(?i)\b(pwd)(\s*=\s*)[^;\s"'&]+"#, "${1}${2}[masked]"),
    (
        r#"(?i)\b(identified\s+by|password)(\s+)'(?:[^'\\]|\\.|'')*'"#,
        "${1}${2}'[masked]'",
    ),
    CLOUD_KEY,
    URL_LOGIN,
];

/// Source code: only literal secrets, so names such as `token = next()` stay readable.
const CODE: &[(&str, &str)] = &[
    (
        r#"(?i)\b(password|pwd)(=)[^;\s"'{(][^;\r\n"'()]*(;|"|')"#,
        "${1}${2}[masked]${3}",
    ),
    CLOUD_KEY,
    URL_LOGIN,
    (r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}", "Bearer [masked]"),
    (
        r#"(?i)((?:password|passwd|pwd|secret|token|api_?key)["']?\s*(?::|=|=>|:=)\s*[@$]?)(["'`])(?:\\.|[^\\"'`\r\n])+(["'`])"#,
        "${1}${2}[masked]${3}",
    ),
    SK_KEY,
];

/// Extensions whose values are written without quotes, so they take the full rules.
const SETTINGS_FILES: &[&str] = &[
    "env",
    "ini",
    "cfg",
    "conf",
    "config",
    "properties",
    "toml",
    "yaml",
    "yml",
    "json",
    "xml",
    "txt",
    "log",
];

fn apply(rules: &'static Rules, forms: &[(&str, &'static str)], text: &str) -> Option<String> {
    let rules = rules.get_or_init(|| {
        forms
            .iter()
            .map(|(pattern, with)| Regex::new(pattern).ok().map(|regex| (regex, *with)))
            .collect()
    });
    let mut out = text.to_string();
    for (regex, with) in rules.as_ref()? {
        out = regex.replace_all(&out, *with).into_owned();
    }
    Some(out)
}

/// Masks connection strings, SQL passwords and logins in URLs of any scheme.
pub fn mask_logins(text: &str) -> String {
    apply(&EXTRA_RULES, EXTRA, text).unwrap_or_else(|| FAILED.to_string())
}

/// Masks a query, an error message or a settings file: the rules above, then the ones for logs.
pub fn mask_secrets(text: &str) -> String {
    dawsha_services::agent_handoff::mask_secrets(&mask_logins(text))
}

/// Masks text taken from the file at `path`.
pub fn mask_code(path: &str, text: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let settings = name.rsplit_once('.').is_some_and(|(_, extension)| {
        SETTINGS_FILES
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    }) || name.to_ascii_lowercase().starts_with(".env");
    if settings {
        return mask_secrets(text);
    }
    apply(&CODE_RULES, CODE, text).unwrap_or_else(|| FAILED.to_string())
}
