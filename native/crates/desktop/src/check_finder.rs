//! The build, test and lint commands a project offers to check the work with. Only the project's top folder is
//! read, and nothing is run.

use dawsha_services::run_commands::RunCommand;
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const READ_MAX: u64 = 262_144;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    Build,
    Tests,
    Lint,
}

impl CheckKind {
    pub fn label(self) -> &'static str {
        match self {
            CheckKind::Build => "Build",
            CheckKind::Tests => "Tests",
            CheckKind::Lint => "Lint",
        }
    }

    /// The kind a command line reads as, for the result of a run.
    pub fn of(display: &str) -> Option<Self> {
        let words = display.to_lowercase();
        let has = |found: &[&str]| found.iter().any(|word| words.contains(word));
        if has(&["lint", "clippy", "vet", "ruff", "flake8", "format"]) {
            Some(CheckKind::Lint)
        } else if has(&["test"]) {
            Some(CheckKind::Tests)
        } else if has(&["build"]) {
            Some(CheckKind::Build)
        } else {
            None
        }
    }
}

/// A command found in the project. Its id is that of a detected command when one runs the same thing.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub kind: CheckKind,
    pub command: RunCommand,
}

fn read(folder: &Path, name: &str) -> Option<String> {
    let path = folder.join(name);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > READ_MAX {
        return None;
    }
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(READ_MAX)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

fn offered(kind: CheckKind, words: &[&str], known: &[RunCommand]) -> Found {
    let (executable, rest) = words.split_first().unwrap_or((&"", &[]));
    let args: Vec<String> = rest.iter().map(|word| word.to_string()).collect();
    let display = words.join(" ");
    let runs_same = |command: &&RunCommand| {
        let same_args = command.args.as_ref() == Some(&args);
        // "npm test" is "npm run test".
        let script = command.args.as_ref().is_some_and(|theirs| {
            args.len() == 1
                && theirs.len() == 2
                && theirs[0] == "run"
                && theirs[1] == args[0]
                && args[0] == "test"
        });
        command.cwd == "."
            && command.executable.as_deref() == Some(*executable)
            && (same_args || script)
    };
    let id = known.iter().find(runs_same).map_or_else(
        || format!("check:{}", display.replace(' ', ":")),
        |command| command.id.clone(),
    );
    Found {
        kind,
        command: RunCommand {
            framework: None,
            id,
            name: kind.label().to_string(),
            cwd: ".".to_string(),
            source: "Found in the project".to_string(),
            display,
            executable: Some(executable.to_string()),
            args: Some(args),
            shell_command: None,
        },
    }
}

fn package(folder: &Path, known: &[RunCommand], found: &mut Vec<Found>) {
    let Some(text) = read(folder, "package.json") else {
        return;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    let manager = [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
    ]
    .iter()
    .find(|(file, _)| folder.join(file).is_file())
    .map_or("npm", |(_, manager)| *manager);
    let has = |script: &str| {
        value["scripts"][script]
            .as_str()
            // What `npm init` writes is no test.
            .is_some_and(|text| !text.contains("no test specified"))
    };
    if has("build") {
        found.push(offered(CheckKind::Build, &[manager, "run", "build"], known));
    }
    if has("test") {
        // `bun test` is Bun's own runner, not the script.
        let words: &[&str] = if manager == "bun" {
            &["bun", "run", "test"]
        } else {
            &[manager, "test"]
        };
        found.push(offered(CheckKind::Tests, words, known));
    }
    if has("lint") {
        found.push(offered(CheckKind::Lint, &[manager, "run", "lint"], known));
    }
}

fn cargo(folder: &Path, known: &[RunCommand], found: &mut Vec<Found>) {
    if folder.join("Cargo.toml").is_file() {
        found.push(offered(CheckKind::Build, &["cargo", "build"], known));
        found.push(offered(CheckKind::Tests, &["cargo", "test"], known));
        found.push(offered(CheckKind::Lint, &["cargo", "clippy"], known));
    }
}

fn dotnet(folder: &Path, known: &[RunCommand], found: &mut Vec<Found>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut projects: Vec<String> = entries
        .take(2_000)
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            [".sln", ".slnx", ".csproj"]
                .iter()
                .any(|end| lower.ends_with(end))
        })
        .collect();
    // A solution comes before a lone project.
    projects.sort_by_key(|name| (name.to_ascii_lowercase().ends_with(".csproj"), name.clone()));
    let Some(first) = projects.first() else {
        return;
    };
    let solution = !first.to_ascii_lowercase().ends_with(".csproj");
    let target: &[&str] = if solution || projects.len() > 1 {
        &[first]
    } else {
        &[]
    };
    let with = |verb: &'static str| [&["dotnet", verb], target].concat();
    found.push(offered(CheckKind::Build, &with("build"), known));
    found.push(offered(CheckKind::Tests, &with("test"), known));
    let lint = [&["dotnet", "format"], target, &["--verify-no-changes"]].concat();
    found.push(offered(CheckKind::Lint, &lint, known));
}

fn python(folder: &Path, known: &[RunCommand], found: &mut Vec<Found>) {
    let project = read(folder, "pyproject.toml");
    let requirements = read(folder, "requirements.txt");
    if project.is_none() && requirements.is_none() && !folder.join("setup.py").is_file() {
        return;
    }
    let mentions = |word: &str| {
        [&project, &requirements]
            .iter()
            .any(|text| text.as_deref().is_some_and(|text| text.contains(word)))
    };
    if mentions("pytest") || folder.join("pytest.ini").is_file() || folder.join("tests").is_dir() {
        found.push(offered(
            CheckKind::Tests,
            &["python", "-m", "pytest"],
            known,
        ));
    }
    if mentions("ruff") || folder.join("ruff.toml").is_file() {
        found.push(offered(CheckKind::Lint, &["ruff", "check", "."], known));
    } else if folder.join(".flake8").is_file() {
        found.push(offered(CheckKind::Lint, &["python", "-m", "flake8"], known));
    }
}

fn go(folder: &Path, known: &[RunCommand], found: &mut Vec<Found>) {
    if folder.join("go.mod").is_file() {
        found.push(offered(CheckKind::Build, &["go", "build", "./..."], known));
        found.push(offered(CheckKind::Tests, &["go", "test", "./..."], known));
        found.push(offered(CheckKind::Lint, &["go", "vet", "./..."], known));
    }
}

/// The checks of the project in `folder`, builds first, then tests, then lint. `known` are the run commands already
/// detected there.
pub fn find_checks(folder: &Path, known: &[RunCommand]) -> Vec<Found> {
    let mut found = Vec::new();
    package(folder, known, &mut found);
    cargo(folder, known, &mut found);
    dotnet(folder, known, &mut found);
    python(folder, known, &mut found);
    go(folder, known, &mut found);
    found.sort_by_key(|check| check.kind as u8);
    found
}
