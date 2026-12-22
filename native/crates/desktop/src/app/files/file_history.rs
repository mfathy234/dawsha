//! Reads the latest commits for an active project file, keeping the path inside its checkout.

use std::path::{Path, PathBuf};

use crate::files_ui::FileCommit;

/// Reads up to twenty commits for a relative file path in a project.
pub fn read(folder: &str, relative: &str) -> Result<Vec<FileCommit>, String> {
    if !dawsha_services::run_commands::safe_run_relative_path(relative) {
        return Err("That file path is not valid.".to_string());
    }
    let root = std::fs::canonicalize(folder)
        .map_err(|_| "Could not open this project folder.".to_string())?;
    let target = std::fs::canonicalize(root.join(relative))
        .map_err(|_| "That file is no longer available.".to_string())?;
    if !target.starts_with(&root) || !target.is_file() {
        return Err("That file is outside this project.".to_string());
    }
    let repo = dawsha_git::run_git(
        &root,
        &["rev-parse", "--show-toplevel"],
        dawsha_git::QUICK_TIMEOUT,
    );
    let Ok(repo) = repo else {
        return Ok(Vec::new());
    };
    let repo_path = PathBuf::from(String::from_utf8_lossy(&repo.stdout).trim());
    let repo_path = std::fs::canonicalize(repo_path)
        .map_err(|_| "Could not open the Git project folder.".to_string())?;
    let project_relative = target
        .strip_prefix(&repo_path)
        .map_err(|_| "That file is outside the Git project.".to_string())?;
    let project_relative = path_text(project_relative);
    let format = "--format=%H%x1f%h%x1f%an%x1f%at%x1f%s%x1e";
    let output = dawsha_git::run_git(
        &repo_path,
        &["log", "-n", "20", format, "--", &project_relative],
        dawsha_git::QUICK_TIMEOUT,
    )
    .map_err(|error| format!("Could not read file history: {error}"))?;
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn parse(output: &str) -> Result<Vec<FileCommit>, String> {
    output
        .split('\u{1e}')
        .filter(|record| !record.trim().is_empty())
        .map(|record| {
            let mut fields = record.trim().splitn(5, '\u{1f}');
            let hash = field(&mut fields, "commit hash")?;
            let short = field(&mut fields, "short hash")?;
            let author = field(&mut fields, "author")?;
            let at = field(&mut fields, "commit time")?
                .parse::<i64>()
                .map_err(|_| "Git returned an invalid commit time.".to_string())?
                .saturating_mul(1000);
            let subject = field(&mut fields, "subject")?;
            Ok(FileCommit {
                hash,
                short,
                author,
                at,
                subject,
            })
        })
        .collect()
}

fn field<'a>(fields: &mut impl Iterator<Item = &'a str>, name: &str) -> Result<String, String> {
    fields
        .next()
        .map(str::to_string)
        .ok_or_else(|| format!("Git returned a commit without its {name}."))
}
