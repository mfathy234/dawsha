//! Fake-runner tests for the Claude MCP status cache.

use dawsha_mcp::{
    McpHealth, Server, StatusCache, StatusCommandRunner, StatusProject, StatusRefreshOptions,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

struct FakeRunner {
    calls: Mutex<Vec<PathBuf>>,
    result: Result<String, String>,
}
impl StatusCommandRunner for FakeRunner {
    fn run(&self, cwd: &Path) -> Result<String, String> {
        self.calls
            .lock()
            .expect("calls lock")
            .push(cwd.to_path_buf());
        self.result.clone()
    }
}
fn temp_dir(label: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("dawsha-mcp-status-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("test temp directory should be created");
    path
}
fn server(id: &str, name: &str) -> Server {
    Server {
        id: id.into(),
        agent: "claude".into(),
        scope: "User".into(),
        name: name.into(),
        file: PathBuf::from("fixture.json"),
        enabled: true,
        toggle: false,
    }
}

#[test]
fn status_refresh_skips_untrusted_projects_and_runs_trusted_ones() {
    let home = temp_dir("trust");
    let project = home.join("Arabic-project");
    std::fs::create_dir_all(&project).expect("fixture project directory");
    let runner = FakeRunner {
        calls: Mutex::new(Vec::new()),
        result: Ok("api: node - \u{2713} Connected\n".into()),
    };
    let servers = [
        server("claude:user:api", "api"),
        server("claude:mcpjson:fixture:db", "db"),
    ];
    let projects = [StatusProject {
        name: "Fixture".into(),
        folder: PathBuf::from("fixture"),
    }];
    let report = StatusCache::new().refresh(
        &servers,
        &projects,
        StatusRefreshOptions {
            home: &home,
            now: 42,
            force: false,
        },
        &runner,
        |_| false,
    );
    assert_eq!(
        runner.calls.lock().expect("calls lock").as_slice(),
        std::slice::from_ref(&home)
    );
    assert_eq!(
        report.by_id["claude:mcpjson:fixture:db"].health,
        McpHealth::Skipped
    );
    assert_eq!(report.by_id["claude:user:api"].health, McpHealth::Connected);
    let project_id = project.to_string_lossy().replace('\\', "/").to_lowercase();
    let project_servers = [server(&format!("claude:mcpjson:{project_id}:api"), "api")];
    let trusted_projects = [StatusProject {
        name: "Fixture".into(),
        folder: project.clone(),
    }];
    let trusted = StatusCache::new().refresh(
        &project_servers,
        &trusted_projects,
        StatusRefreshOptions {
            home: &home,
            now: 43,
            force: false,
        },
        &runner,
        |_| true,
    );
    assert!(trusted.by_id.contains_key(&project_servers[0].id));
    assert_eq!(runner.calls.lock().expect("calls lock").len(), 3);
}
