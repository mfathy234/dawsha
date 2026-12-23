//! PlantUML diagrams drawn by Java on this computer, as Electron draws them. A drawing runs once away from the window
//! and is kept; the view asks for it every frame and gets nothing until it is there.

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const JAR_NAME: &str = "plantuml-mit-1.2025.4.jar";
const JAR_SHA256: &str = "cb8bca6301c114eb66c6e6c55b4cd1962f380616c622e964596a24f94246bc41";
const JAR_BYTES: u64 = 12_967_352;
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_OUTPUT: u64 = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
const KEPT: usize = 32;

pub type Drawing = Result<Vec<u8>, String>;

/// `None` while the drawing is being made.
static DRAWINGS: LazyLock<Mutex<HashMap<u64, Option<Drawing>>>> = LazyLock::new(Default::default);

/// The drawing of this file, started when it is asked for the first time.
pub fn drawing(jar: &str, folder: &str, relative: &str, text: &str) -> Option<Drawing> {
    let mut hash = DefaultHasher::new();
    (jar, folder, relative, text).hash(&mut hash);
    let key = hash.finish();
    let mut held = DRAWINGS.lock().ok()?;
    if let Some(found) = held.get(&key) {
        return found.clone();
    }
    if held.len() >= KEPT {
        held.retain(|_, drawing| drawing.is_none());
    }
    held.insert(key, None);
    let (jar, folder, text) = (jar.to_string(), PathBuf::from(folder), text.to_string());
    let file = folder.join(relative);
    std::thread::spawn(move || {
        let drawn = draw(&jar, &folder, &file, &text);
        if let Ok(mut held) = DRAWINGS.lock() {
            held.insert(key, Some(drawn));
        }
    });
    None
}

/// Draws text that belongs to no file, waiting for Java; `folder` is all it may include from.
pub fn draw_in(saved: &str, folder: &Path, text: &str) -> Drawing {
    draw(saved, folder, &folder.join("chat.puml"), text)
}

/// The jar named in Settings or the environment, else the copy the released app downloaded, checked against its hash.
fn jar_path(saved: &str) -> Result<PathBuf, String> {
    let named = Some(saved.trim().to_string())
        .filter(|path| !path.is_empty())
        .or_else(|| {
            std::env::var("DAWSHA_PLANTUML_JAR")
                .ok()
                .map(|path| path.trim().to_string())
                .filter(|path| !path.is_empty())
        });
    let own = named.is_none();
    let path = named.map_or_else(
        || {
            dawsha_recordings::paths::user_data_dir()
                .join("diagrams")
                .join(JAR_NAME)
        },
        PathBuf::from,
    );
    if !dawsha_core::local_path::is_local(&path) || !path.is_file() {
        return Err("Name a PlantUML jar on this computer in Settings to see this diagram.".into());
    }
    if own && !verified(&path) {
        return Err("The downloaded PlantUML file does not match its verified SHA-256.".into());
    }
    Ok(path)
}

fn verified(path: &Path) -> bool {
    let Ok(bytes) = std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.len() == JAR_BYTES)
        .ok_or(())
        .and_then(|_| std::fs::read(path).map_err(|_| ()))
    else {
        return false;
    };
    let found: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    found == JAR_SHA256
}

fn draw(saved: &str, folder: &Path, file: &Path, text: &str) -> Drawing {
    if text.len() > MAX_SOURCE {
        return Err("This diagram is larger than 1 MB.".into());
    }
    let jar = jar_path(saved)?;
    let beside = file.parent().unwrap_or(folder);
    let flag = |name: &str, value: &Path| format!("-Dplantuml.{name}={}", value.display());
    let mut command = Command::new("java");
    command
        .arg("-Djava.awt.headless=true")
        .arg("-DPLANTUML_SECURITY_PROFILE=ALLOWLIST")
        .arg(flag("allowlist.path", folder))
        .arg(flag("include.path", beside))
        .arg("-Dplantuml.allowlist.url=")
        .arg("-jar")
        .arg(&jar)
        .args(["-tsvg", "-pipe", "-charset", "UTF-8", "-Playout=smetana"])
        .current_dir(beside)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Inherited JVM flags and allowlists could let a diagram reach the network.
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
    run(command, text)
}

fn run(mut command: Command, text: &str) -> Drawing {
    let mut child = command
        .spawn()
        .map_err(|_| "Install Java to see this diagram.".to_string())?;
    let input = child.stdin.take();
    let source = text.to_string();
    std::thread::spawn(move || {
        if let Some(mut input) = input {
            let _ = input.write_all(source.as_bytes());
        }
    });
    let output = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(output) = output {
            let _ = output.take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
        }
        bytes
    });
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
    let bytes = reader.join().unwrap_or_default();
    if status.is_none() {
        return Err("Drawing this diagram timed out.".into());
    }
    if bytes.len() as u64 > MAX_OUTPUT {
        return Err("This diagram produced more than 8 MB.".into());
    }
    if !status.is_some_and(|status| status.success()) || !safe_svg(&bytes) {
        return Err("PlantUML could not draw this diagram. Check its syntax.".into());
    }
    Ok(bytes)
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
