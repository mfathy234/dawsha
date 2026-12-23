//! PlantUML diagrams drawn by Java on this computer, as Electron draws them. The callers run these away from the
//! window thread.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const JAR_NAME: &str = "plantuml-mit-1.2025.4.jar";
pub const JAR_URL: &str =
    "https://github.com/plantuml/plantuml/releases/download/v1.2025.4/plantuml-mit-1.2025.4.jar";
const JAR_SHA256: &str = "cb8bca6301c114eb66c6e6c55b4cd1962f380616c622e964596a24f94246bc41";
pub const JAR_BYTES: u64 = 12_967_352;
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_OUTPUT: u64 = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

/// What one drawing came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Drawn(Vec<u8>),
    NoJava,
    /// No usable jar; `custom` when Settings or the environment names one.
    NoJar {
        custom: bool,
        why: Option<String>,
    },
    Failed {
        error: String,
        line: Option<usize>,
    },
}

/// Draws text that belongs to no file; `folder` is all it may include from.
pub fn draw_in(saved: &str, folder: &Path, text: &str) -> Result<Vec<u8>, String> {
    match draw(saved, &folder.to_string_lossy(), "chat.puml", text) {
        Outcome::Drawn(bytes) => Ok(bytes),
        Outcome::NoJava => Err("Install Java to see this diagram.".into()),
        Outcome::NoJar { why, .. } => Err(why.unwrap_or_else(|| {
            "Open a PlantUML file in Files to download PlantUML, or name a jar in Settings.".into()
        })),
        Outcome::Failed { error, .. } => Err(error),
    }
}

/// Draws one source of a project file.
pub fn draw(saved: &str, folder: &str, relative: &str, text: &str) -> Outcome {
    if text.len() > MAX_SOURCE {
        return failed("This diagram is larger than 1 MB.");
    }
    let Some(java) = java() else {
        return Outcome::NoJava;
    };
    let folder = PathBuf::from(folder);
    let jar = match jar_path(saved) {
        Ok(jar) => jar,
        Err(outcome) => return outcome,
    };
    let file = folder.join(relative);
    let beside = file.parent().unwrap_or(&folder);
    let flag = |name: &str, value: &Path| format!("-Dplantuml.{name}={}", value.display());
    let mut command = local_command(&java);
    command
        .arg("-Djava.awt.headless=true")
        .arg("-DPLANTUML_SECURITY_PROFILE=ALLOWLIST")
        .arg(flag("allowlist.path", &folder))
        .arg(flag("include.path", beside))
        .arg("-Dplantuml.allowlist.url=")
        .arg("-jar")
        .arg(&jar)
        .args(["-tsvg", "-pipe", "-charset", "UTF-8", "-Playout=smetana"])
        .current_dir(beside)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    run(command, text)
}

fn failed(error: &str) -> Outcome {
    Outcome::Failed {
        error: error.to_string(),
        line: None,
    }
}

/// A Java command that inherited JVM flags and allowlists cannot point at the network.
fn local_command(java: &Path) -> Command {
    let mut command = Command::new(java);
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("PLANTUML")
            || ["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS"].contains(&upper.as_str())
        {
            command.env_remove(&name);
        }
    }
    command.env("PLANTUML_SECURITY_PROFILE", "ALLOWLIST");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// The Java of `JAVA_HOME`, else the one on the path.
fn java() -> Option<PathBuf> {
    let home = std::env::var_os("JAVA_HOME")
        .map(|home| PathBuf::from(home).join("bin").join("java.exe"))
        .filter(|path| dawsha_core::local_path::is_local(path) && path.is_file());
    home.into_iter()
        .chain([PathBuf::from("java")])
        .find(|java| {
            local_command(java)
                .arg("-version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        })
}

/// The copy Dawsha downloads.
pub fn own_jar() -> PathBuf {
    dawsha_recordings::paths::user_data_dir()
        .join("diagrams")
        .join(JAR_NAME)
}

/// Fetches PlantUML and keeps it only when it is the released file.
pub fn download() -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    let response = agent
        .get(JAR_URL)
        .call()
        .map_err(|_| "PlantUML could not be downloaded".to_string())?;
    keep_jar(response.into_reader(), &own_jar())
}

/// Writes the jar beside the target and moves it there only after its size and SHA-256 match.
pub fn keep_jar(source: impl Read, target: &Path) -> Result<(), String> {
    let mut bytes = Vec::new();
    source
        .take(JAR_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "PlantUML could not be downloaded".to_string())?;
    if !matches_release(&bytes) {
        return Err("The PlantUML download did not match its verified SHA-256".to_string());
    }
    let kept = || "PlantUML could not be saved".to_string();
    let folder = target.parent().ok_or_else(kept)?;
    std::fs::create_dir_all(folder).map_err(|_| kept())?;
    let temporary = target.with_extension("download");
    let written =
        std::fs::write(&temporary, &bytes).and_then(|()| std::fs::rename(&temporary, target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
        return Err(kept());
    }
    Ok(())
}

fn matches_release(bytes: &[u8]) -> bool {
    bytes.len() as u64 == JAR_BYTES
        && Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
            == JAR_SHA256
}

/// The jar named in Settings or the environment, else the downloaded copy, checked against its hash.
fn jar_path(saved: &str) -> Result<PathBuf, Outcome> {
    let named = Some(saved.trim().to_string())
        .filter(|path| !path.is_empty())
        .or_else(|| {
            std::env::var("DAWSHA_PLANTUML_JAR")
                .ok()
                .map(|path| path.trim().to_string())
                .filter(|path| !path.is_empty())
        });
    let custom = named.is_some();
    let path = named.map_or_else(own_jar, PathBuf::from);
    if !dawsha_core::local_path::is_local(&path) || !path.is_file() {
        return Err(Outcome::NoJar { custom, why: None });
    }
    if !custom && !verified(&path) {
        return Err(Outcome::NoJar {
            custom,
            why: Some(
                "The PlantUML file does not match its verified SHA-256. Download it again."
                    .to_string(),
            ),
        });
    }
    Ok(path)
}

fn verified(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.len() == JAR_BYTES)
        && std::fs::read(path).is_ok_and(|bytes| matches_release(&bytes))
}

/// The line PlantUML names: `ERROR`, then the zero-based line.
fn error_of(stderr: &str) -> Outcome {
    let mut lines = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let line = lines
        .by_ref()
        .find(|line| *line == "ERROR")
        .and_then(|_| lines.next())
        .and_then(|line| line.parse::<usize>().ok())
        .map(|line| line + 1);
    let message: String = stderr.trim().chars().take(2000).collect();
    Outcome::Failed {
        error: if message.is_empty() {
            "PlantUML could not draw this diagram. Check its syntax.".to_string()
        } else {
            message
        },
        line,
    }
}

fn reader(source: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(source) = source {
            let mut source = source.take(MAX_OUTPUT + 1);
            let _ = source.read_to_end(&mut bytes);
        }
        bytes
    })
}

fn run(mut command: Command, text: &str) -> Outcome {
    let Ok(mut child) = command.spawn() else {
        return Outcome::NoJava;
    };
    let input = child.stdin.take();
    let source = text.to_string();
    std::thread::spawn(move || {
        if let Some(mut input) = input {
            let _ = input.write_all(source.as_bytes());
        }
    });
    let output = reader(child.stdout.take());
    let errors = reader(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < TIMEOUT => {}
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let bytes = output.join().unwrap_or_default();
    let errors = errors.join().unwrap_or_default();
    let Some(status) = status else {
        return failed("Drawing this diagram timed out.");
    };
    if bytes.len() as u64 > MAX_OUTPUT {
        return failed("This diagram produced more than 8 MB.");
    }
    if !status.success() || !safe_svg(&bytes) {
        return error_of(&String::from_utf8_lossy(&errors));
    }
    Outcome::Drawn(bytes)
}

/// An SVG that points at no file or address for a picture, which the window's renderer would read.
pub fn safe_svg(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    text.contains("<svg")
        && !text.contains("<!DOCTYPE")
        && !text.contains("<!ENTITY")
        && !text.contains(":image")
        && !text.contains(":feImage")
        && text.split("<feImage").skip(1).all(|tag| {
            let tag = tag.split('>').next().unwrap_or_default();
            tag.matches("href").count() == tag.matches("href=\"#").count()
        })
        && text.split("<image").skip(1).all(|tag| {
            let tag = tag.split('>').next().unwrap_or_default();
            if tag.matches("href").count() != tag.matches("href=").count() {
                return false;
            }
            tag.split("href=").skip(1).all(|value| {
                value
                    .get(1..)
                    .is_some_and(|value| value.starts_with("data:"))
            })
        })
}
