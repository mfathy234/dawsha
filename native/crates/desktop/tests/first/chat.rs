//! The Chat view's model without a window: the thread's rows, handover turns, the composer's bytes to the active agent, the
//! slash suggestions, the read-only rule and the view's layout.
use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::chat::{composer_bytes, ChatState, RowKind};
use dawsha_desktop::pane::Kind;
use dawsha_desktop::settings::Settings;

const FIRST: SessionId = SessionId(1);
const SECOND: SessionId = SessionId(2);

fn turn(role: &str, text: &str) -> Turn {
    Turn {
        role: role.into(),
        text: text.into(),
        image_data: Vec::new(),
        image_paths: Vec::new(),
        image_errors: Vec::new(),
        ..Turn::default()
    }
}

fn snap(id: u64, lines: &[&str]) -> Snapshot {
    Snapshot {
        session: SessionId(id),
        generation: 1,
        seq: 0,
        cols: 20,
        rows: 4,
        lines: lines
            .iter()
            .map(|l| l.to_string())
            .chain(std::iter::repeat(String::new()))
            .take(4)
            .collect(),
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    }
}

fn app_with(sessions: &[(u64, &str)]) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    for (id, command) in sessions {
        apply(
            &mut app,
            Message::Info {
                session: SessionId(*id),
                command: command.to_string(),
            },
        );
        apply(&mut app, Message::Snapshot(snap(*id, &["hello"])));
    }
    app.unsent.clear();
    app
}

#[test]
fn turns_become_rows_named_by_their_writer() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.apply_read(
        FIRST,
        vec![
            turn("user", "fix it"),
            turn("tool", "cargo test"),
            turn("assistant", "Done."),
        ],
        None,
    );
    let rows = chat.rows();
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[0].kind, rows[0].who.as_str()), (RowKind::User, "You"));
    assert_eq!(
        (rows[1].kind, rows[1].who.as_str()),
        (RowKind::Tool, "Tool")
    );
    assert_eq!(
        (rows[2].kind, rows[2].who.as_str(), rows[2].text.as_str()),
        (RowKind::Reply, "Claude Code", "Done.")
    );
}

#[test]
fn the_composer_sends_its_text_to_the_active_agent_only() {
    let mut app = app_with(&[(1, "cmd.exe /k claude"), (2, "codex")]);
    app.chat.start(SECOND, Kind::Codex);
    app.chat.draft = "  add a test\nplease  ".into();
    let _ = update(&mut app, Msg::ChatSend);
    assert_eq!(app.unsent.len(), 1);
    match app.unsent.as_slice() {
        [Message::PasteText { session, text }] => {
            assert_eq!(*session, SECOND);
            assert_eq!(text, "add a test\nplease");
        }
        other => panic!("unexpected messages: {other:?}"),
    }
    assert!(app.chat.draft.is_empty());
}

#[test]
fn composer_bytes_keep_arabic_and_drop_control_characters() {
    assert_eq!(composer_bytes(""), None);
    assert_eq!(composer_bytes("  \n\r\n "), None);
    assert_eq!(
        composer_bytes("مرحبا\nبالعالم").unwrap_or_default(),
        "مرحبا بالعالم".as_bytes()
    );
    assert_eq!(composer_bytes("a\u{7}b").unwrap_or_default(), b"ab");
}

#[test]
fn keys_do_not_reach_a_terminal_while_the_chat_layout_is_shown() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    let key = iced::keyboard::Key::Character("x".into());
    let event = iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers: iced::keyboard::Modifiers::default(),
        text: Some("x".into()),
        repeat: false,
    };
    let _ = update(&mut app, Msg::Key(event));
    assert!(app.unsent.is_empty());
}

#[test]
fn chat_image_attachment_is_previewed_and_sent_as_a_quoted_path() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    app.chat.start(FIRST, Kind::Claude);
    let request = app.chat.attachment_request;
    let path = std::env::temp_dir()
        .join(format!(
            "dawsha-native-{}-screen capture.png",
            std::process::id()
        ))
        .to_string_lossy()
        .into_owned();
    let attachment = dawsha_desktop::chat::ChatAttachment {
        path: path.clone(),
        image: Some(iced::widget::image::Handle::from_bytes(vec![
            137, 80, 78, 71, 13, 10, 26, 10,
        ])),
    };
    let _ = update(
        &mut app,
        Msg::ChatImagePicked(FIRST, request, Ok(Some(attachment.clone()))),
    );
    assert_eq!(app.chat.attachments, vec![attachment]);

    app.chat.attachment_request = app.chat.attachment_request.saturating_add(1);
    let stale = dawsha_desktop::chat::ChatAttachment {
        path: std::env::temp_dir()
            .join(format!("dawsha-native-{}-old.png", std::process::id()))
            .to_string_lossy()
            .into_owned(),
        image: Some(iced::widget::image::Handle::from_bytes(vec![
            137, 80, 78, 71, 13, 10, 26, 10,
        ])),
    };
    let _ = update(
        &mut app,
        Msg::ChatImagePicked(FIRST, request, Ok(Some(stale))),
    );
    assert_eq!(
        app.chat.attachments.len(),
        1,
        "late picker result is ignored"
    );
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let _ = update(&mut app, Msg::ChatDraft("Please inspect this image".into()));
    let _ = update(&mut app, Msg::ChatSend);
    assert!(matches!(
        app.unsent.as_slice(),
        [Message::Input { session: FIRST, bytes }]
            if String::from_utf8_lossy(bytes).starts_with(&format!("\"{path}\" Please inspect this image"))
    ));
    assert!(app.chat.attachments.is_empty());
}

#[test]
fn paths_with_quotes_or_line_breaks_never_reach_the_agent() {
    for bad_path in ["C:\\safe\\image\".png", "C:\\safe\\image\n.png"] {
        let mut app = app_with(&[(1, "cmd.exe /k claude")]);
        app.layout = Layout::Chat;
        app.chat.start(FIRST, Kind::Claude);
        app.chat
            .attachments
            .push(dawsha_desktop::chat::ChatAttachment {
                path: bad_path.to_string(),
                image: Some(iced::widget::image::Handle::from_bytes(vec![1])),
            });
        let _ = update(&mut app, Msg::ChatSend);
        assert!(app.unsent.is_empty());
        assert!(app
            .chat
            .error
            .as_deref()
            .is_some_and(|error| error.contains("quotes or line breaks")));
    }
}

#[test]
fn a_chat_relay_keeps_one_storage_id_across_agent_switches() {
    let mut app = app_with(&[(1, "cmd.exe /k claude"), (2, "cmd.exe /k codex")]);
    app.chat.start(FIRST, Kind::Claude);
    let relay = app.chat.relay_id.clone();
    app.chat
        .switch(SECOND, Kind::Codex, 0, "Switched to Codex".into(), None);
    assert_eq!(app.chat.relay_id, relay);
}

#[test]
fn transcript_images_are_read_only_inside_the_canonical_project_or_paste_folder() {
    let root = std::env::temp_dir().join(format!("dawsha-chat-log-image-{}", std::process::id()));
    let project = root.join("project");
    let other = root.join("outside");
    std::fs::create_dir_all(&project).expect("project temp folder should exist");
    std::fs::create_dir_all(&other).expect("outside temp folder should exist");
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("test png should encode");
    let data = png.into_inner();
    let inside = project.join("inside.png");
    let outside = other.join("outside.png");
    std::fs::write(&inside, &data).expect("inside test image should be written");
    std::fs::write(&outside, &data).expect("outside test image should be written");

    assert_eq!(
        dawsha_desktop::chat_log::read_transcript_image(&inside, &project)
            .expect("project image should be readable"),
        data
    );
    assert!(
        dawsha_desktop::chat_log::read_transcript_image(&outside, &project)
            .expect_err("an image outside the project should be blocked")
            .contains("outside its allowed folder")
    );
}

#[test]
fn a_finished_read_lets_the_next_one_start() {
    let session = dawsha_core::ids::SessionId(7);
    let mut chat = dawsha_desktop::chat::ChatState::default();
    chat.start(session, dawsha_desktop::pane::Kind::Claude);
    chat.loading = true;
    chat.apply_prepared_read(session, Vec::new(), None, Vec::new(), 0);
    assert!(!chat.loading, "the chat would never show another message");
}
