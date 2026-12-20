//! Finds the package projects in a checkout by walking its folders, skipping links and build folders (main/depsRunner.ts detectProjectsIn).

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

use crate::deps_outdated::{detect_projects, is_project_file, is_skipped_dir, DepsProject};

const MAX_DEPTH: usize = 3;
const MAX_DIRS: usize = 400;

/// The package projects under `root`, with paths relative to it. The walk stops at three levels and 400 folders.
pub fn detect_projects_in(root: &Path) -> Vec<DepsProject> {
    let mut files: Vec<String> = Vec::new();
    let mut queue: VecDeque<(PathBuf, String, usize)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), String::new(), 0));
    let mut visited = 0;
    while let Some((dir, rel, depth)) = queue.pop_front() {
        if visited >= MAX_DIRS {
            break;
        }
        visited += 1;
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if kind.is_dir() {
                if depth < MAX_DEPTH && !is_skipped_dir(&name) {
                    queue.push_back((entry.path(), path, depth + 1));
                }
            } else if kind.is_file() {
                files.push(path);
            }
        }
    }
    let kept: Vec<String> = files
        .into_iter()
        .filter(|path| is_project_file(path))
        .collect();
    detect_projects(&kept)
}
