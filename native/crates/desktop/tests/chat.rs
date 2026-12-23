//! The Chat view's model without a window: the thread's rows, handover turns, the composer's bytes to the active agent, the
//! slash suggestions, the read-only rule and the view's layout.
use dawsha_chat::commands::Command;
use dawsha_chat::Turn;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::chat::{
    composer_bytes, fuzzy_score, handovers_in, is_handover, part_of, skill_commands, submit_delay,
    suggestions, ChatState, RowKind, RELAY_MARK, ROWS_MAX,
};
use dawsha_desktop::chat_handover::catch_up_handover;
use dawsha_desktop::pane::Kind;
use dawsha_desktop::settings::Settings;
use dawsha_skills::SkillEntry;
use std::path::PathBuf;
use std::time::Duration;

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

fn texts(turns: &[Turn]) -> Vec<&str> {
    turns.iter().map(|turn| turn.text.as_str()).collect()
}

fn command(name: &str, scope: &str) -> Command {
    Command {
        name: name.into(),
        description: format!("{name} description"),
        scope: scope.into(),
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
fn a_switch_adds_a_divider_and_the_new_agent_answers_below_it() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.apply_read(
        FIRST,
        vec![turn("user", "plan"), turn("assistant", "Plan ready.")],
        None,
    );
    chat.switch(SECOND, Kind::Codex, 0, "Switched to Codex".into());
    chat.apply_read(SECOND, vec![turn("assistant", "Codex here")], None);
    let rows = chat.rows();
    let kinds: Vec<RowKind> = rows.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            RowKind::User,
            RowKind::Reply,
            RowKind::Divider,
            RowKind::Reply
        ]
    );
    assert_eq!(rows[3].who, "Codex");
    assert_eq!(chat.active_session(), Some(SECOND));
}

#[test]
fn a_chat_shows_at_most_the_newest_rows() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    let turns: Vec<Turn> = (0..ROWS_MAX + 50)
        .map(|n| turn("user", &format!("message {n}")))
        .collect();
    chat.apply_read(FIRST, turns, None);
    let shown = chat.visible_rows();
    assert_eq!(shown.len(), ROWS_MAX);
    assert_eq!(
        shown.last().map(|row| row.text.as_str()),
        Some("message 349")
    );
}

#[test]
fn only_the_active_agent_takes_messages() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.switch(SECOND, Kind::Codex, 0, String::new());
    assert!(chat.writable(SECOND));
    assert!(!chat.writable(FIRST));
    assert!(!chat.writable(SessionId(3)));
}

#[test]
fn the_composer_sends_its_text_to_the_active_agent_only() {
    let mut app = app_with(&[(1, "cmd.exe /k claude"), (2, "codex")]);
    app.chat.start(SECOND, Kind::Codex);
    app.chat.draft = "  add a test\nplease  ".into();
    let _ = update(&mut app, Msg::ChatSend);
    assert_eq!(app.unsent.len(), 1);
    match app.unsent.as_slice() {
        [Message::Input { session, bytes }] => {
            assert_eq!(*session, SECOND);
            assert_eq!(bytes.as_slice(), b"add a test please");
        }
        other => panic!("unexpected messages: {other:?}"),
    }
    assert!(app.chat.draft.is_empty());
}

#[test]
fn an_empty_composer_sends_nothing() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.chat.start(FIRST, Kind::Claude);
    app.chat.draft = " \n\t ".into();
    let _ = update(&mut app, Msg::ChatSend);
    assert!(app.unsent.is_empty());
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
fn the_enter_key_waits_as_long_as_each_agent_needs() {
    assert_eq!(submit_delay(Kind::Codex), Duration::from_millis(200));
    assert_eq!(submit_delay(Kind::Antigravity), Duration::from_millis(100));
    assert_eq!(submit_delay(Kind::Claude), Duration::from_millis(40));
}

#[test]
fn slash_suggestions_match_what_is_typed_after_the_slash() {
    let commands = vec![
        command("compact", "built-in"),
        command("review", "built-in"),
        command("resume", "built-in"),
        command("release-notes", "project"),
    ];
    let names = |draft: &str| -> Vec<String> {
        suggestions(draft, &commands)
            .into_iter()
            .map(|command| command.name)
            .collect()
    };
    assert_eq!(names("/re"), ["review", "resume", "release-notes"]);
    assert_eq!(names("/RE"), ["review", "resume", "release-notes"]);
    assert_eq!(names("/mp"), ["compact"]);
    assert_eq!(names("/cmpt"), ["compact"]);
    assert_eq!(names("/").len(), 4);
    assert!(names("hello").is_empty());
    assert!(names("/re view").is_empty());
    assert!(names("/zzz").is_empty());
}

#[test]
fn fuzzy_score_ranks_prefixes_above_substrings_above_letters() {
    let prefix = fuzzy_score("rev", "review");
    let substring = fuzzy_score("iew", "review");
    let letters = fuzzy_score("rw", "review");
    assert!(prefix > substring && substring > letters);
    assert_eq!(fuzzy_score("xq", "review"), None);
    assert!(fuzzy_score("", "review").is_some());
}

#[test]
fn claude_offers_skills_and_shared_skills_as_commands_only() {
    let entry = |name: &str, kind: &str, scope: &str| SkillEntry {
        id: name.into(),
        name: name.into(),
        kind: kind.into(),
        agent: "claude".into(),
        scope: scope.into(),
        path: PathBuf::from(name),
        project: None,
        description: Some(format!("{name} skill")),
        linked: false,
        link_target: None,
    };
    let commands = skill_commands(&[
        entry("deploy", "skill", "user"),
        entry("shared-tool", "skill", "shared"),
        entry("reviewer", "agent", "user"),
    ]);
    let names: Vec<(&str, &str)> = commands
        .iter()
        .map(|command| (command.name.as_str(), command.scope.as_str()))
        .collect();
    assert_eq!(names, [("deploy", "skill"), ("shared-tool", "skill")]);
    assert_eq!(commands[0].description, "deploy skill");
}

#[test]
fn a_log_is_cut_at_the_handover_texts() {
    let log = vec![
        turn("user", "first"),
        turn("assistant", "a1"),
        turn("user", &format!("{RELAY_MARK} You are joining a chat.")),
        turn("assistant", "a2"),
        turn("user", "second"),
    ];
    assert!(is_handover(&log[2]));
    assert!(!is_handover(&log[0]));
    assert_eq!(handovers_in(&log), 1);
    assert_eq!(texts(&part_of(&log, Some(0))), ["first", "a1"]);
    assert_eq!(texts(&part_of(&log, Some(1))), ["a2", "second"]);
    assert_eq!(texts(&part_of(&log, None)), ["first", "a1", "a2", "second"]);
}

#[test]
fn a_returning_agent_is_caught_up_on_the_turns_it_missed() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    chat.apply_read(
        FIRST,
        vec![turn("user", "one"), turn("assistant", "a")],
        None,
    );
    chat.switch(SECOND, Kind::Codex, 0, "to codex".into());
    chat.apply_read(
        SECOND,
        vec![turn("user", "two"), turn("assistant", "b")],
        None,
    );
    let missed = chat.missed_rows(FIRST).unwrap_or_default();
    assert_eq!(
        missed
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>(),
        ["two", "b"]
    );
    let handover = catch_up_handover(&missed, &["Codex".to_string()]);
    assert!(handover
        .text
        .contains("While you were away Codex handled 1 turn, so your own memory"));
    assert!(handover.text.contains("User: two"));
    assert!(handover.text.contains("Codex: b"));
    assert!(!handover.text.contains("User: one"));
}

#[test]
fn an_agent_that_never_joined_has_no_catch_up() {
    let mut chat = ChatState::default();
    chat.start(FIRST, Kind::Claude);
    assert!(chat.missed_rows(SECOND).is_none());
}

#[test]
fn the_chat_layout_draws_no_terminal_so_none_is_resized() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    assert!(app.visible().is_empty());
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
fn a_chat_keeps_only_twenty_four_transcript_image_handles() {
    let turns = (0..30)
        .map(|index| Turn {
            role: "user".into(),
            text: format!("picture {index}"),
            image_data: vec![std::sync::Arc::from([
                u8::try_from(index).expect("small test index fits")
            ])],
            image_paths: Vec::new(),
            image_errors: Vec::new(),
            ..Turn::default()
        })
        .collect::<Vec<_>>();
    let prepared =
        dawsha_desktop::chat::prepare_chat_images(&turns, &std::collections::HashMap::new());
    assert_eq!(prepared.len(), dawsha_desktop::chat::CHAT_IMAGE_CACHE_MAX);
    assert_eq!(prepared.first().map(|entry| entry.0), Some(6));
}

#[test]
fn chat_retains_encoded_bytes_only_for_the_current_image_window() {
    let mut turns = (0..60)
        .map(|index| Turn {
            role: "user".into(),
            text: String::new(),
            image_data: vec![std::sync::Arc::from([
                u8::try_from(index).expect("test byte fits")
            ])],
            image_paths: Vec::new(),
            image_errors: Vec::new(),
            ..Turn::default()
        })
        .collect::<Vec<_>>();
    let prepared =
        dawsha_desktop::chat::prepare_chat_images(&turns, &std::collections::HashMap::new());
    dawsha_desktop::chat::retain_prepared_chat_images(&mut turns, &prepared);
    assert_eq!(
        turns
            .iter()
            .filter(|turn| !turn.image_data[0].is_empty())
            .count(),
        dawsha_desktop::chat::CHAT_IMAGE_CACHE_MAX
    );
    assert!(turns[..36].iter().all(|turn| turn.image_data[0].is_empty()));
    assert!(turns[36..]
        .iter()
        .all(|turn| !turn.image_data[0].is_empty()));
}

#[test]
fn scrolling_to_the_top_requests_the_older_image_window() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.chat.start(FIRST, Kind::Claude);
    app.chat.image_count_total = 48;
    app.chat.image_window_start = 24;
    app.chat.loaded_at = Some(std::time::Instant::now());
    let _task = update(&mut app, Msg::ChatScrolled(0.0));
    assert_eq!(app.chat.image_window_start, 0);
    assert!(app.chat.loading);
}

#[test]
fn focused_composer_pastes_text_once_while_chat_image_paste_remains_available() {
    use iced::advanced::renderer::Headless;
    use iced::advanced::Clipboard;
    use iced::keyboard::{key, Event as KeyEvent, Key, Location, Modifiers};
    use iced::mouse::{self, Button, Cursor};
    use iced::{Event, Pixels, Point, Size};

    struct ClipboardText;
    impl Clipboard for ClipboardText {
        fn read(&self, _kind: iced::advanced::clipboard::Kind) -> Option<String> {
            Some("hello from clipboard".into())
        }
        fn write(&mut self, _kind: iced::advanced::clipboard::Kind, _contents: String) {}
    }

    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    app.chat.start(FIRST, Kind::Claude);
    let mut messages = {
        let size = Size::new(1280.0, 800.0);
        let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            Default::default(),
            Pixels(13.0),
            Some("tiny-skia"),
        ))
        .expect("software renderer is available");
        let mut ui = iced_runtime::UserInterface::build(
            dawsha_desktop::view::view(&app, iced::window::Id::unique()),
            size,
            iced_runtime::user_interface::Cache::new(),
            &mut renderer,
        );
        let mut clipboard = ClipboardText;
        let mut messages = Vec::new();
        let paste = Event::Keyboard(KeyEvent::KeyPressed {
            key: Key::Character("v".into()),
            modified_key: Key::Character("v".into()),
            physical_key: key::Physical::Code(key::Code::KeyV),
            location: Location::Standard,
            modifiers: Modifiers::CTRL,
            text: None,
            repeat: false,
        });
        let mut captured = false;
        for y in (0..=760).step_by(12) {
            for x in (0..=1_200).step_by(80) {
                messages.clear();
                let point = Point::new(
                    f32::from(u16::try_from(x).expect("test x coordinate fits")),
                    f32::from(u16::try_from(y).expect("test y coordinate fits")),
                );
                let cursor = Cursor::Available(point);
                let events = [
                    Event::Mouse(mouse::Event::CursorMoved { position: point }),
                    Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
                    Event::Keyboard(KeyEvent::ModifiersChanged(Modifiers::CTRL)),
                    paste.clone(),
                ];
                ui.update(
                    &events,
                    cursor,
                    &mut renderer,
                    &mut clipboard,
                    &mut messages,
                );
                if matches!(messages.as_slice(), [Msg::ChatPaste(text)] if text == "hello from clipboard")
                {
                    captured = true;
                    break;
                }
            }
            if captured {
                break;
            }
        }
        assert!(
            captured,
            "pasting into the focused composer should publish one message: {messages:?}"
        );
        messages
    };
    assert!(matches!(
        messages.as_slice(),
        [Msg::ChatPaste(text)] if text == "hello from clipboard"
    ));
    let _ = update(&mut app, messages.remove(0));
    assert_eq!(app.chat.draft, "hello from clipboard");
    app.chat.attachment_request = 1;
    let _ = update(
        &mut app,
        Msg::ChatImagePicked(
            FIRST,
            1,
            Ok(Some(dawsha_desktop::chat::ChatAttachment {
                path: "C:\\project\\picture.png".into(),
                image: Some(iced::widget::image::Handle::from_bytes(vec![1, 2, 3])),
            })),
        ),
    );
    assert_eq!(app.chat.draft, "hello from clipboard");
    assert_eq!(app.chat.attachments.len(), 1);
}

#[test]
fn a_picker_image_outside_the_project_is_accepted() {
    let root = std::env::temp_dir().join(format!("dawsha-chat-{}", std::process::id()));
    let project = root.join("project");
    let picked = root.join("picked elsewhere");
    std::fs::create_dir_all(&project).expect("project temp folder should exist");
    std::fs::create_dir_all(&picked).expect("picked temp folder should exist");
    let path = picked.join("picture.png");
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("valid png should be encoded");
    std::fs::write(&path, png.into_inner()).expect("test image should be written");

    let attachment =
        dawsha_desktop::app::chat::check_image_attachment(&project.to_string_lossy(), &path)
            .expect("a user-picked image outside the project should be accepted");
    let resolved = path.canonicalize().expect("image exists");
    let canonical = resolved.to_string_lossy();
    let plain = canonical.strip_prefix(r"\\?\").unwrap_or(&canonical);
    assert_eq!(attachment.path, plain);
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
fn a_transcript_image_is_shown_and_its_actions_are_reachable_in_chat() {
    let mut app = app_with(&[(1, "cmd.exe /k claude")]);
    app.layout = Layout::Chat;
    app.chat.start(FIRST, Kind::Claude);
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .expect("png should encode");
    let image_bytes: std::sync::Arc<[u8]> = encoded.into_inner().into();
    let prepared = dawsha_desktop::chat::prepare_chat_images(
        &[Turn {
            role: "user".into(),
            text: "What is in this picture?".into(),
            image_data: vec![std::sync::Arc::clone(&image_bytes)],
            image_paths: Vec::new(),
            image_errors: Vec::new(),
            ..Turn::default()
        }],
        &std::collections::HashMap::new(),
    );
    let _ = update(
        &mut app,
        Msg::ChatRead(
            FIRST,
            Ok(dawsha_desktop::chat_log::LogRead {
                plan: Default::default(),
                turns: vec![Turn {
                    role: "user".into(),
                    text: "What is in this picture?".into(),
                    image_data: vec![image_bytes],
                    image_paths: Vec::new(),
                    image_errors: Vec::new(),
                    ..Turn::default()
                }],
                handovers: 0,
                todo: None,
                ask: None,
                background: Vec::new(),
                images: prepared,
                image_start: 0,
            }),
        ),
    );
    let rows = app.chat.rows();
    assert_eq!(rows[0].images.len(), 1);
    assert_eq!(rows[0].session, Some(FIRST));
    assert_eq!(rows[0].turn_index, Some(0));
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let cached = app.chat.image_cache(FIRST);
    let refreshed =
        dawsha_desktop::chat::prepare_chat_images(&app.chat.stretches[0].turns, &cached);
    assert_eq!(refreshed[0].3, rows[0].images[0]);
    let _ = update(&mut app, Msg::ChatLightboxOpen(FIRST, 0, 0));
    assert!(app.chat.lightbox.is_some());
    {
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
    }
    let _ = update(&mut app, Msg::ChatLightboxClose);
    assert!(app.chat.lightbox.is_none());
    let folder = std::env::temp_dir().join(format!("dawsha-chat-save-{}", std::process::id()));
    let bytes = app
        .chat
        .image_bytes(FIRST, 0, 0)
        .expect("the transcript image stays available for actions");
    let saved = dawsha_desktop::chat_image_action::save_image(&folder, &bytes)
        .expect("the transcript image should save under the supplied temp folder");
    let repeated = dawsha_desktop::chat_image_action::save_image(&folder, &bytes)
        .expect("the same image should reuse its content-named file");
    assert_eq!(saved, repeated);
    assert_eq!(
        std::fs::read(&saved).expect("saved image should be readable"),
        bytes.as_ref()
    );
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_chat_relay_keeps_one_storage_id_across_agent_switches() {
    let mut app = app_with(&[(1, "cmd.exe /k claude"), (2, "cmd.exe /k codex")]);
    app.chat.start(FIRST, Kind::Claude);
    let relay = app.chat.relay_id.clone();
    app.chat
        .switch(SECOND, Kind::Codex, 0, "Switched to Codex".into());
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
