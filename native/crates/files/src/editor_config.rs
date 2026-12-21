//! `.editorconfig` resolution for a project file, and the save step that applies its line-ending, whitespace and final-newline rules.

use dawsha_git::real_path;
use dawsha_workspace::{contains_project_path, resolve_project_file};
use globset::GlobBuilder;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const MAX_SIZE: i64 = 256;

/// The indent style a file asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndentStyle {
    Tab,
    Space,
}

/// The line ending a file asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndOfLine {
    Lf,
    Crlf,
    Cr,
}

/// The `.editorconfig` properties that apply to one file. Anything the files do not set is None.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorConfigRules {
    pub indent_style: Option<IndentStyle>,
    pub indent_size: Option<u32>,
    pub tab_width: Option<u32>,
    pub end_of_line: Option<EndOfLine>,
    pub insert_final_newline: Option<bool>,
    pub trim_trailing_whitespace: Option<bool>,
}

/// One `.editorconfig` file: whether it is a root, and its sections (a glob and its properties) in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ConfigFile {
    dir: PathBuf,
    root: bool,
    sections: Vec<(String, Vec<(String, String)>)>,
}

fn parse_config(dir: PathBuf, text: &str) -> ConfigFile {
    let mut file = ConfigFile {
        dir,
        root: false,
        sections: Vec::new(),
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(inner) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            file.sections.push((inner.to_string(), Vec::new()));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_lowercase();
        let value = value.trim().to_lowercase();
        match file.sections.last_mut() {
            Some((_, props)) => props.push((key, value)),
            None if key == "root" => file.root = value == "true",
            None => {}
        }
    }
    file
}

/// The config files that apply to `full`, nearest first, stopping at a root file or the project root.
fn config_files(root: &Path, full: &Path) -> Vec<ConfigFile> {
    let mut files = Vec::new();
    let mut dir = full.parent().map(Path::to_path_buf);
    while let Some(current) = dir.filter(|current| contains_project_path(root, current)) {
        let name = current.join(".editorconfig");
        if let Some(file) = read_config(root, &name, &current) {
            let stop = file.root;
            files.push(file);
            if stop {
                break;
            }
        }
        if current == root {
            break;
        }
        dir = current.parent().map(Path::to_path_buf);
    }
    files
}

fn read_config(root: &Path, name: &Path, dir: &Path) -> Option<ConfigFile> {
    let actual = real_path(name)?;
    if !contains_project_path(root, &actual) {
        return None;
    }
    let meta = fs::metadata(&actual).ok()?;
    if meta.len() > MAX_CONFIG_BYTES {
        return None;
    }
    let text = fs::read_to_string(&actual).ok()?;
    Some(parse_config(dir.to_path_buf(), &text))
}

/// Whether a section glob applies to a file, matched relative to the folder of its config file.
fn section_matches(glob: &str, rel: &str) -> bool {
    let pattern = match glob.strip_prefix('/') {
        Some(anchored) => anchored.to_string(),
        None if glob.contains('/') => glob.to_string(),
        None => format!("**/{glob}"),
    };
    GlobBuilder::new(&pattern)
        .literal_separator(true)
        .build()
        .map(|compiled| compiled.compile_matcher().is_match(rel))
        .unwrap_or(false)
}

fn merged_props(files: &[ConfigFile], full: &Path) -> Vec<(String, String)> {
    let mut props: Vec<(String, String)> = Vec::new();
    for file in files.iter().rev() {
        let Ok(rel) = full.strip_prefix(&file.dir) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        for (glob, section) in &file.sections {
            if !section_matches(glob, &rel) {
                continue;
            }
            for (key, value) in section {
                props.retain(|(known, _)| known != key);
                if value != "unset" {
                    props.push((key.clone(), value.clone()));
                }
            }
        }
    }
    props
}

fn size_value(value: Option<&String>) -> Option<u32> {
    let number: i64 = value?.parse().ok()?;
    if (1..=MAX_SIZE).contains(&number) {
        u32::try_from(number).ok()
    } else {
        None
    }
}

fn rules_from(props: &[(String, String)]) -> EditorConfigRules {
    let get = |name: &str| {
        props
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    };
    let indent_size = get("indent_size");
    let tab_width = size_value(get("tab_width"));
    let numeric_indent = size_value(indent_size);
    let indent_size_value = if indent_size.is_some_and(|value| value == "tab") {
        tab_width
    } else {
        numeric_indent
    };
    EditorConfigRules {
        indent_style: match get("indent_style").map(String::as_str) {
            Some("tab") => Some(IndentStyle::Tab),
            Some("space") => Some(IndentStyle::Space),
            _ => None,
        },
        indent_size: indent_size_value,
        tab_width: tab_width.or(numeric_indent),
        end_of_line: match get("end_of_line").map(String::as_str) {
            Some("lf") => Some(EndOfLine::Lf),
            Some("crlf") => Some(EndOfLine::Crlf),
            Some("cr") => Some(EndOfLine::Cr),
            _ => None,
        },
        insert_final_newline: boolean(get("insert_final_newline")),
        trim_trailing_whitespace: boolean(get("trim_trailing_whitespace")),
    }
}

fn boolean(value: Option<&String>) -> Option<bool> {
    match value.map(String::as_str) {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    }
}

/// The rules that apply to a project file, from the `.editorconfig` files between it and the project root.
/// A file that is not in the project, or is missing and outside it, gets no rules.
pub fn editor_config(folder: &str, path: &str) -> EditorConfigRules {
    let full = match resolve_project_file(folder, path) {
        Ok(target) => target.full,
        Err(error) => match error.missing {
            Some(missing) => missing.real_root.join(&missing.rel),
            None => return EditorConfigRules::default(),
        },
    };
    let Some(root) = real_path(Path::new(folder)) else {
        return EditorConfigRules::default();
    };
    if !contains_project_path(&root, &full) {
        return EditorConfigRules::default();
    }
    let files = config_files(&root, &full);
    rules_from(&merged_props(&files, &full))
}

fn trim_trailing(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        if chars[at] != ' ' && chars[at] != '\t' {
            out.push(chars[at]);
            at += 1;
            continue;
        }
        let start = at;
        while at < chars.len() && (chars[at] == ' ' || chars[at] == '\t') {
            at += 1;
        }
        let ends_line = at == chars.len() || chars[at] == '\r' || chars[at] == '\n';
        if !ends_line {
            out.extend(&chars[start..at]);
        }
    }
    out
}

fn line_breaks(text: &str) -> Vec<&str> {
    let mut breaks = Vec::new();
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\r' if bytes.get(at + 1) == Some(&b'\n') => {
                breaks.push("\r\n");
                at += 2;
            }
            b'\r' => {
                breaks.push("\r");
                at += 1;
            }
            b'\n' => {
                breaks.push("\n");
                at += 1;
            }
            _ => at += 1,
        }
    }
    breaks
}

fn replace_breaks(text: &str, ending: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str(ending);
            }
            '\n' => out.push_str(ending),
            other => out.push(other),
        }
    }
    out
}

/// The text to write for a save: line endings, trailing whitespace and the final newline follow the file's rules;
/// without rules, the file keeps its own uniform line ending.
pub fn save_with_rules(text: &str, original: &str, rules: &EditorConfigRules) -> String {
    if text == original {
        return text.to_string();
    }
    let breaks = line_breaks(original);
    let uniform = !breaks.is_empty() && breaks.iter().all(|ending| *ending == breaks[0]);
    let ending: Option<&str> = match rules.end_of_line {
        Some(EndOfLine::Lf) => Some("\n"),
        Some(EndOfLine::Crlf) => Some("\r\n"),
        Some(EndOfLine::Cr) => Some("\r"),
        None if uniform => Some(breaks[0]),
        None => None,
    };
    let normalized = match ending {
        Some(ending) => replace_breaks(text, ending),
        None => text.to_string(),
    };
    let trimmed = if rules.trim_trailing_whitespace == Some(true) {
        trim_trailing(&normalized)
    } else {
        normalized
    };
    if rules.insert_final_newline == Some(false) {
        return trimmed.trim_end_matches(['\r', '\n']).to_string();
    }
    if rules.insert_final_newline == Some(true)
        && !trimmed.is_empty()
        && !trimmed.ends_with(['\r', '\n'])
    {
        let fallback = breaks.last().copied().unwrap_or("\n");
        return format!("{trimmed}{}", ending.unwrap_or(fallback));
    }
    trimmed
}
