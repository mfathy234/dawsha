use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::file_actions::{FileAction, ProgramLauncher};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::Settings;
use std::sync::{Arc, Mutex};

fn finish_action(
    app: &mut App,
    launcher: &dyn ProgramLauncher,
    root: &std::path::Path,
    action: &FileAction,
    path: Option<&str>,
) {
    let result = dawsha_desktop::file_actions::run_file_action(launcher, root, path, action);
    let number = app.files.action_request_number;
    let _ = app::update(
        &mut *app,
        Msg::Files(FilesMsg::FileActionFinished(
            number,
            root.to_string_lossy().into_owned(),
            result,
        )),
    );
}

#[derive(Default)]
struct FakeLauncher(Mutex<Vec<(String, Vec<String>)>>);

impl ProgramLauncher for FakeLauncher {
    fn launch(&self, program: &str, args: &[String]) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "The fake launcher failed.".to_string())?
            .push((program.into(), args.to_vec()));
        Ok(())
    }
}

#[derive(Default)]
struct FailFirstLauncher(Mutex<Vec<(String, Vec<String>)>>);

impl ProgramLauncher for FailFirstLauncher {
    fn launch(&self, program: &str, args: &[String]) -> Result<(), String> {
        let mut calls = self
            .0
            .lock()
            .map_err(|_| "The fake launcher failed.".to_string())?;
        calls.push((program.into(), args.to_vec()));
        if calls.len() == 1 {
            Err("The file type has no handler.".to_string())
        } else {
            Ok(())
        }
    }
}

fn temp_root() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-file-action-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    root
}

#[test]
fn windows_verbatim_drive_and_unc_paths_become_plain_path_text() {
    assert_eq!(
        dawsha_desktop::path_utils::plain_path(&std::path::PathBuf::from(r"\\?\C:\a b\c.txt")),
        std::path::PathBuf::from(r"C:\a b\c.txt")
    );
    assert_eq!(
        dawsha_desktop::path_utils::plain_path(&std::path::PathBuf::from(
            r"\\?\UNC\server\share\c.txt"
        )),
        std::path::PathBuf::from(r"\\server\share\c.txt")
    );
}

#[test]
fn explorer_raw_select_argument_quotes_only_a_path_with_spaces() {
    assert_eq!(
        dawsha_desktop::file_actions::explorer_select_raw_arg(r"C:\a b\c.txt"),
        Ok(r#"/select,"C:\a b\c.txt""#.to_string())
    );
    assert!(dawsha_desktop::file_actions::explorer_select_raw_arg("C:\\a\"b").is_err());
}

#[test]
fn files_message_launches_a_confined_project_file_and_updates_the_window_notice() {
    let root = temp_root();
    let file = root.join("ملف.ts");
    std::fs::write(&file, "const value = 1;").expect("temp file should be writable");
    let fake = Arc::new(FakeLauncher::default());
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.file_launcher = fake.clone();

    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::FileAction(
            FileAction::OpenVsCode {
                line: Some(9),
                column: Some(4),
            },
            Some("ملف.ts".into()),
        )),
    );
    assert!(fake.0.lock().expect("fake calls readable").is_empty());
    let relative = file
        .file_name()
        .and_then(|name| name.to_str())
        .expect("fixture name should be UTF-8");
    finish_action(
        &mut app,
        fake.as_ref(),
        &root,
        &FileAction::OpenVsCode {
            line: Some(9),
            column: Some(4),
        },
        Some(relative),
    );

    let records = fake
        .0
        .lock()
        .expect("fake launch records should be readable");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].0, "code");
    assert_eq!(
        records[0].1,
        vec![
            "--reuse-window".to_string(),
            "-g".to_string(),
            format!(
                "{}:9:4",
                dawsha_desktop::path_utils::plain_path(&file.canonicalize().expect("file exists"))
                    .display()
            )
        ]
    );
    assert_eq!(
        app.files.notice.as_deref(),
        Some("Opened the selected path.")
    );
}

#[test]
fn explorer_receives_an_unquoted_argument_value_for_a_path_with_spaces() {
    let root = temp_root();
    let file = root.join("a b.txt");
    std::fs::write(&file, "safe").expect("temp file should be writable");
    let fake = FakeLauncher::default();

    dawsha_desktop::file_actions::run_file_action(
        &fake,
        &root,
        Some("a b.txt"),
        &FileAction::Reveal,
    )
    .expect("file should be revealed");

    let calls = fake.0.lock().expect("calls should be readable");
    let expected_path =
        dawsha_desktop::path_utils::plain_path(&file.canonicalize().expect("file exists"));
    assert_eq!(
        calls[0].1,
        vec![format!("/select,{}", expected_path.display())]
    );
}

#[test]
fn files_message_refuses_a_parent_path_that_resolves_outside_the_project() {
    let root = temp_root();
    let outside = std::env::temp_dir().join(format!("dawsha-outside-{}", std::process::id()));
    std::fs::write(&outside, "private").expect("temp file should be writable");
    let fake = Arc::new(FakeLauncher::default());
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.file_launcher = fake.clone();
    let outside_rel = format!("../dawsha-outside-{}", std::process::id());

    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::FileAction(
            FileAction::OpenDefault,
            Some(outside_rel.clone()),
        )),
    );
    finish_action(
        &mut app,
        fake.as_ref(),
        &root,
        &FileAction::OpenDefault,
        Some(&outside_rel),
    );

    assert!(fake
        .0
        .lock()
        .expect("fake launch records should be readable")
        .is_empty());
    assert_eq!(
        app.files.notice.as_deref(),
        Some("Choose a file inside this project.")
    );
    assert!(outside.is_file());
}

#[test]
fn a_failed_default_open_reveals_the_file_and_shows_the_warning_in_files() {
    let root = temp_root();
    let file = root.join("readme.txt");
    std::fs::write(&file, "text").expect("temp file should be writable");
    let fake = Arc::new(FailFirstLauncher::default());
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.file_launcher = fake.clone();

    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::FileAction(
            FileAction::OpenDefault,
            Some("readme.txt".into()),
        )),
    );
    finish_action(
        &mut app,
        fake.as_ref(),
        &root,
        &FileAction::OpenDefault,
        Some("readme.txt"),
    );

    let calls = fake
        .0
        .lock()
        .expect("fake launch records should be readable");
    assert_eq!(calls.len(), 2);
    assert!(calls[1].1.iter().any(|arg| arg.contains("readme.txt")));
    assert!(app
        .files
        .notice
        .as_deref()
        .is_some_and(|notice| notice.starts_with("Could not open this file:")
            && notice.ends_with("The file was revealed in Explorer.")));
}

#[test]
fn executable_open_is_revealed_and_quick_open_actions_use_the_project_root() {
    let root = temp_root();
    std::fs::write(root.join("tool.exe"), "binary").expect("temp file should be writable");
    std::fs::write(root.join("project.sln"), "solution").expect("temp file should be writable");
    let fake = Arc::new(FakeLauncher::default());
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.file_launcher = fake.clone();

    for (action, path) in [
        (FileAction::OpenDefault, Some("tool.exe".to_string())),
        (FileAction::QuickOpen, None),
        (FileAction::QuickOpenVsCode, None),
        (FileAction::QuickOpenVisualStudio, None),
    ] {
        let _task = app::update(
            &mut app,
            Msg::Files(FilesMsg::FileAction(action.clone(), path.clone())),
        );
        finish_action(&mut app, fake.as_ref(), &root, &action, path.as_deref());
    }

    let calls = fake
        .0
        .lock()
        .expect("fake launch records should be readable");
    assert_eq!(calls.len(), 4);
    assert_eq!(
        calls[0].1,
        vec![format!(
            "/select,{}",
            dawsha_desktop::path_utils::plain_path(
                &root.join("tool.exe").canonicalize().expect("file exists"),
            )
            .display()
        )]
    );
    assert_eq!(
        calls[1].1,
        vec![
            dawsha_desktop::path_utils::plain_path(&root.canonicalize().expect("project exists"),)
                .to_string_lossy()
                .into_owned()
        ]
    );
    assert_eq!(calls[2].0, "code");
    assert_eq!(calls[2].1[0], "--reuse-window");
    assert!(calls[3].1[0].ends_with("project.sln"));
}

#[test]
fn browser_action_accepts_html_and_rejects_other_file_types() {
    let root = temp_root();
    std::fs::write(root.join("page.html"), "<p>hello</p>").expect("temp file should be writable");
    std::fs::write(root.join("notes.txt"), "hello").expect("temp file should be writable");
    let fake = Arc::new(FakeLauncher::default());
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.folder = Some(root.to_string_lossy().into_owned());
    app.file_launcher = fake.clone();

    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::FileAction(
            FileAction::OpenBrowser,
            Some("page.html".into()),
        )),
    );
    finish_action(
        &mut app,
        fake.as_ref(),
        &root,
        &FileAction::OpenBrowser,
        Some("page.html"),
    );
    let _task = app::update(
        &mut app,
        Msg::Files(FilesMsg::FileAction(
            FileAction::OpenBrowser,
            Some("notes.txt".into()),
        )),
    );
    finish_action(
        &mut app,
        fake.as_ref(),
        &root,
        &FileAction::OpenBrowser,
        Some("notes.txt"),
    );

    let calls = fake
        .0
        .lock()
        .expect("fake launch records should be readable");
    assert_eq!(calls.len(), 1);
    assert!(calls[0].1[0].ends_with("page.html"));
    assert_eq!(
        app.files.notice.as_deref(),
        Some("Choose an HTML file to open in the browser.")
    );
}
