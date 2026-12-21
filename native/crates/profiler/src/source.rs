//! Finds the C# file and line of a profiled method by name. Looks only inside the project folder and gives up quietly.

use crate::model::SourceSpot;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

const SKIP: [&str; 8] = [
    "bin",
    "obj",
    "node_modules",
    ".git",
    ".vs",
    "packages",
    "dist",
    "out",
];
const MAX_FILES: usize = 4000;
const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// The type and method a frame names, as the identifiers to look for in source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTarget {
    pub type_name: String,
    pub method: String,
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    }
}

/// `Module!Ns.Class.Method(args)` becomes the class and method to look for, or `None` for frames that are not managed methods.
pub fn frame_target(frame: &str) -> Option<FrameTarget> {
    let without_module = match frame.find('!') {
        Some(at) if at > 0 && !frame[..at].chars().any(char::is_whitespace) => &frame[at + 1..],
        _ => frame,
    };
    let no_arguments = match without_module.find('(') {
        Some(at) => &without_module[..at],
        None => without_module,
    };
    let no_brackets = Regex::new(r"\[.*?\]")
        .ok()?
        .replace_all(no_arguments, "")
        .trim()
        .to_owned();
    let parts: Vec<&str> = no_brackets
        .split('.')
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    let method = cut_generic(parts[parts.len() - 1]);
    let type_part = parts[parts.len() - 2];
    let type_part = match type_part.rfind('`') {
        Some(at)
            if type_part[at + 1..].chars().all(|c| c.is_ascii_digit())
                && at + 1 < type_part.len() =>
        {
            &type_part[..at]
        }
        _ => type_part,
    };
    let type_name = cut_generic(type_part);
    if is_identifier(&method) && is_identifier(&type_name) {
        Some(FrameTarget { type_name, method })
    } else {
        None
    }
}

fn cut_generic(text: &str) -> String {
    match text.find('<') {
        Some(at) => text[..at].to_owned(),
        None => text.to_owned(),
    }
}

/// Every `.cs` file under the folder, skipping build and package folders, up to a cap.
fn collect_files(root: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if found.len() >= MAX_FILES {
            return;
        }
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !SKIP.contains(&entry.file_name().to_string_lossy().as_ref()) {
                collect_files(&path, found);
            }
        } else if path.extension().is_some_and(|ext| ext == "cs") {
            found.push(path);
        }
    }
}

/// The source location of a frame's method, or `None` when the folder has no such method.
pub fn resolve_source(folder: &Path, frame: &str) -> Option<SourceSpot> {
    let target = frame_target(frame)?;
    let type_pattern = Regex::new(&format!(
        r"\b(?:class|record|struct|interface)\s+{}\b",
        target.type_name
    ))
    .ok()?;
    let method_pattern = Regex::new(&format!(r"\b{}\s*(?:<[^>]*>)?\s*\(", target.method)).ok()?;
    let comment = Regex::new(r"^\s*(//|\*)").ok()?;
    let mut files = Vec::new();
    collect_files(folder, &mut files);
    for file in files {
        let Ok(meta) = fs::metadata(&file) else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        if !type_pattern.is_match(&text) {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        let type_line = lines
            .iter()
            .position(|line| type_pattern.is_match(line))
            .unwrap_or(0);
        let path = relative(folder, &file);
        for (index, line) in lines.iter().enumerate().skip(type_line) {
            if method_pattern.is_match(line) && !comment.is_match(line) {
                return Some(SourceSpot {
                    path,
                    line: u32::try_from(index + 1).unwrap_or(u32::MAX),
                });
            }
        }
        return Some(SourceSpot {
            path,
            line: u32::try_from(type_line + 1).unwrap_or(u32::MAX),
        });
    }
    None
}

fn relative(folder: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(folder).unwrap_or(file);
    rel.to_string_lossy().replace('\\', "/")
}
