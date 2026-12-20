//! Inventory, search, resolve, export, and manage installed Dawsha agent skills.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Locations searched for user and project skills.
#[derive(Clone, Debug)]
pub struct SkillLocations {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub shared: PathBuf,
    pub projects: Vec<PathBuf>,
}
/// One discovered skill directory or installed agent file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillEntry {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub agent: String,
    pub scope: String,
    pub path: PathBuf,
    pub project: Option<PathBuf>,
    pub description: Option<String>,
    pub linked: bool,
    pub link_target: Option<PathBuf>,
}
/// One failed item in a bulk export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedExport {
    pub name: String,
    pub reason: String,
}
/// Result of exporting multiple items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkSkillExport {
    pub folder: PathBuf,
    pub exported: usize,
    pub skipped: Vec<SkippedExport>,
}
/// Search filters used by the skills window.
#[derive(Clone, Debug)]
pub struct SkillQuery {
    pub kind: String,
    pub agent: String,
    pub query: String,
}
/// State of an agent's Dawsha skill installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallState {
    Installed,
    Outdated,
    Missing,
}
/// Installation state for both supported agents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillStatus {
    pub claude: InstallState,
    pub codex: InstallState,
}
/// Outcome of an install or removal request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillChange {
    pub ok: bool,
    pub status: Option<SkillStatus>,
    pub error: Option<String>,
}
/// Agent home directories used to install Dawsha's skill.
#[derive(Clone, Debug)]
pub struct SkillHomes {
    pub claude: PathBuf,
    pub codex: PathBuf,
}

fn entries(path: &Path) -> Vec<std::fs::DirEntry> {
    std::fs::read_dir(path)
        .map(|r| r.filter_map(Result::ok).take(500).collect())
        .unwrap_or_default()
}
fn plugin_roots(
    home: &Path,
    agent: &str,
    kind: &str,
) -> Vec<(PathBuf, String, String, Option<PathBuf>, bool)> {
    let cache = home.join("plugins").join("cache");
    let max_depth = if kind == "agent" { 4 } else { 7 };
    let expected = if kind == "agent" { "agents" } else { "skills" };
    let mut pending = vec![(cache, 0usize)];
    let mut roots = Vec::new();
    let mut cursor = 0usize;
    let mut visited = 0usize;
    while cursor < pending.len() && visited < 2000 && roots.len() < 100 {
        let (path, depth) = pending[cursor].clone();
        cursor += 1;
        visited += 1;
        if depth > max_depth
            || !std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_dir())
        {
            continue;
        }
        if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(expected))
        {
            roots.push((path, agent.to_owned(), "user".into(), None, kind == "skill"));
            continue;
        }
        for child in entries(&path).into_iter().take(200) {
            pending.push((child.path(), depth + 1));
        }
    }
    roots
}

/// Computes Electron's 24-character SHA-256 inventory ID for a canonical path string.
pub fn skill_id_for_path(canonical_path: &str) -> String {
    let digest = Sha256::digest(canonical_path.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex.truncate(24);
    hex
}
fn description(path: &Path) -> Option<String> {
    let file = if path.is_dir() {
        path.join("SKILL.md")
    } else {
        path.to_path_buf()
    };
    let text = std::fs::read_to_string(file).ok()?;
    let text: String = text.chars().take(4096).collect();
    let lines: Vec<&str> = text.lines().collect();
    let front = if lines.first().copied() == Some("---") {
        lines
            .iter()
            .skip(1)
            .take_while(|l| **l != "---")
            .copied()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let mut value = front.iter().find_map(|line| {
        line.strip_prefix("description:")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    });
    if value.is_none() {
        value = lines
            .iter()
            .find(|line| {
                let l = line.trim();
                !l.is_empty() && !l.starts_with('#') && l != "---"
            })
            .map(|l| l.trim().to_owned());
    }
    value
        .map(|v| v.trim_matches(['\'', '"']).chars().take(240).collect())
        .filter(|v: &String| !v.is_empty())
}
/// Lists skills and installed agents in Electron-compatible root order.
pub fn list_skills(locations: &SkillLocations) -> Vec<SkillEntry> {
    let mut roots: Vec<(PathBuf, String, String, Option<PathBuf>, bool)> = vec![
        (
            locations.shared.join("skills"),
            "shared".into(),
            "user".into(),
            None,
            true,
        ),
        (
            locations.claude.join("skills"),
            "claude".into(),
            "user".into(),
            None,
            true,
        ),
        (
            locations.codex.join("skills"),
            "codex".into(),
            "user".into(),
            None,
            true,
        ),
    ];
    roots.extend(plugin_roots(&locations.claude, "claude", "skill"));
    roots.extend(plugin_roots(&locations.codex, "codex", "skill"));
    for project in locations.projects.iter().take(100) {
        for (f, a) in [
            (".agents", "shared"),
            (".claude", "claude"),
            (".codex", "codex"),
        ] {
            roots.push((
                project.join(f).join("skills"),
                a.into(),
                "project".into(),
                Some(project.clone()),
                true,
            ));
        }
    }
    for (home, agent) in [
        (&locations.shared, "shared"),
        (&locations.claude, "claude"),
        (&locations.codex, "codex"),
    ] {
        roots.push((
            home.join("agents"),
            agent.into(),
            "user".into(),
            None,
            false,
        ));
    }
    for project in locations.projects.iter().take(100) {
        for (f, a) in [
            (".agents", "shared"),
            (".claude", "claude"),
            (".codex", "codex"),
        ] {
            roots.push((
                project.join(f).join("agents"),
                a.into(),
                "project".into(),
                Some(project.clone()),
                false,
            ));
        }
    }
    roots.extend(plugin_roots(&locations.claude, "claude", "agent"));
    roots.extend(plugin_roots(&locations.codex, "codex", "agent"));
    let mut found = Vec::new();
    let mut seen = Vec::<PathBuf>::new();
    for (root, agent, scope, project, follow) in roots {
        for item in entries(&root) {
            let path = item.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let kind = if follow { "skill" } else { "agent" };
            let (target, linked) = if follow {
                if meta.file_type().is_symlink() && !follow {
                    continue;
                }
                if !meta.is_dir() && !meta.file_type().is_symlink() {
                    continue;
                }
                let Ok(t) = std::fs::canonicalize(&path) else {
                    continue;
                };
                if !t.join("SKILL.md").is_file() {
                    continue;
                }
                (t, meta.file_type().is_symlink())
            } else {
                if !meta.is_file() {
                    continue;
                }
                let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !["md", "toml"].iter().any(|e| ext.eq_ignore_ascii_case(e)) {
                    continue;
                }
                let Ok(t) = std::fs::canonicalize(&path) else {
                    continue;
                };
                (t, false)
            };
            if seen.iter().any(|p| p == &target) {
                continue;
            }
            seen.push(target.clone());
            let raw = item.file_name().to_string_lossy().to_string();
            let name = if kind == "agent" {
                raw.rsplit_once('.').map(|x| x.0).unwrap_or(&raw).to_owned()
            } else {
                raw
            };
            let canonical = target.to_string_lossy();
            let canonical = if cfg!(windows) {
                canonical.to_lowercase()
            } else {
                canonical.into_owned()
            };
            found.push(SkillEntry {
                id: skill_id_for_path(&canonical),
                name,
                kind: kind.into(),
                agent: agent.clone(),
                scope: scope.clone(),
                path,
                project: project.clone(),
                description: description(&target),
                linked,
                link_target: if linked { Some(target) } else { None },
            });
        }
    }
    found
}
/// Resolves an inventory ID, returning `None` when it is malformed or no longer present.
pub fn resolve_skill(locations: &SkillLocations, id: &str) -> Option<SkillEntry> {
    if id.len() != 24
        || !id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    list_skills(locations).into_iter().find(|e| e.id == id)
}
/// Filters by kind and agent; every whitespace-delimited term must match the searchable fields.
pub fn filter_skills(items: &[SkillEntry], query: &SkillQuery) -> Vec<SkillEntry> {
    let terms: Vec<String> = query
        .query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    items
        .iter()
        .filter(|e| {
            e.kind == query.kind && (query.agent == "all" || e.agent == query.agent) && {
                let hay = format!(
                    "{}\n{}\n{}\n{}\n{}",
                    e.name,
                    e.path.display(),
                    e.project
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                    e.agent,
                    e.scope
                )
                .to_lowercase();
                terms.iter().all(|t| hay.contains(t))
            }
        })
        .cloned()
        .collect()
}
/// Exports one inventory item into an existing folder without overwriting content.
pub fn export_skill(
    locations: &SkillLocations,
    id: &str,
    destination: &Path,
) -> Result<PathBuf, String> {
    let skill = resolve_skill(locations, id).ok_or("Skill is no longer available.")?;
    if !destination.is_dir() {
        return Err("Choose an existing destination folder.".into());
    }
    let src = std::fs::canonicalize(&skill.path).map_err(|_| "Skill is no longer available.")?;
    let dst =
        std::fs::canonicalize(destination).map_err(|_| "Choose an existing destination folder.")?;
    if dst.starts_with(&src) {
        return Err("Cannot export inside the skill folder.".into());
    }
    let name = skill.path.file_name().ok_or("Skill has no name.")?;
    let target = dst.join(name);
    if target.exists() {
        return Err("A folder with that skill name already exists.".into());
    }
    if skill.kind == "agent" {
        std::fs::copy(&skill.path, &target).map_err(|e| e.to_string())?;
    } else {
        check_skill_tree(&src, 0, &mut 0)?;
        copy_tree(&src, &target)?;
    }
    Ok(target)
}
fn check_skill_tree(src: &Path, depth: usize, count: &mut usize) -> Result<(), String> {
    if depth > 8 {
        return Err("Skill is too deeply nested.".into());
    }
    for item in std::fs::read_dir(src).map_err(|error| error.to_string())? {
        *count += 1;
        if *count > 2000 {
            return Err("Skill has too many files.".into());
        }
        let path = item.map_err(|error| error.to_string())?.path();
        let metadata = std::fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
        if metadata.file_type().is_symlink() || (!metadata.is_dir() && !metadata.is_file()) {
            return Err("Skill contains a link or unsupported file.".into());
        }
        if metadata.is_dir() {
            check_skill_tree(&path, depth + 1, count)?;
        }
    }
    Ok(())
}
fn copy_tree(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir(dst).map_err(|e| e.to_string())?;
    for item in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let p = item.map_err(|e| e.to_string())?.path();
        let m = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
        if m.file_type().is_symlink() {
            return Err("Skill contains a link or unsupported file.".into());
        }
        let out = dst.join(p.file_name().ok_or("Invalid skill file name.")?);
        if m.is_dir() {
            copy_tree(&p, &out)?
        } else if m.is_file() {
            std::fs::copy(p, out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
/// Exports a selection into `dawsha-export/<agent>/<skills|agents>` and records per-item failures.
pub fn export_skills(
    locations: &SkillLocations,
    ids: &[String],
    destination: &Path,
) -> Result<BulkSkillExport, String> {
    if ids.is_empty() {
        return Err("Nothing to export.".into());
    }
    if !destination.is_dir() {
        return Err("Choose an existing destination folder.".into());
    }
    let folder = destination.join("dawsha-export");
    let mut result = BulkSkillExport {
        folder: folder.clone(),
        exported: 0,
        skipped: Vec::new(),
    };
    let all = list_skills(locations);
    let mut unique = Vec::new();
    for id in ids {
        if !unique.contains(id) {
            unique.push(id.clone())
        }
    }
    for id in unique {
        if let Some(s) = all.iter().find(|s| s.id == *id) {
            let target = folder.join(&s.agent).join(if s.kind == "agent" {
                "agents"
            } else {
                "skills"
            });
            if std::fs::create_dir_all(&target).is_err() {
                result.skipped.push(SkippedExport {
                    name: s.name.clone(),
                    reason: "export destination contains a link or unsupported file".into(),
                });
                continue;
            }
            match export_skill(locations, &id, &target) {
                Ok(_) => result.exported += 1,
                Err(e) => result.skipped.push(SkippedExport {
                    name: s.name.clone(),
                    reason: e.trim_end_matches('.').to_lowercase(),
                }),
            }
        } else {
            result.skipped.push(SkippedExport {
                name: id.clone(),
                reason: "no longer available".into(),
            })
        }
    }
    Ok(result)
}
/// Returns the user-visible description parsed from a skill or agent file.
pub fn description_of(path: &Path) -> Option<String> {
    description(path)
}
const DAWSHA_SKILL: &str = include_str!("dawsha-skill.md");
/// Returns Dawsha skill state for both configured agent homes.
pub fn skill_status(homes: &SkillHomes) -> SkillStatus {
    fn state(home: &Path) -> InstallState {
        match std::fs::read_to_string(home.join("skills/dawsha/SKILL.md")) {
            Ok(s) if s == DAWSHA_SKILL => InstallState::Installed,
            Ok(_) => InstallState::Outdated,
            Err(_) => InstallState::Missing,
        }
    }
    SkillStatus {
        claude: state(&homes.claude),
        codex: state(&homes.codex),
    }
}
/// Installs Dawsha's skill atomically for selected agents (`claude`, `codex`), or both when empty.
pub fn install_skill(homes: &SkillHomes, agents: &[&str]) -> SkillChange {
    change(homes, agents, true)
}
/// Removes Dawsha's installed skill for selected agents (`claude`, `codex`), or both when empty.
pub fn remove_installed_skill(homes: &SkillHomes, agents: &[&str]) -> SkillChange {
    change(homes, agents, false)
}
fn change(h: &SkillHomes, agents: &[&str], install: bool) -> SkillChange {
    let wanted = if agents.is_empty() {
        vec!["claude", "codex"]
    } else {
        agents.to_vec()
    };
    for a in wanted {
        let home = match a {
            "claude" => &h.claude,
            "codex" => &h.codex,
            _ => continue,
        };
        let folder = home.join("skills/dawsha");
        let file = folder.join("SKILL.md");
        let result = if install {
            if folder.is_symlink() || file.is_symlink() {
                Err(format!(
                    "{} is a link; Dawsha will not write through it.",
                    folder.display()
                ))
            } else {
                std::fs::create_dir_all(&folder)
                    .and_then(|_| std::fs::write(&file, DAWSHA_SKILL))
                    .map_err(|e| e.to_string())
            }
        } else if folder.is_symlink() {
            Err(format!(
                "{} is a link; Dawsha will not remove through it.",
                folder.display()
            ))
        } else {
            if file.exists() {
                std::fs::remove_file(&file).map_err(|e| e.to_string())
            } else {
                Ok(())
            }
        };
        if let Err(e) = result {
            return SkillChange {
                ok: false,
                status: None,
                error: Some(e),
            };
        }
    }
    SkillChange {
        ok: true,
        status: Some(skill_status(h)),
        error: None,
    }
}
