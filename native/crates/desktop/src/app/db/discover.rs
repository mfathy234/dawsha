//! Looks for database servers and SQLite files on this computer.

use super::DbPayload;
use dawsha_db::{
    discovery::{
        merge_candidates, parse_container_databases, project_sqlite_files, Candidate, ContainerRow,
        Source,
    },
    types::Engine,
};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PORTS: [u16; 4] = [1433, 5432, 3306, 27017];
const LIMIT: Duration = Duration::from_secs(5);

/// What a program printed, or nothing when it is missing, fails or takes too long.
fn output(program: &str, args: &[&str]) -> String {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(mut child) = command.spawn() else {
        return String::new();
    };
    let Some(mut stdout) = child.stdout.take() else {
        return String::new();
    };
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < LIMIT => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                if child.kill().is_ok() && child.wait().is_ok() {
                    break;
                }
                return String::new();
            }
        }
    }
    match reader.join() {
        Ok(Ok(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
        _ => String::new(),
    }
}

/// The local services and, in the project, the SQLite files that look like databases.
pub(super) fn discover(project: Option<&Path>) -> Result<DbPayload, String> {
    let docker = parse_container_databases(&running_containers());
    let mut candidates = merge_candidates(&listening_ports(), &docker);
    if let Some(project) = project {
        candidates.extend(
            project_sqlite_files(project)?
                .into_iter()
                .map(|file| Candidate {
                    engine: Engine::Sqlite,
                    host: String::new(),
                    port: 0,
                    name: file.file_name().map_or_else(
                        || "SQLite database".into(),
                        |name| name.to_string_lossy().into_owned(),
                    ),
                    source: Source::Project,
                    file: Some(file),
                }),
        );
    }
    Ok(DbPayload::Candidates(candidates))
}

#[cfg(windows)]
fn listening_ports() -> Vec<u16> {
    let text = output("netstat", &["-an", "-p", "tcp"]);
    let listening: Vec<u16> = text
        .lines()
        .filter(|line| line.to_ascii_uppercase().contains("LISTENING"))
        .filter_map(|line| {
            let local = line.split_whitespace().nth(1)?;
            local.rsplit(':').next()?.parse().ok()
        })
        .collect();
    PORTS
        .into_iter()
        .filter(|port| listening.contains(port))
        .collect()
}

#[cfg(not(windows))]
fn listening_ports() -> Vec<u16> {
    let Ok(text) = std::fs::read_to_string("/proc/net/tcp") else {
        return Vec::new();
    };
    let listening: Vec<u16> = text
        .lines()
        .skip(1)
        .filter(|line| line.split_whitespace().nth(3) == Some("0A"))
        .filter_map(|line| {
            let local = line.split_whitespace().nth(1)?;
            u16::from_str_radix(local.rsplit(':').next()?, 16).ok()
        })
        .collect();
    PORTS
        .into_iter()
        .filter(|port| listening.contains(port))
        .collect()
}

fn running_containers() -> Vec<ContainerRow> {
    output(
        "docker",
        &["ps", "--format", "{{.Names}}|{{.Image}}|{{.Ports}}"],
    )
    .lines()
    .filter_map(|line| {
        let mut fields = line.splitn(3, '|');
        Some(ContainerRow {
            name: fields.next()?.trim().into(),
            image: fields.next()?.trim().into(),
            ports: fields.next()?.trim().into(),
        })
    })
    .collect()
}
