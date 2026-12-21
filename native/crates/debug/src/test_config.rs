//! The configuration that debugs one JavaScript test: the runner's own script under the debugger, filtered to that test (testConfig.ts).

use std::path::{Component, Path};

use crate::configs::ResolvedConfig;
use crate::configs::TestLaunch;
use crate::model::{ConfigKind, DebugTestTarget, RunConfig, TestFramework};

fn escape_regex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '.' | '*' | '+' | '?' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A test file is a path inside the project: not absolute, no parent steps, and never something the runner could read as an option.
pub fn is_safe_test_file(file: &str) -> bool {
    if file.is_empty()
        || file.starts_with('-')
        || file.contains("..")
        || file.starts_with(['/', '\\'])
    {
        return false;
    }
    let drive =
        file.len() >= 2 && file.as_bytes()[0].is_ascii_alphabetic() && file.as_bytes()[1] == b':';
    if drive || Path::new(file).is_absolute() {
        return false;
    }
    Path::new(file).components().all(|part| {
        !matches!(
            part,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

type Runner = (&'static str, fn(&str, &str) -> Vec<String>);

fn runner(framework: TestFramework) -> Runner {
    match framework {
        TestFramework::Vitest => ("node_modules/vitest/vitest.mjs", |file, name| {
            vec![
                "run".into(),
                file.into(),
                "-t".into(),
                escape_regex(name),
                "--pool=forks".into(),
                "--no-file-parallelism".into(),
            ]
        }),
        TestFramework::Jest => ("node_modules/jest/bin/jest.js", |file, name| {
            vec![
                file.into(),
                "-t".into(),
                escape_regex(name),
                "--runInBand".into(),
            ]
        }),
    }
}

/// The debug configuration for one test, or the sentence explaining why it cannot be debugged.
pub fn test_debug_config(root: &Path, target: &DebugTestTarget) -> Result<ResolvedConfig, String> {
    if !is_safe_test_file(&target.file) {
        return Err("That test file is not inside this project.".to_string());
    }
    let (program, args) = runner(target.framework);
    let label = match target.framework {
        TestFramework::Vitest => "vitest",
        TestFramework::Jest => "jest",
    };
    if !root.join(program).is_file() {
        return Err(format!("{label} is not installed in this project's node_modules, so its tests cannot be debugged."));
    }
    let base = RunConfig {
        id: format!("test#{label}#{}#{}", target.file, target.name),
        name: format!("Debug {}", target.name),
        app: target.name.clone(),
        group: "Tests".to_string(),
        group_short: "Test".to_string(),
        kind: ConfigKind::Node,
        source: target.file.clone(),
        cwd: ".".to_string(),
        url: None,
        can_debug: true,
        can_hot: false,
        custom: false,
        entry: None,
        command: "node".to_string(),
        args: String::new(),
        env: Vec::new(),
    };
    Ok(ResolvedConfig {
        test_launch: Some(TestLaunch {
            program: program.to_string(),
            args: args(&target.file, &target.name),
        }),
        ..ResolvedConfig::new(base)
    })
}
