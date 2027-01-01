//! Local database discovery based on known ports, running container rows, and project files.
use crate::types::Engine;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Where a local service candidate came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Already-known listening database port.
    Local,
    /// Published port on a running local container.
    Container,
    /// SQLite file located inside the project folder.
    Project,
}

/// A database candidate that can prefill a connection form without connecting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// Database engine.
    pub engine: Engine,
    /// Host for network services.
    pub host: String,
    /// Host port, or zero for SQLite files.
    pub port: u16,
    /// User-facing suggestion.
    pub name: String,
    /// Discovery origin.
    pub source: Source,
    /// Project-contained SQLite file, when applicable.
    pub file: Option<PathBuf>,
}

/// Container details already read by the application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerRow {
    /// Container name.
    pub name: String,
    /// Container image reference.
    pub image: String,
    /// Published port mappings.
    pub ports: String,
}

const PORTS: [(Engine, u16, &str); 5] = [
    (Engine::SqlServer, 1433, "SQL Server"),
    (Engine::Postgres, 5432, "PostgreSQL"),
    (Engine::Mysql, 3306, "MySQL"),
    (Engine::MongoDb, 27017, "MongoDB"),
    (Engine::Redis, 6379, "Redis"),
];

/// The ports a local database server usually listens on.
pub fn known_ports() -> [u16; PORTS.len()] {
    PORTS.map(|(_, port, _)| port)
}

/// Merges known listening ports and container port mappings in Dawsha 1's engine order.
pub fn merge_candidates(open: &[u16], docker: &[Candidate]) -> Vec<Candidate> {
    let mut out = docker.to_vec();
    for (engine, port, label) in PORTS {
        if open.contains(&port) && !out.iter().any(|item| item.port == port) {
            out.push(Candidate {
                engine,
                host: "localhost".into(),
                port,
                name: label.into(),
                source: Source::Local,
                file: None,
            });
        }
    }
    out.sort_by_key(|item| {
        (
            PORTS
                .iter()
                .position(|(engine, _, _)| *engine == item.engine)
                .unwrap_or(PORTS.len()),
            item.port,
        )
    });
    out
}

/// Parses already-running container rows into database candidates.
pub fn parse_container_databases(rows: &[ContainerRow]) -> Vec<Candidate> {
    let mut out = Vec::new();
    for row in rows {
        let Some((engine, container_port)) = image_engine(&row.image) else {
            continue;
        };
        for mapping in row.ports.split(',') {
            let Some((host_port, inner)) = mapping.trim().split_once("->") else {
                continue;
            };
            let Ok(inner_port) = inner.split('/').next().unwrap_or_default().parse::<u16>() else {
                continue;
            };
            if inner_port != container_port {
                continue;
            }
            let host_port = host_port.rsplit(':').next().unwrap_or_default();
            let Ok(port) = host_port.parse::<u16>() else {
                continue;
            };
            if port == 0 || out.iter().any(|item: &Candidate| item.port == port) {
                continue;
            }
            out.push(Candidate {
                engine,
                host: "localhost".into(),
                port,
                name: row.name.clone(),
                source: Source::Container,
                file: None,
            });
        }
    }
    out
}

fn image_engine(image: &str) -> Option<(Engine, u16)> {
    let lower = image.to_ascii_lowercase();
    if lower.contains("mssql")
        || lower.contains("sql-server")
        || lower.contains("sqlserver")
        || lower.contains("azure-sql-edge")
    {
        Some((Engine::SqlServer, 1433))
    } else if [
        "postgres",
        "postgis",
        "timescale",
        "pgvector",
        "supabase/postgres",
        "bitnami/postgresql",
    ]
    .iter()
    .any(|tag| lower.contains(tag))
    {
        Some((Engine::Postgres, 5432))
    } else if ["mysql", "mariadb", "percona"]
        .iter()
        .any(|tag| lower.contains(tag))
    {
        Some((Engine::Mysql, 3306))
    } else if lower.contains("mongo") {
        Some((Engine::MongoDb, 27017))
    } else if lower.contains("redis") || lower.contains("valkey") {
        Some((Engine::Redis, 6379))
    } else {
        None
    }
}

/// Lists common SQLite files below a project, resolving links before returning any path.
/// Build and dependency folders are skipped, and every result is checked against the canonical root.
pub fn project_sqlite_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let canonical_root = root
        .canonicalize()
        .map_err(|_| "The project folder could not be opened.".to_owned())?;
    let mut found = Vec::new();
    visit(&canonical_root, &canonical_root, &mut found, 0)?;
    found.sort();
    found.dedup();
    found.truncate(100);
    Ok(found)
}

fn visit(root: &Path, folder: &Path, found: &mut Vec<PathBuf>, depth: usize) -> Result<(), String> {
    if depth > 12 {
        return Ok(());
    }
    let entries =
        fs::read_dir(folder).map_err(|_| "The project files could not be read.".to_owned())?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            if ![".git", "node_modules", "target", "dist", "build", ".next"]
                .contains(&name.as_str())
            {
                visit(root, &path, found, depth + 1)?;
            }
            continue;
        }
        if !sqlite_extension(&path) {
            continue;
        }
        let Ok(real) = path.canonicalize() else {
            continue;
        };
        if real.starts_with(root) && real.is_file() {
            found.push(real);
        }
    }
    Ok(())
}

fn sqlite_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| {
            ["db", "sqlite", "sqlite3", "db3"]
                .iter()
                .any(|ext| value.eq_ignore_ascii_case(ext))
        })
}
