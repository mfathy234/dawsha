//! Paths from terminal output or an agent's log never reach a file call when they point off this PC.
//! Every file call is injected, so nothing here can contact a host.

use dawsha_desktop::app::shell_history_project_key_with as key_with;
use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};

const REMOTE: [&str; 6] = [
    r"\\host\share",
    "//host/share",
    r"\/host\share",
    r"\\?\UNC\host\share",
    r"\\.\pipe\name",
    r"\??\UNC\host\share",
];

fn key(folder: &str, files: &[(&str, &str)]) -> (String, Vec<PathBuf>) {
    let touched = RefCell::new(Vec::new());
    let note = |path: &Path| touched.borrow_mut().push(path.to_path_buf());
    let key = key_with(
        Path::new(folder),
        |path| {
            note(path);
            Ok(path.to_path_buf())
        },
        |path| {
            note(path);
            false
        },
        |path| {
            note(path);
            files
                .iter()
                .find(|(name, _)| Path::new(name) == path)
                .map(|(_, text)| (*text).to_string())
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        },
    );
    (key, touched.into_inner())
}

fn all_local(touched: &[PathBuf]) {
    for path in touched {
        assert!(
            dawsha_core::local_path::is_local(path),
            "a file call reached {path:?}"
        );
    }
}

#[test]
fn a_remote_folder_is_its_own_key_and_is_never_opened() {
    for folder in REMOTE {
        let (found, touched) = key(folder, &[]);
        assert_eq!(found, folder);
        assert!(touched.is_empty(), "{folder}: {touched:?}");
    }
}

#[test]
fn a_remote_gitdir_is_never_opened() {
    for remote in REMOTE {
        let link = format!("gitdir: {remote}\n");
        let (found, touched) = key(r"C:\work\app", &[(r"C:\work\app\.git", &link)]);
        assert_eq!(found, r"C:\work\app");
        all_local(&touched);
    }
}

#[test]
fn a_remote_commondir_is_never_opened() {
    for remote in REMOTE {
        let files = [
            (r"C:\work\app\.git", r"gitdir: C:\work\meta"),
            (r"C:\work\meta\commondir", remote),
        ];
        let (found, touched) = key(r"C:\work\app", &files);
        assert_eq!(found, r"C:\work\app");
        all_local(&touched);
    }
}

#[test]
fn a_folder_that_resolves_to_a_share_is_not_searched() {
    let found = key_with(
        Path::new(r"Z:\app"),
        |_| Ok(PathBuf::from(r"\\?\UNC\host\share\app")),
        |path| panic!("opened {path:?}"),
        |path| panic!("read {path:?}"),
    );
    assert_eq!(found, r"Z:\app");
}

#[test]
fn a_transcript_image_that_resolves_to_a_share_is_never_read() {
    let result = dawsha_desktop::chat_log::read_transcript_image_with(
        Path::new(r"C:\project\image.png"),
        Path::new(r"C:\project"),
        |path| {
            let name = path.to_string_lossy().replace(r"C:\", "");
            Ok(PathBuf::from(format!(r"\\?\UNC\host\share\{name}")))
        },
        |path| panic!("read {path:?}"),
    );
    assert!(result.unwrap_err().contains("Network"));
}

#[test]
fn a_transcript_image_or_project_folder_on_a_share_is_never_resolved() {
    for (image, project) in [
        (r"\/host\share\a.png", r"C:\project"),
        (r"C:\project\a.png", r"\\host\share"),
    ] {
        let result = dawsha_desktop::chat_log::read_transcript_image_with(
            Path::new(image),
            Path::new(project),
            |path| panic!("resolved {path:?}"),
            |path| panic!("read {path:?}"),
        );
        assert!(result.unwrap_err().contains("Network"));
    }
}

#[test]
fn an_attachment_on_a_share_is_refused_before_it_is_opened() {
    for (folder, path) in [
        (r"C:\project", r"\/host\share\a.png"),
        (r"\\?\UNC\host\share", r"C:\project\a.png"),
    ] {
        let error = dawsha_desktop::app::chat::check_image_attachment(folder, Path::new(path))
            .expect_err("a share is refused");
        assert!(error.contains("Network"), "{error}");
    }
}

#[test]
fn a_share_printed_by_a_program_is_never_resolved_as_a_file_link() {
    for remote in REMOTE {
        for (root, candidate) in [(r"C:\project", remote), (remote, "src/main.rs")] {
            let found = dawsha_desktop::file_links::existing_project_file_with(
                Path::new(root),
                candidate,
                |path| panic!("resolved {path:?}"),
            );
            assert_eq!(found, None, "{root} {candidate}");
        }
        for candidate in [remote.to_string(), format!("~{remote}")] {
            let home = Some(Path::new(r"C:\home"));
            assert_eq!(
                dawsha_desktop::file_links::existing_outside_file(home, &candidate),
                None
            );
        }
    }
}
