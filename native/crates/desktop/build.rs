//! Embeds the app icon and the live request helper in the native executable.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let manifest = Path::new("../../../tools/RequestFeed/RequestFeed.csproj");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed=../../../tools/RequestFeed/Program.cs");
    if let Err(error) = publish_request_feed(manifest) {
        println!("cargo:warning={error}");
        std::process::exit(1);
    }
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=Could not embed the app icon: {error}");
        }
    }
}

fn publish_request_feed(project: &Path) -> Result<(), String> {
    let out_dir = std::env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| {
            "Cargo did not provide a directory for live HTTP diagnostics.".to_string()
        })?;
    let output = out_dir.join("request-feed");
    fs::create_dir_all(&output)
        .map_err(|error| format!("Could not create live request helper output: {error}"))?;
    let mut command = Command::new("dotnet");
    command
        .arg("publish")
        .arg(project)
        .args(["-c", "Release", "-o"])
        .arg(&output)
        .arg("--nologo")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|error| {
        format!("Live request helper was not built because dotnet could not start: {error}")
    })?;
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => {
                return Err(format!("Live request helper build failed with {status}."));
            }
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(100)),
            Ok(None) => {
                child.kill().map_err(|error| {
                    format!("Could not stop the timed out live request helper build: {error}")
                })?;
                child.wait().map_err(|error| {
                    format!("Could not reap the timed out live request helper build: {error}")
                })?;
                return Err("Live request helper build exceeded its two minute limit.".to_string());
            }
            Err(error) => {
                child.kill().map_err(|kill_error| {
                    format!("Could not stop the failed live request helper build: {kill_error}")
                })?;
                child.wait().map_err(|wait_error| {
                    format!("Could not reap the failed live request helper build: {wait_error}")
                })?;
                return Err(format!(
                    "Could not check live request helper build: {error}"
                ));
            }
        }
    }
    let mut files = fs::read_dir(&output)
        .map_err(|error| format!("Could not list live request helper output: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("Could not read live request helper output: {error}"))?;
    files.sort_by_key(|entry| entry.file_name());
    let mut source = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    let mut has_helper = false;
    for entry in files {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.path().is_file() || name.contains(['\\', '"']) {
            continue;
        }
        has_helper |= name == "RequestFeed.dll";
        source.push_str(&format!(
            "(\"{name}\", include_bytes!(concat!(env!(\"OUT_DIR\"), \"/request-feed/{name}\"))),\n"
        ));
    }
    if !has_helper {
        return Err("The published live request helper has no RequestFeed.dll.".to_string());
    }
    source.push_str("];");
    fs::write(out_dir.join("request_feed_assets.rs"), source)
        .map_err(|error| format!("Could not embed live request helper files: {error}"))
}
