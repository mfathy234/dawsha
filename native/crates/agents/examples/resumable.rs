//! Lists the sessions the Resume menu would show for a folder: `cargo run --example resumable -- <folder>`.
use dawsha_agents::scan::{
    agy_home, agy_sessions, claude_projects_dir, claude_sessions, codex_home, codex_sessions,
};

fn main() {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let started = std::time::Instant::now();
    let claude = claude_projects_dir()
        .map(|d| claude_sessions(&d, &folder, 15))
        .unwrap_or_default();
    let codex = codex_home()
        .map(|h| codex_sessions(&h, &folder, 15))
        .unwrap_or_default();
    let agy = agy_home()
        .map(|h| agy_sessions(&h, &folder, 15))
        .unwrap_or_default();
    println!(
        "claude {} codex {} agy {} in {:?}",
        claude.len(),
        codex.len(),
        agy.len(),
        started.elapsed()
    );
    if std::env::var_os("SHOW").is_some() {
        for s in claude.iter().chain(&codex).chain(&agy) {
            println!("{:?} {}", s.agent, s.title);
        }
    }
}
