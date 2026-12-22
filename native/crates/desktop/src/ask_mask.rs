//! Hides passwords, tokens and connection strings before text goes to an agent.

use regex::Regex;
use std::sync::OnceLock;

type Rules = OnceLock<Option<Vec<(Regex, &'static str)>>>;

static EXTRA_RULES: Rules = OnceLock::new();
static RELEASED_RULES: Rules = OnceLock::new();
static CODE_RULES: Rules = OnceLock::new();
static BASE64_RUN: OnceLock<Option<Regex>> = OnceLock::new();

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

/// The released app's rules.
const RELEASED: &[(&str, &str)] = &[
    (r"(?i)\bBearer\s+\S+", "Bearer [masked]"),
    (r"\bBasic\s+[A-Za-z0-9+/=._~-]{8,}", "Basic [masked]"),
    (
        r#"(?i)\b((?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret)["']?)(\s*[:=]\s*)(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|[^\s"'&,}]+)"#,
        "${1}${2}[masked]",
    ),
    (
        r#"(?i)(--(?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret))\s+(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|\S+)"#,
        "${1} [masked]",
    ),
    SK_KEY,
    (r"\b[0-9a-fA-F]{24,}\b", "[masked]"),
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

/// Masks a query, an error message or a settings file.
pub fn mask_secrets(text: &str) -> String {
    let base64 = BASE64_RUN.get_or_init(|| Regex::new(r"\b[A-Za-z0-9+/]{24,}={0,2}").ok());
    let out =
        apply(&EXTRA_RULES, EXTRA, text).and_then(|out| apply(&RELEASED_RULES, RELEASED, &out));
    let (Some(out), Some(base64)) = (out, base64.as_ref()) else {
        return FAILED.to_string();
    };
    base64
        .replace_all(&out, |found: &regex::Captures<'_>| -> String {
            let value = found.get(0).map_or("", |m| m.as_str());
            let mixed = value.bytes().any(|b| b.is_ascii_alphabetic())
                && value.bytes().any(|b| b.is_ascii_digit());
            if mixed { "[masked]" } else { value }.to_string()
        })
        .into_owned()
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
