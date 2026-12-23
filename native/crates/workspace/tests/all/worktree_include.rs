//! `.worktreeinclude` matching, local-file suggestions and setup-command detection.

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
