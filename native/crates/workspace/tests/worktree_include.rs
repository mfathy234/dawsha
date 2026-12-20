//! `.worktreeinclude` matching, local-file suggestions and setup-command detection.

mod common;

use dawsha_workspace::{
    detect_setup_commands, matches_worktree_include, parse_worktree_include, suggest_local_files,
    SetupFile,
};

fn rules(text: &str) -> Vec<String> {
    parse_worktree_include(text)
}

fn matched(paths: &[&str], text: &str) -> Vec<bool> {
    let compiled = rules(text);
    paths
        .iter()
        .map(|path| matches_worktree_include(path, &compiled))
        .collect()
}

#[test]
fn handles_comments_globs_negation_root_anchors_directories_and_escaped_markers() {
    let text = "# local files\r\n.env*\n!.env.example\n/config/*.local.*\nprivate/\n!private/skip.json\n\\#literal\n\\!literal\n";
    assert_eq!(
        matched(
            &[
                ".env",
                "api/.env.dev",
                "config/dev.local.json",
                "private/sub/settings.json",
                "#literal",
                "!literal"
            ],
            text
        ),
        vec![true; 6]
    );
    assert_eq!(
        matched(
            &[
                ".env.example",
                "api/.env.example",
                "api/config/dev.local.json",
                "private/skip.json",
                "README.md"
            ],
            text
        ),
        vec![false; 5]
    );
}

#[test]
fn supports_globstars_single_character_wildcards_and_character_classes() {
    let text = "config/**/local?.[jy]son\n";
    assert_eq!(
        matched(
            &[
                "config/local1.json",
                "config/nested/local2.yson",
                "config/local12.json"
            ],
            text
        ),
        vec![true, true, false]
    );
}

#[test]
fn keeps_directory_only_patterns_from_selecting_a_file_with_the_same_name() {
    let text = "private/\n";
    assert_eq!(
        matched(&["private/settings.json", "private"], text),
        vec![true, false]
    );
}

#[test]
fn refuses_traversal_and_absolute_paths_even_when_a_wildcard_matches() {
    let paths = [
        "../outside",
        "/outside",
        "C:/outside",
        "a/../../outside",
        ".git/config",
        "node_modules/.env",
    ];
    assert_eq!(matched(&paths, "**"), vec![false; paths.len()]);
}

#[test]
fn suggests_ignored_local_configuration_but_excludes_examples_dependency_trees_and_keys() {
    let paths: Vec<String> = [
        ".env",
        "api/.env.dev",
        ".env.example",
        ".env.example.local",
        "user.local",
        "appsettings.user.json",
        "api/appsettings.Development.json",
        "local.settings.json",
        "secrets.json",
        ".npmrc",
        ".yarnrc.yml",
        "config/db.local.json",
        "docker-compose.override.yml",
        ".vscode/settings.json",
        "cert.pem",
        "private.key",
        "node_modules/a/.env",
        "src/main.ts",
    ]
    .iter()
    .map(|path| path.to_string())
    .collect();
    assert_eq!(
        suggest_local_files(&paths),
        vec![
            ".env",
            ".npmrc",
            ".vscode/settings.json",
            ".yarnrc.yml",
            "api/.env.dev",
            "api/appsettings.Development.json",
            "appsettings.user.json",
            "config/db.local.json",
            "docker-compose.override.yml",
            "local.settings.json",
            "secrets.json",
            "user.local",
        ]
    );
}

fn file(path: &str, content: &str) -> SetupFile {
    SetupFile {
        path: path.to_string(),
        content: Some(content.to_string()),
    }
}

fn plain(path: &str) -> SetupFile {
    SetupFile {
        path: path.to_string(),
        content: None,
    }
}

fn commands_of(files: &[SetupFile]) -> Vec<String> {
    detect_setup_commands(files)
        .into_iter()
        .map(|item| item.command)
        .collect()
}

#[test]
fn detects_each_stack_with_its_lockfile_preference() {
    let cases: Vec<(Vec<SetupFile>, &str)> = vec![
        (
            vec![
                plain("package.json"),
                plain("package-lock.json"),
                plain("yarn.lock"),
            ],
            "npm ci",
        ),
        (
            vec![plain("package.json"), plain("pnpm-lock.yaml")],
            "pnpm install --frozen-lockfile",
        ),
        (
            vec![
                plain("yarn.lock"),
                file("package.json", r#"{"packageManager":"yarn@4.5.0"}"#),
            ],
            "yarn install --immutable",
        ),
        (vec![plain("yarn.lock")], "yarn install --frozen-lockfile"),
        (vec![plain("bun.lockb")], "bun install"),
        (
            vec![plain("App.sln"), plain("App.csproj")],
            "dotnet restore",
        ),
        (
            vec![plain("requirements.txt")],
            "pip install -r requirements.txt",
        ),
        (vec![plain("requirements.txt"), plain("uv.lock")], "uv sync"),
        (vec![plain("poetry.lock")], "poetry install"),
        (vec![plain("Pipfile.lock")], "pipenv install --deploy"),
        (vec![plain("Cargo.lock")], "cargo fetch"),
        (vec![plain("go.sum")], "go mod download"),
        (vec![plain("Gemfile.lock")], "bundle install"),
        (vec![plain("composer.lock")], "composer install"),
        (
            vec![
                plain("pubspec.lock"),
                file(
                    "pubspec.yaml",
                    "dependencies:\n  flutter:\n    sdk: flutter",
                ),
            ],
            "flutter pub get",
        ),
        (vec![plain("pubspec.lock")], "dart pub get"),
        (vec![plain("gradlew")], "./gradlew --version"),
        (vec![plain("pom.xml")], "mvn -q dependency:go-offline"),
    ];
    for (files, expected) in cases {
        assert_eq!(commands_of(&files), vec![expected.to_string()]);
    }
}

#[test]
fn uses_the_existing_virtual_environment_for_pip() {
    assert_eq!(
        commands_of(&[plain("requirements.txt"), plain(".venv/Scripts/python.exe")])[0],
        "python -m venv .venv && .venv\\Scripts\\python.exe -m pip install -r requirements.txt"
    );
    assert_eq!(
        commands_of(&[plain("requirements.txt"), plain("venv/bin/python")])[0],
        "python3 -m venv venv && ./venv/bin/python -m pip install -r requirements.txt"
    );
}

#[test]
fn offers_each_nested_stack_and_avoids_duplicate_dotnet_restores_under_a_solution() {
    let files = [
        plain("api/App.sln"),
        plain("api/src/App.csproj"),
        plain("web/pnpm-lock.yaml"),
        plain("worker/uv.lock"),
    ];
    assert_eq!(
        commands_of(&files),
        vec![
            "cd \"api\" && dotnet restore".to_string(),
            "cd \"web\" && pnpm install --frozen-lockfile".to_string(),
            "cd \"worker\" && uv sync".to_string(),
        ]
    );
    let labels: Vec<String> = detect_setup_commands(&files)
        .into_iter()
        .map(|item| item.label)
        .collect();
    assert_eq!(labels, vec![".NET (api)", "pnpm (web)", "uv (worker)"]);
}
