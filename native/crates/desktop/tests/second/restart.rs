use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, load_saved_panes, update, App, Msg};
use dawsha_desktop::pane::Kind;
use dawsha_desktop::restore::{self, Live, Loaded, SavedPane};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::single::{self, Claim};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("dawsha-restart-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    folder
}

fn pane(kind: Kind, session: u64, conversation: Option<&str>) -> SavedPane {
    SavedPane {
        handed: false,
        capped: false,
        account: None,
        chat: false,
        of_run: false,
        kind,
        folder: "C:\\work".into(),
        session: Some((session, 100 + session)),
        conversation: conversation.map(str::to_string),
        name: None,
        tag: None,
        starred: false,
        tab: None,
        rank: None,
        place: None,
    }
}

fn snapshot(session: u64) -> Message {
    Message::Snapshot(Snapshot {
        session: SessionId(session),
        generation: 1,
        seq: 0,
        cols: 80,
        rows: 24,
        lines: Vec::new(),
        styles: Vec::new(),
        cursor: Cursor { row: 0, col: 0 },
    })
}

#[test]
fn a_session_still_running_is_never_started_again() {
    let saved = [
        pane(Kind::Claude, 1, Some("abc")),
        pane(Kind::Claude, 2, Some("def")),
        pane(Kind::Shell, 3, None),
    ];
    let live = [
        Live {
            kind: Kind::Claude,
            folder: "C:\\elsewhere".into(),
            session: Some((9, 900)),
            conversation: None,
            command: "cmd.exe /k claude --resume def".into(),
        },
        Live {
            kind: Kind::Shell,
            folder: "C:\\work".into(),
            session: Some((3, 103)),
            conversation: None,
            command: "pwsh.exe".into(),
        },
    ];
    assert_eq!(restore::running(&saved, &live), [false, true, true]);

    let twice = [
        pane(Kind::Claude, 1, Some("abc")),
        pane(Kind::Claude, 2, Some("abc")),
        pane(Kind::Claude, 3, None),
    ];
    let arguments = restore::arguments(&twice, &[]);
    assert_eq!(arguments[0], ["-r", "abc"]);
    assert!(arguments[1].is_empty() && arguments[2].is_empty());
}

#[test]
fn a_session_nothing_was_said_in_is_not_resumed() {
    let projects = folder("unused");
    let used = projects.join("work");
    std::fs::create_dir_all(&used).expect("project folder");
    std::fs::write(used.join("abc.jsonl"), "{}").expect("log");
    let unused = |kind, id| restore::never_used(&pane(kind, 1, Some(id)), &projects);
    assert!(!unused(Kind::Claude, "abc") && unused(Kind::Claude, "def"));
    assert!(!unused(Kind::Codex, "def"));
    let gone = projects.join("missing");
    assert!(!restore::never_used(
        &pane(Kind::Claude, 1, Some("def")),
        &gone
    ));
}

#[test]
fn a_closed_pane_is_not_saved() {
    let file = folder("closed").join("open-panes.json");
    let _ = std::fs::remove_file(&file);
    let settings = Settings {
        confirm_close: false,
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    load_saved_panes(&mut app, file.clone());
    apply(&mut app, snapshot(1));
    apply(&mut app, snapshot(2));
    let _ = update(&mut app, Msg::AskClose(0));
    let _ = update(&mut app, Msg::Quit);
    let Loaded::Saved(saved) = restore::load(&file) else {
        panic!("the list was not saved");
    };
    assert_eq!(saved.panes.len(), 1);
}

#[test]
fn a_bad_file_is_kept_aside() {
    let file = folder("bad").join("open-panes.json");
    std::fs::write(&file, "{not json").expect("write");
    let Loaded::SetAside(kept) = restore::load(&file) else {
        panic!("a bad file must be set aside");
    };
    assert_eq!(std::fs::read_to_string(kept).expect("kept"), "{not json");
    assert!(!file.exists());
}

#[test]
fn network_and_device_folders_are_refused() {
    assert_eq!(restore::usable_folder(r"\\server\share\project"), None);
    assert_eq!(restore::usable_folder("//server/share"), None);
    assert_eq!(restore::usable_folder(r"\\.\pipe\x"), None);
    let asks = single::asks(&[r"\\server\share".to_string()], "C:\\");
    assert_eq!(asks, [single::Ask::Show]);
    assert!(single::asks(&["--hidden".to_string()], "C:\\").is_empty());
}

#[test]
fn a_silent_first_window_does_not_get_a_second_one() {
    let data = folder("silent");
    let name = single::pipe_name(&data, &format!("restart-silent-{}", std::process::id()));
    dawsha_cli::listen(&name, |_| dawsha_cli::Reply {
        ok: false,
        exit: 1,
        out: String::new(),
    })
    .expect("hold the name");
    let claim = single::claim(&name, &data.join("window.key"), &[], "C:\\", |_| {});
    assert_eq!(claim, Claim::Unanswered);
}

#[test]
fn a_second_start_hands_over_and_is_not_a_window() {
    let data = folder("single");
    let name = single::pipe_name(&data, &format!("restart-test-{}", std::process::id()));
    let key = data.join("window.key");
    let (sender, receiver) = std::sync::mpsc::channel();
    let first = single::claim(&name, &key, &[], "C:\\", move |asks| {
        let _ = sender.send(asks);
    });
    assert_eq!(first, Claim::First);
    let second = single::claim(&name, &key, &["--mini-window".to_string()], "C:\\", |_| {});
    assert_eq!(second, Claim::Second);
    assert_eq!(
        receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("handed over"),
        [single::Ask::Show, single::Ask::MiniWindow]
    );
}

#[test]
fn only_the_very_shell_a_drawer_had_goes_back_into_it() {
    let drawer = restore::SavedDrawer {
        owner: (1, 101),
        shell: (2, 102),
        folder: "C:\\work".into(),
        open: true,
    };
    let saved = restore::Saved {
        drawers: vec![drawer.clone()],
        ..restore::Saved::default()
    };
    let file = folder("drawer").join("open-panes.json");
    std::fs::write(&file, restore::encode(&saved)).expect("saved panes");
    let Loaded::Saved(read) = restore::load(&file) else {
        panic!("the list was not read");
    };
    assert_eq!(read.drawers, std::slice::from_ref(&drawer));
    let found = |running: &[(u64, u64)]| {
        let running: Vec<_> = running.iter().copied().map(Some).collect();
        restore::drawer_shell(&drawer, &running)
    };
    assert_eq!(found(&[(1, 101), (2, 102)]), Some(1));
    assert_eq!(found(&[(1, 101), (2, 999)]), None);
    assert_eq!(found(&[(2, 102)]), None);
}

#[test]
fn a_saved_session_keeps_its_account_and_never_continues_the_folders_latest() {
    let mut own = pane(Kind::Claude, 1, None);
    own.account = Some("2222222222222222".into());
    let main = pane(Kind::Claude, 2, None);
    let panes = vec![own, main];
    let started = restore::arguments(&panes, &[]);
    assert_eq!(started, [Vec::<String>::new(), vec!["--continue".into()]]);

    let file = std::env::temp_dir().join(format!("dawsha-own-{}.json", std::process::id()));
    let saved = restore::Saved {
        panes,
        ..Default::default()
    };
    std::fs::write(&file, restore::encode(&saved)).expect("saved");
    let read = restore::load(&file);
    let _ = std::fs::remove_file(&file);
    let restore::Loaded::Saved(read) = read else {
        panic!("not read: {read:?}");
    };
    assert_eq!(read.panes, saved.panes);
}
