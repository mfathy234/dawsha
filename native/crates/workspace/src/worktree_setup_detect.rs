//! Suggests the dependency-install commands for a new worktree from the manifests and lockfiles of the project.

use std::collections::BTreeMap;

/// A manifest or lockfile the scan found, with its content when the command detection reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupFile {
    /// Repository-relative, slash-separated.
    pub path: String,
    pub content: Option<String>,
}

/// One suggested command, labelled with the stack it installs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedCommand {
    pub label: String,
    pub command: String,
}

const UNSAFE_DIRECTORY_CHARS: &[char] = &[
    '\r', '\n', '"', '`', '$', '&', '|', '<', '>', '%', '!', '^', '(', ')',
];

fn is_solution_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".sln") || lower.ends_with(".slnx")
}

fn is_project_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["csproj", "fsproj", "vsproj"].iter().any(|kind| {
        lower
            .strip_suffix(kind)
            .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// `yarnPath:` followed later on the same line by `yarn-2` to `yarn-9`: a Yarn 2+ release checked in to the repository.
fn uses_modern_yarn_path(text: &str) -> bool {
    text.lines().any(|line| {
        line.find("yarnPath:").is_some_and(|at| {
            line[at..].match_indices("yarn-").any(|(index, _)| {
                line[at + index + "yarn-".len()..]
                    .chars()
                    .next()
                    .is_some_and(|digit| ('2'..='9').contains(&digit))
            })
        })
    })
}

/// `sdk:` followed by whitespace and `flutter`, as a Flutter pubspec declares it.
fn declares_flutter_sdk(text: &str) -> bool {
    text.match_indices("sdk:").any(|(index, _)| {
        text[index + "sdk:".len()..]
            .trim_start()
            .starts_with("flutter")
    })
}

/// The yarn major version from `packageManager: yarn@<n>`, defaulting to 1 when the manifest says nothing usable.
fn yarn_major(package_json: &str) -> u64 {
    let parsed: serde_json::Value =
        serde_json::from_str(package_json).unwrap_or(serde_json::Value::Null);
    parsed
        .get("packageManager")
        .and_then(serde_json::Value::as_str)
        .and_then(|manager| manager.strip_prefix("yarn@"))
        .and_then(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u64>().ok()
        })
        .unwrap_or(1)
}

/// One directory's manifests, by file name, with their content (empty when not read).
type Entries = BTreeMap<String, String>;

fn group_by_directory(files: &[SetupFile]) -> BTreeMap<String, Entries> {
    let mut by_directory: BTreeMap<String, Entries> = BTreeMap::new();
    for file in files {
        let (directory, name) = match file.path.rfind('/') {
            Some(slash) => (&file.path[..slash], &file.path[slash + 1..]),
            None => ("", file.path.as_str()),
        };
        if directory.contains(UNSAFE_DIRECTORY_CHARS)
            || directory.split('/').any(|part| part == "..")
        {
            continue;
        }
        by_directory
            .entry(directory.to_string())
            .or_default()
            .insert(name.to_string(), file.content.clone().unwrap_or_default());
    }
    by_directory
}

fn command_in(directory: &str, label: &str, command: &str) -> DetectedCommand {
    if directory.is_empty() {
        DetectedCommand {
            label: label.to_string(),
            command: command.to_string(),
        }
    } else {
        DetectedCommand {
            label: format!("{label} ({directory})"),
            command: format!("cd \"{directory}\" && {command}"),
        }
    }
}

fn node_command(directory: &str, entries: &Entries) -> Option<DetectedCommand> {
    let has = |name: &str| entries.contains_key(name);
    if has("package-lock.json") || has("npm-shrinkwrap.json") {
        return Some(command_in(directory, "npm", "npm ci"));
    }
    if has("pnpm-lock.yaml") {
        return Some(command_in(
            directory,
            "pnpm",
            "pnpm install --frozen-lockfile",
        ));
    }
    if has("yarn.lock") {
        let mut version = yarn_major(entries.get("package.json").map_or("{}", String::as_str));
        if uses_modern_yarn_path(entries.get(".yarnrc.yml").map_or("", String::as_str)) {
            version = 2;
        }
        let command = if version >= 2 {
            "yarn install --immutable"
        } else {
            "yarn install --frozen-lockfile"
        };
        return Some(command_in(directory, "Yarn", command));
    }
    if has("bun.lockb") || has("bun.lock") {
        return Some(command_in(directory, "Bun", "bun install"));
    }
    has("package.json").then(|| command_in(directory, "npm", "npm install"))
}

fn python_command(directory: &str, paths: &[String]) -> DetectedCommand {
    let prefix = if directory.is_empty() {
        String::new()
    } else {
        format!("{directory}/")
    };
    let environment = [
        ".venv/Scripts/python.exe",
        "venv/Scripts/python.exe",
        ".venv/bin/python",
        "venv/bin/python",
    ]
    .into_iter()
    .find(|candidate| {
        paths
            .iter()
            .any(|path| *path == format!("{prefix}{candidate}"))
    });
    match environment {
        Some(path) => {
            let windows = path.contains("/Scripts/");
            let interpreter = if windows {
                path.replace('/', "\\")
            } else {
                format!("./{path}")
            };
            let creator = if windows { "python" } else { "python3" };
            let folder = path.split('/').next().unwrap_or(path);
            command_in(
                directory,
                "pip (new virtual environment)",
                &format!("{creator} -m venv {folder} && {interpreter} -m pip install -r requirements.txt"),
            )
        }
        None => command_in(directory, "pip", "pip install -r requirements.txt"),
    }
}

fn stack_commands(directory: &str, entries: &Entries, paths: &[String]) -> Vec<DetectedCommand> {
    let has = |name: &str| entries.contains_key(name);
    let mut commands = Vec::new();
    if has("uv.lock") {
        commands.push(command_in(directory, "uv", "uv sync"));
    } else if has("poetry.lock") {
        commands.push(command_in(directory, "Poetry", "poetry install"));
    } else if has("Pipfile.lock") {
        commands.push(command_in(directory, "Pipenv", "pipenv install --deploy"));
    } else if has("requirements.txt") {
        commands.push(python_command(directory, paths));
    }
    if has("Cargo.lock") {
        commands.push(command_in(directory, "Cargo", "cargo fetch"));
    }
    if has("go.sum") {
        commands.push(command_in(directory, "Go", "go mod download"));
    }
    if has("Gemfile.lock") {
        commands.push(command_in(directory, "Ruby", "bundle install"));
    }
    if has("composer.lock") {
        commands.push(command_in(directory, "PHP", "composer install"));
    }
    if has("pubspec.lock") {
        let flutter = declares_flutter_sdk(entries.get("pubspec.yaml").map_or("", String::as_str));
        commands.push(if flutter {
            command_in(directory, "Flutter", "flutter pub get")
        } else {
            command_in(directory, "Dart", "dart pub get")
        });
    }
    if has("gradlew") {
        commands.push(command_in(directory, "Gradle", "./gradlew --version"));
    }
    if has("pom.xml") {
        commands.push(command_in(
            directory,
            "Maven",
            "mvn -q dependency:go-offline",
        ));
    }
    commands
}

/// Every suggested command, one stack per directory, in directory order. Commands are editable suggestions; no repository text runs as is.
pub fn detect_setup_commands(files: &[SetupFile]) -> Vec<DetectedCommand> {
    let paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
    let by_directory = group_by_directory(files);
    let solutions: Vec<&str> = by_directory
        .iter()
        .filter(|(_, entries)| entries.keys().any(|name| is_solution_name(name)))
        .map(|(directory, _)| directory.as_str())
        .collect();
    let mut commands = Vec::new();
    for (directory, entries) in &by_directory {
        commands.extend(node_command(directory, entries));
        let has_solution = entries.keys().any(|name| is_solution_name(name));
        let has_project = entries.keys().any(|name| is_project_name(name));
        let under_solution = solutions
            .iter()
            .any(|parent| parent.is_empty() || directory.starts_with(&format!("{parent}/")));
        if has_solution || (has_project && !under_solution) {
            commands.push(command_in(directory, ".NET", "dotnet restore"));
        }
        commands.extend(stack_commands(directory, entries, &paths));
    }
    commands
}
