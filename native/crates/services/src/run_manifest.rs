//! Reads .NET project files and their launch profiles into run commands, skipping anything too complex to run safely (discovery.ts).

use std::path::Path;

use regex::Regex;
use serde_json::Value;

use crate::error::{ServiceError, ServiceResult};
use crate::run_commands::js_len;
use crate::run_discovery::Discovery;
use crate::run_jsonc::parse_run_json;

fn matches(pattern: &str, text: &str) -> ServiceResult<bool> {
    let regex = Regex::new(pattern).map_err(|error| ServiceError::new(error.to_string()))?;
    Ok(regex.is_match(text))
}

/// True when an npm script starts an Angular dev server (`ng serve` or `ng s`).
pub(crate) fn is_angular_serve(script: &str) -> bool {
    matches(r"(?i)\bng\s+(?:serve|s)\b", script).unwrap_or(false)
}

/// The project file without its comments.
pub fn strip_xml_comments(xml: &str) -> ServiceResult<String> {
    Ok(Regex::new(r"(?s)<!--.*?-->")
        .map_err(|error| ServiceError::new(error.to_string()))?
        .replace_all(xml, "")
        .into_owned())
}

/// Whether the project file is a test project.
pub fn is_test_project(xml: &str) -> ServiceResult<bool> {
    Ok(matches(r"(?i)<IsTestProject\b[^>]*>\s*true\s*<", xml)?
        || matches(
            r"(?i)(?:Microsoft\.NET\.Test\.Sdk|xunit|nunit|MSTest\.TestAdapter)",
            xml,
        )?)
}

/// Whether settings that need evaluating decide how the project builds.
pub fn has_unresolved_settings(xml: &str) -> ServiceResult<bool> {
    matches(
        r"(?i)\$\(|<OutputType\b[^>]*Condition\s*=|<PropertyGroup\b[^>]*Condition\s*=|<Import\b",
        xml,
    )
}

/// Whether the project file builds a program or a web app.
pub fn is_runnable(xml: &str) -> ServiceResult<bool> {
    Ok(
        matches(r"(?i)<OutputType\b[^>]*>\s*(?:Exe|WinExe)\s*<", xml)?
            || matches(
                r#"(?i)Sdk\s*=\s*["'][^"']*Microsoft\.NET\.Sdk\.(?:Web|BlazorWebAssembly)"#,
                xml,
            )?,
    )
}

/// The first `count` UTF-16 code units of a string, as JavaScript's slice would cut it.
fn js_prefix(text: &str, count: usize) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if js_len(&out) + ch.len_utf16() > count {
            break;
        }
        out.push(ch);
    }
    out
}

impl Discovery {
    /// Turns one .csproj into run and watch commands, or warns why it was skipped.
    pub(crate) fn process_project(&mut self, file: &Path, source: &str) -> ServiceResult<()> {
        let xml = strip_xml_comments(&self.read(file)?)?;
        if is_test_project(&xml)? {
            return Ok(());
        }
        if has_unresolved_settings(&xml)? {
            self.warn(format!("{source}: complex or unresolved project settings; add a custom command if runnable."));
            return Ok(());
        }
        if !is_runnable(&xml)? {
            return Ok(());
        }
        let profiles = self.launch_profiles(file, source);
        let choices: Vec<Option<String>> = if profiles.is_empty() {
            vec![None]
        } else {
            profiles.into_iter().map(Some).collect()
        };
        let framework = if matches(r"(?i)BlazorWebAssembly|Components\.WebAssembly", &xml)? {
            Some("Blazor")
        } else {
            None
        };
        for profile in choices {
            self.add_project_commands(
                source,
                profile.as_deref().filter(|p| !p.is_empty()),
                framework,
            );
        }
        Ok(())
    }

    fn add_project_commands(
        &mut self,
        source: &str,
        profile: Option<&str>,
        framework: Option<&str>,
    ) {
        let suffix = profile.map(|p| format!(" · {p}")).unwrap_or_default();
        let tail: Vec<String> = match profile {
            Some(p) => vec!["--launch-profile".into(), p.into()],
            None => vec!["--no-launch-profile".into()],
        };
        let mut run = vec!["run".to_string(), "--project".into(), source.into()];
        run.extend(tail.iter().cloned());
        self.add(
            source,
            ".",
            format!("Run {source}{suffix}"),
            "dotnet",
            run,
            framework,
        );
        let mut watch: Vec<String> = [
            "watch",
            "--non-interactive",
            "--project",
            source,
            "run",
            "--",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        watch.extend(tail);
        self.add(
            source,
            ".",
            format!("Watch {source}{suffix}"),
            "dotnet",
            watch,
            framework,
        );
    }

    /// The `Project` launch profiles of Properties/launchSettings.json. Other launch types only produce a warning.
    fn launch_profiles(&mut self, file: &Path, source: &str) -> Vec<String> {
        let Some(folder) = file.parent() else {
            return Vec::new();
        };
        let config = folder.join("Properties").join("launchSettings.json");
        let parsed = self.read(&config).and_then(|text| {
            parse_run_json(&text).map_err(|error| ServiceError::new(error.to_string()))
        });
        match parsed {
            Ok(json) => match self.collect_profiles(&json, source) {
                Ok(names) => names,
                Err(_) => {
                    self.warn(format!("{source}: launch settings unavailable or complex; using no launch profile."));
                    Vec::new()
                }
            },
            Err(error) => {
                if !error.is_missing() {
                    self.warn(format!("{source}: launch settings unavailable or complex; using no launch profile."));
                }
                Vec::new()
            }
        }
    }

    fn collect_profiles(&mut self, json: &Value, source: &str) -> ServiceResult<Vec<String>> {
        let Some(profiles) = json.get("profiles").and_then(Value::as_object) else {
            return Ok(Vec::new());
        };
        let mut names_seen: Vec<String> = Vec::new();
        let mut names = Vec::new();
        for (name, profile) in profiles {
            let lower = name.to_lowercase();
            if names_seen.contains(&lower) {
                return Err(ServiceError::new("Duplicate profile names ignoring case"));
            }
            names_seen.push(lower);
            let is_project = profile.get("commandName").and_then(Value::as_str) == Some("Project");
            if is_project && js_len(name) <= 200 && !name.contains(['\0', '\r', '\n']) {
                names.push(name.clone());
            } else {
                self.warn(format!(
                    "{source}: profile {} needs a custom command (unsupported launch type).",
                    js_prefix(name, 200)
                ));
            }
        }
        Ok(names)
    }
}
