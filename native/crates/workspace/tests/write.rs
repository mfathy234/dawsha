mod common;

use common::{link_dir, make_repo, mtime_of, set_mtime_ms_ahead, temp_folder};
use dawsha_workspace::{read_project_file, resolve_project_path, write_project_file};
use std::fs;

fn mtime(repo: &std::path::Path, path: &str) -> f64 {
    read_project_file(&repo.to_string_lossy(), path)
        .expect("file should read")
        .mtime_ms
}

#[test]
fn round_trips_a_write_and_returns_the_new_mtime() {
    let repo = make_repo("write-round");
    let text = repo.to_string_lossy().into_owned();
    let saved =
        write_project_file(&text, "src/a.ts", "two\n", mtime(&repo, "src/a.ts")).expect("save");
    assert_eq!(
        fs::read_to_string(repo.join("src").join("a.ts")).expect("read back"),
        "two\n"
    );
    assert_eq!(mtime(&repo, "src/a.ts"), saved);
}

#[test]
fn saves_arabic_text_unchanged() {
    let repo = make_repo("write-arabic");
    let text = repo.to_string_lossy().into_owned();
    let arabic = "مرحبا بالعالم\n";
    write_project_file(&text, "src/a.ts", arabic, mtime(&repo, "src/a.ts")).expect("save");
    assert_eq!(
        fs::read_to_string(repo.join("src").join("a.ts")).expect("read back"),
        arabic
    );
}

#[test]
fn reports_a_conflict_instead_of_overwriting_a_file_that_changed_on_disk() {
    let repo = make_repo("write-conflict");
    let text = repo.to_string_lossy().into_owned();
    let stale = mtime(&repo, "src/a.ts");
    fs::write(repo.join("src").join("a.ts"), "theirs\n").expect("other writer");
    set_mtime_ms_ahead(&repo.join("src").join("a.ts"), 5_000);
    let error = write_project_file(&text, "src/a.ts", "mine\n", stale).expect_err("conflict");
    assert!(error.conflict);
    assert_eq!(error.message, "src/a.ts changed on disk.");
    assert_eq!(
        fs::read_to_string(repo.join("src").join("a.ts")).expect("read back"),
        "theirs\n"
    );
}

#[test]
fn refuses_paths_outside_the_project_binary_files_and_bad_input() {
    let repo = make_repo("write-refuse");
    let text = repo.to_string_lossy().into_owned();
    assert!(write_project_file(&text, "../x", "pwn", 0.0).is_err());
    assert!(write_project_file(&text, "/etc/passwd", "pwn", 0.0).is_err());
    fs::write(repo.join("logo.png"), [0x89, 0x50, 0x00, 0x01]).expect("binary");
    assert!(write_project_file(&text, "logo.png", "x", mtime(&repo, "logo.png")).is_err());
    assert_eq!(
        write_project_file(&text, "src/a.ts", "x", f64::NAN)
            .unwrap_err()
            .message,
        "Invalid save request."
    );
    assert_eq!(
        write_project_file(&text, "src/a.ts", "x", f64::INFINITY)
            .unwrap_err()
            .message,
        "Invalid save request."
    );
    let huge = "x".repeat(5 * 1024 * 1024 + 1);
    assert_eq!(
        write_project_file(&text, "src/a.ts", &huge, 0.0)
            .unwrap_err()
            .message,
        "File is too large to save here."
    );
}

#[test]
fn refuses_a_link_that_points_outside_the_project_for_writes() {
    let repo = make_repo("write-link");
    let outside = temp_folder("write-outside").join("secret");
    fs::create_dir_all(&outside).expect("outside folder");
    fs::write(outside.join("secret.txt"), "top secret\n").expect("secret");
    link_dir(&outside, &repo.join("escape"));
    let text = repo.to_string_lossy().into_owned();
    assert!(write_project_file(&text, "escape/secret.txt", "pwn", 0.0).is_err());
    assert!(resolve_project_path(&text, "escape/secret.txt").is_none());
    assert_eq!(
        fs::read_to_string(outside.join("secret.txt")).expect("secret"),
        "top secret\n"
    );
}

#[test]
fn writes_a_deleted_file_again_when_its_folder_is_still_in_the_project() {
    let repo = make_repo("write-deleted");
    let text = repo.to_string_lossy().into_owned();
    fs::remove_file(repo.join("src").join("b.ts")).expect("delete");
    let saved = write_project_file(&text, "src/b.ts", "back\n", 0.0).expect("recreate");
    assert_eq!(
        fs::read_to_string(repo.join("src").join("b.ts")).expect("read back"),
        "back\n"
    );
    assert_eq!(mtime_of(&repo.join("src").join("b.ts")), saved);
    assert!(write_project_file(&text, "src/missing-dir/x.ts", "x", 0.0).is_err());
    assert!(write_project_file(&text, "../out.ts", "x", 0.0).is_err());
}

#[test]
fn a_sub_folder_project_keeps_reads_and_writes_inside_it() {
    let repo = make_repo("write-sub");
    let sub = repo.join("src").to_string_lossy().into_owned();
    assert!(read_project_file(&sub, "README.md").is_err());
    assert!(write_project_file(&sub, "README.md", "pwn", mtime(&repo, "README.md")).is_err());
    assert_eq!(
        fs::read_to_string(repo.join("README.md")).expect("readme"),
        "hello\n"
    );
    let sub_mtime = read_project_file(&sub, "src/a.ts").expect("read").mtime_ms;
    assert!(write_project_file(&sub, "src/a.ts", "two\n", sub_mtime).is_ok());
    let resolved = resolve_project_path(&sub, "src/a.ts").expect("inside the project");
    assert!(resolved.ends_with(std::path::Path::new("src").join("a.ts")));
    assert!(resolve_project_path(&sub, "README.md").is_none());
}
