//! Each pane has its own chat: what is typed or answered in one reaches that session only.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, look_at_chat_screen, update, App, DockMsg, Layout, Msg, Permit};
use dawsha_desktop::settings::Settings;

fn show(app: &mut App, session: u64, lines: &[&str]) {
    apply(
        app,
        Message::Snapshot(Snapshot {
            session: SessionId(session),
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 8,
            lines: lines.iter().map(|line| line.to_string()).collect(),
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
}

fn two_chats() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    for session in [1, 2] {
        apply(
            &mut app,
            Message::Info {
                session: SessionId(session),
                command: "claude".into(),
            },
        );
        show(&mut app, session, &["> "]);
    }
    for focused in [0, 1] {
        app.focused = focused;
        let _ = update(&mut app, Msg::SetLayout(Layout::Chat));
    }
    app.unsent.clear();
    app
}

fn sent_to(app: &App) -> Vec<SessionId> {
    app.unsent
        .iter()
        .filter_map(|message| match message {
            Message::Input { session, .. } | Message::PasteText { session, .. } => Some(*session),
            _ => None,
        })
        .collect()
}

fn in_pane(session: u64, message: Msg) -> Msg {
    Msg::FromPane(SessionId(session), Box::new(message))
}

#[test]
fn each_pane_sends_its_own_draft_to_its_own_session() {
    let mut app = two_chats();
    let _ = update(&mut app, in_pane(1, Msg::ChatDraft("for one".into())));
    let _ = update(&mut app, in_pane(2, Msg::ChatDraft("for two".into())));
    let _ = update(&mut app, in_pane(1, Msg::ChatSend));
    assert_eq!(sent_to(&app), vec![SessionId(1)]);
    assert!(app.chat.shown(SessionId(2)));
    assert_eq!(
        app.chat.of(SessionId(2)).map(|chat| chat.draft.as_str()),
        Some("for two")
    );
}

#[test]
fn an_approval_that_changed_on_screen_is_not_answered() {
    let mut app = two_chats();
    let asked = |command: &'static str| {
        [
            "Bash command",
            command,
            "Do you want to proceed?",
            "\u{276f} 1. Yes",
            "  2. No, and tell Claude what to do differently (esc)",
        ]
    };
    show(&mut app, 2, &asked("rm -rf build"));
    look_at_chat_screen(&mut app, 0);
    let shown = app
        .chat
        .compose
        .screen
        .permission
        .as_ref()
        .map(|p| p.text.clone())
        .expect("a prompt");
    show(&mut app, 2, &asked("rm -rf src"));
    app.unsent.clear();
    let answer = Msg::Dock(DockMsg::Permit(SessionId(2), shown, Permit::Allow));
    let _ = update(&mut app, in_pane(2, answer));
    assert!(sent_to(&app).is_empty());
}

#[test]
fn a_damaged_chat_file_is_kept_aside() {
    let folder = std::env::temp_dir().join(format!("dawsha-chats-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    let file = folder.join("chats.json");
    std::fs::write(&file, "{not json").expect("temp file");
    assert!(dawsha_desktop::chat_saved::load(&file).is_some());
    assert!(!file.exists());
    let kept = std::fs::read_dir(&folder).expect("temp folder").count();
    assert_eq!(kept, 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn an_enlarged_pane_is_still_enlarged_after_reviewing_its_files() {
    use dawsha_desktop::app::sessions::SessionsMsg;
    let mut app = two_chats();
    let folder = std::env::temp_dir().to_string_lossy().into_owned();
    app.panes[1].launch = Some(dawsha_supervisor::pane_env::Launch {
        pid: 1,
        started_at: 1,
        cwd: folder,
    });
    let _ = update(&mut app, Msg::SetLayout(Layout::Focus));
    let _ = update(&mut app, Msg::OpenPaneGit(1));
    assert_eq!(app.layout, Layout::Files);
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::Open));
    assert_eq!((app.layout, app.focused), (Layout::Focus, 1));
    // The back button of Files goes there too.
    let _ = update(&mut app, Msg::OpenPaneGit(1));
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::Show));
    assert_eq!(app.layout, Layout::Focus);
    // Pressed again, on the sessions themselves, it is the way back to the grid.
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::Open));
    assert_eq!(app.layout, Layout::Grid);
    // A visit from the grid comes back to the grid.
    let _ = update(&mut app, Msg::OpenPaneGit(1));
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::Open));
    assert_eq!(app.layout, Layout::Grid);
}
