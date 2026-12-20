//! Finds the commands a checkout can run from its package.json and .NET project files without evaluating any of them (main/runCommands/discovery.ts).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::error::{ServiceError, ServiceResult};
use crate::run_commands::{RunCommand, RunManager};
use crate::run_manager::ManagerEvidence;
use crate::run_paths::{plain_path, run_path};

pub(crate) const SKIP: [&str; 14] = [
    ".git",
    "node_modules",
    "bin",
    "obj",
    "dist",
    "build",
    "out",
    "coverage",
    ".next",
    ".nuxt",
    ".cache",
    "vendor",
    ".vs",
    ".idea",
];
const MAX_CONFIG_BYTES: usize = 262_144;
const MAX_CONFIG_BYTES_U64: u64 = 262_144;
const MAX_TOTAL_BYTES: usize = 4_000_000;
const MAX_COMMANDS: usize = 150;
const MAX_WARNINGS: usize = 60;
const MAX_FILES_CAP: usize = 3000;
const MAX_DEPTH_CAP: usize = 8;
const MAX_MS_CAP: u64 = 3000;
const LIMIT_WARNING: &str =
    "Discovery limit reached. Choose solution/project to scan a specific configuration.";

/// Limits and the optional explicit configuration a discovery run was asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscoveryOptions {
    pub config: Option<String>,
    pub manager: Option<RunManager>,
    pub max_depth: Option<usize>,
    pub max_files: Option<usize>,
    pub max_ms: Option<u64>,
}

/// What discovery found, the warnings to show, and whether a limit cut the search short.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetectedRuns {
    pub commands: Vec<RunCommand>,
    pub warnings: Vec<String>,
    pub limited: bool,
}

/// Working state of one discovery pass. Reads never leave the checkout.
pub(crate) struct Discovery {
    pub(crate) root: PathBuf,
    pub(crate) options: DiscoveryOptions,
    deadline: Instant,
    pub(crate) max_files: usize,
    pub(crate) max_depth: usize,
    pub(crate) commands: Vec<RunCommand>,
    pub(crate) warnings: Vec<String>,
    pub(crate) limited: bool,
    seen: usize,
    bytes: usize,
    files: Vec<PathBuf>,
    pub(crate) packages: HashMap<PathBuf, Result<Option<Map<String, Value>>, ServiceError>>,
    pub(crate) managers: HashMap<PathBuf, ManagerEvidence>,
}

/// Replaces Windows separators so paths read the same on every platform.
pub(crate) fn slash(value: &str) -> String {
    value.replace('\\', "/")
}

/// True for the configuration files discovery reads: package.json, .csproj, .sln and .slnx.
pub(crate) fn is_config_name(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.ends_with(".csproj")
        || lower.ends_with(".sln")
        || lower.ends_with(".slnx")
        || lower == "package.json"
        || lower.ends_with("/package.json")
}

/// Discovers the runnable commands in `requested_root`, optionally only from one configuration file.
pub fn discover_run_commands(
    requested_root: &Path,
    options: &DiscoveryOptions,
) -> ServiceResult<DetectedRuns> {
    let root = plain_path(fs::canonicalize(requested_root)?);
    let mut discovery = Discovery::new(root.clone(), options.clone());
    if let Some(config) = options.config.clone() {
        let file = run_path(&root, &config, false)?;
        if !is_config_name(&slash(&file.to_string_lossy())) {
            return Err(ServiceError::new(
                "Choose a package.json, .csproj, .sln, or .slnx file.",
            ));
        }
        discovery.files.push(file);
    } else {
        discovery.scan(&root, 0);
    }
    discovery
        .files
        .sort_by_key(|file| file.to_string_lossy().into_owned());
    discovery.process_all();
    Ok(discovery.finish())
}

impl Discovery {
    fn new(root: PathBuf, options: DiscoveryOptions) -> Self {
        let budget = Duration::from_millis(options.max_ms.unwrap_or(2000).min(MAX_MS_CAP));
        Self {
            root,
            deadline: Instant::now() + budget,
            max_files: options.max_files.unwrap_or(2000).min(MAX_FILES_CAP),
            max_depth: options.max_depth.unwrap_or(4).min(MAX_DEPTH_CAP),
            options,
            commands: Vec::new(),
            warnings: Vec::new(),
            limited: false,
            seen: 0,
            bytes: 0,
            files: Vec::new(),
            packages: HashMap::new(),
            managers: HashMap::new(),
        }
    }

    fn finish(mut self) -> DetectedRuns {
        if self.limited {
            self.warn(LIMIT_WARNING.to_string());
        }
        DetectedRuns {
            commands: self.commands,
            warnings: self.warnings,
            limited: self.limited,
        }
    }

    pub(crate) fn expired(&self) -> bool {
        Instant::now() > self.deadline
    }

    pub(crate) fn warn(&mut self, message: String) {
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(message);
        }
    }

    /// The checkout-relative, slash-separated form of a path under the root; `.` for the root itself.
    pub(crate) fn relative_text(&self, path: &Path) -> String {
        match path.strip_prefix(&self.root) {
            Ok(rest) => {
                let text = slash(&rest.to_string_lossy());
                if text.is_empty() {
                    ".".to_string()
                } else {
                    text
                }
            }
            Err(_) => slash(&path.to_string_lossy()),
        }
    }

    /// Reads a configuration file after validating it stays in the checkout and is under the size limit.
    pub(crate) fn read(&mut self, file: &Path) -> ServiceResult<String> {
        if self.expired() || self.bytes >= MAX_TOTAL_BYTES {
            self.limited = true;
            return Err(ServiceError::new("Discovery limit reached"));
        }
        let relative = self.relative_text(file);
        let validated = run_path(&self.root, &relative, false)?;
        let mut handle = File::open(&validated)?;
        let metadata = handle.metadata()?;
        if metadata.len() > MAX_CONFIG_BYTES_U64 || !metadata.is_file() {
            return Err(ServiceError::new("Configuration exceeds the size limit"));
        }
        let mut buffer = Vec::new();
        handle
            .by_ref()
            .take(MAX_CONFIG_BYTES_U64 + 1)
            .read_to_end(&mut buffer)?;
        self.bytes += buffer.len();
        if buffer.len() > MAX_CONFIG_BYTES {
            return Err(ServiceError::new("Configuration exceeds the size limit"));
        }
        Ok(String::from_utf8_lossy(&buffer).into_owned())
    }

    /// The parsed package.json, cached per file. `None` when the file does not exist.
    pub(crate) fn read_package(
        &mut self,
        file: &Path,
    ) -> ServiceResult<Option<Map<String, Value>>> {
        if let Some(cached) = self.packages.get(file) {
            return cached.clone();
        }
        let reading = self.parse_package(file);
        self.packages.insert(file.to_path_buf(), reading.clone());
        reading
    }

    fn parse_package(&mut self, file: &Path) -> ServiceResult<Option<Map<String, Value>>> {
        let text = match self.read(file) {
            Ok(text) => text,
            Err(error) if error.is_missing() => return Ok(None),
            Err(error) => return Err(error),
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => Ok(Some(map)),
            Ok(_) => Err(ServiceError::new("Invalid package configuration")),
            Err(error) => Err(ServiceError::new(error.to_string())),
        }
    }

    fn scan(&mut self, folder: &Path, depth: usize) {
        if self.expired() || self.seen >= self.max_files {
            self.limited = true;
            return;
        }
        if self.scan_entries(folder, depth).is_err() {
            let shown = self.relative_text(folder);
            self.warn(format!(
                "Could not scan {shown}. Choose a configuration explicitly."
            ));
        }
    }

    fn scan_entries(&mut self, folder: &Path, depth: usize) -> ServiceResult<()> {
        let rel = self.relative_text(folder);
        let safe = run_path(&self.root, &rel, true)?;
        for entry in fs::read_dir(&safe)? {
            let entry = entry?;
            self.seen += 1;
            if self.seen > self.max_files || self.expired() {
                self.limited = true;
                break;
            }
            let file_type = entry.file_type()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir()
                && !SKIP.contains(&name.to_ascii_lowercase().as_str())
                && !name.starts_with('.')
            {
                if depth >= self.max_depth {
                    self.limited = true;
                } else {
                    self.scan(&folder.join(&name), depth + 1);
                }
            } else if file_type.is_file() && is_config_name(&name) {
                self.files.push(folder.join(&name));
            }
        }
        Ok(())
    }

    /// Adds one command. Its id is a hash of what it runs, so the same configuration gives the same id.
    pub(crate) fn add(
        &mut self,
        source: &str,
        cwd: &str,
        name: String,
        executable: &str,
        args: Vec<String>,
        framework: Option<&str>,
    ) {
        if self.commands.len() >= MAX_COMMANDS {
            self.limited = true;
            return;
        }
        let key = json!([source, executable, args]).to_string();
        let digest = format!("{:x}", Sha256::digest(key.as_bytes()));
        let id = format!("detected:{}", &digest[..32]);
        let mut display_parts = vec![executable.to_string()];
        display_parts.extend(args.iter().map(|arg| {
            if arg.chars().any(char::is_whitespace) {
                json!(arg).to_string()
            } else {
                arg.clone()
            }
        }));
        self.commands.push(RunCommand {
            framework: framework.map(str::to_string),
            id,
            name,
            cwd: cwd.to_string(),
            source: source.to_string(),
            display: display_parts.join(" "),
            executable: Some(executable.to_string()),
            args: Some(args),
            shell_command: None,
        });
    }

    fn process_all(&mut self) {
        for file in self.files.clone() {
            if self.expired() {
                self.limited = true;
                break;
            }
            let source = self.relative_text(&file);
            let outcome = self.process_file(&file, &source);
            if outcome.is_err() {
                self.warn(format!(
                    "{source}: could not read configuration; edit or choose another file."
                ));
            }
        }
    }

    fn process_file(&mut self, file: &Path, source: &str) -> ServiceResult<()> {
        let name = file.to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".sln") || name.ends_with(".slnx") {
            self.read(file)?;
            self.add(
                source,
                ".",
                format!("Build {source}"),
                "dotnet",
                vec!["build".into(), source.into()],
                None,
            );
            self.add(
                source,
                ".",
                format!("Test {source}"),
                "dotnet",
                vec!["test".into(), source.into()],
                None,
            );
            return Ok(());
        }
        if name.ends_with(".csproj") {
            return self.process_project(file, source);
        }
        self.process_package(file, source)
    }

    fn process_package(&mut self, file: &Path, source: &str) -> ServiceResult<()> {
        let Some(pkg) = self.read_package(file)? else {
            return Ok(());
        };
        let folder = file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.clone());
        let cwd = self.relative_text(&folder);
        let Some(manager) = self.package_manager(&folder, source) else {
            return Ok(());
        };
        let scripts = pkg
            .get("scripts")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for script in ["dev", "start", "serve", "preview", "build", "test"] {
            if let Some(Value::String(value)) = scripts.get(script) {
                let framework = if crate::run_manifest::is_angular_serve(value) {
                    Some("Angular")
                } else {
                    None
                };
                self.add(
                    source,
                    &cwd,
                    format!("{script} · {source}"),
                    manager.as_str(),
                    vec!["run".into(), script.into()],
                    framework,
                );
            }
        }
        Ok(())
    }
}
