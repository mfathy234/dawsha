//! Resolves a requested selection against the tests discovered for a folder. Only an id the discovery knows is trusted.

use crate::model::TestCase;
use crate::safety::{canonical_path, is_safe_test_file};
use std::collections::HashMap;
use std::path::{Component, Path};

/// A resolved selection: the discovered tests asked for and the whole files among them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub tests: Vec<TestCase>,
    pub whole_files: Vec<String>,
}

/// An id that is not an option and has no NUL byte.
pub fn is_safe_selection_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('-') && !id.contains('\0')
}

/// Whether a project-relative test file resolves to a real file inside the folder, following links.
pub fn inside_checkout(folder: &Path, file: &str) -> bool {
    if !is_safe_test_file(file) {
        return false;
    }
    let root = canonical_path(folder);
    let real = canonical_path(&root.join(file));
    let Ok(rel) = real.strip_prefix(&root) else {
        return false;
    };
    let mut parts = rel.components();
    match parts.next() {
        None => false,
        Some(Component::ParentDir) | Some(Component::RootDir) | Some(Component::Prefix(_)) => false,
        Some(_) => true,
    }
}

fn first_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// Resolves the ids against what discovery found. `discovered` is `None` when this folder was never discovered.
pub fn resolve_selection(
    folder: &Path,
    discovered: Option<&HashMap<String, TestCase>>,
    ids: &[String],
    whole_files: &[String],
) -> Result<Selection, String> {
    if ids.is_empty() {
        return Ok(Selection {
            tests: Vec::new(),
            whole_files: Vec::new(),
        });
    }
    let Some(known) = discovered else {
        return Err("Refresh the test list before running a selection of tests.".to_owned());
    };
    let mut tests = Vec::new();
    for id in ids {
        let test = known.get(id);
        match test {
            Some(test) if is_safe_selection_id(id) => {
                if let Some(file) = &test.file {
                    if !inside_checkout(folder, file) {
                        return Err(format!("The test file \"{file}\" is not inside this project."));
                    }
                }
                tests.push(test.clone());
            }
            _ => {
                return Err(format!(
                    "\"{}\" is not one of the tests found in this project. Refresh the test list and try again.",
                    first_chars(id, 80)
                ))
            }
        }
    }
    let files: Vec<&str> = tests
        .iter()
        .filter_map(|test| test.file.as_deref())
        .collect();
    let whole = whole_files
        .iter()
        .filter(|file| files.contains(&file.as_str()))
        .cloned()
        .collect();
    Ok(Selection {
        tests,
        whole_files: whole,
    })
}
