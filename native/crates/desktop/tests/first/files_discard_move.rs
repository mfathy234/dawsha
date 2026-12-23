use dawsha_desktop::app::files::scm::{keep_texts, run_action};
use dawsha_desktop::files_ui::ScmAction;
use dawsha_files::HistoryStore;
use std::fs;
use std::path::Path;
use std::process::Command;

fn git(folder: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(folder)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

#[test]
fn a_discard_keeps_every_text_and_a_move_overwrites_nothing() {
    let base = std::env::temp_dir().join(format!("dawsha-discard-move-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let repo = base.join("repo");
    fs::create_dir_all(repo.join("into")).expect("folder");
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    git(&repo, &["config", "user.name", "Test User"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    fs::write(repo.join("a.txt"), "committed\n").expect("seed");
    fs::write(repo.join("into/a.txt"), "other\n").expect("seed");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "one"]);
    fs::write(repo.join("a.txt"), "my edit\n").expect("edit");
    fs::write(repo.join("new.txt"), "my new file\n").expect("new");
    let folder = repo.to_str().expect("text path");
    let paths = vec!["a.txt".to_string(), "new.txt".to_string()];
    let history = HistoryStore::new(base.join("history"));

    keep_texts(&history, folder, &paths).expect("texts are kept");
    run_action(folder, ScmAction::DiscardMany(paths.clone()), "").expect("discarded");

    let kept = |rel: &str| {
        let item = history.list(folder, rel).into_iter().next()?;
        history.read(folder, rel, &item.id)
    };
    assert_eq!(kept("a.txt").as_deref(), Some("my edit\n"));
    assert_eq!(kept("new.txt").as_deref(), Some("my new file\n"));
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).expect("back"),
        "committed\n"
    );

    assert!(dawsha_desktop::files_load::rename(folder, "a.txt", "into/a.txt").is_err());
    assert_eq!(
        fs::read_to_string(repo.join("a.txt")).expect("stays"),
        "committed\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("into/a.txt")).expect("stays"),
        "other\n"
    );
    let _ = fs::remove_dir_all(&base);
}
