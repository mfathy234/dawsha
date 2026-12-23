//! A message Dawsha kept gets its restore point when it is really sent, and only then.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::turns::TurnMsg;
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_supervisor::pane_env::Launch;
use iced::futures::StreamExt;

const SESSION: SessionId = SessionId(1);

fn app_in(folder: &std::path::Path) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply(
        &mut app,
        Message::Info {
            session: SESSION,
            command: "claude".into(),
        },
    );
    apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session: SESSION,
            generation: 1,
            seq: 1,
            cols: 100,
            rows: 1,
            lines: vec!["> ".into()],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    let _ = update(&mut app, Msg::SetLayout(Layout::Chat));
    app.panes[0].agent_session = Some("conversation-queued".into());
    app.panes[0].launch = Some(Launch {
        pid: 1,
        started_at: 1,
        cwd: folder.display().to_string(),
    });
    app
}

fn snapshots(task: iced::Task<Msg>) -> usize {
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return 0;
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(
        stream
            .filter(|action| {
                // A chat's own messages come back wrapped with its session.
                let mut message = match action {
                    iced_runtime::Action::Output(message) => Some(message),
                    _ => None,
                };
                while let Some(Msg::PaneChat(_, inner)) = message {
                    message = Some(inner);
                }
                let taken = matches!(message, Some(Msg::Turn(TurnMsg::Snapshot(Ok(())))));
                async move { taken }
            })
            .count(),
    )
}

#[test]
fn a_queued_message_takes_one_snapshot_and_a_removed_one_takes_none() {
    let folder = std::env::temp_dir().join(format!("dawsha-queued-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let git = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&folder)
        .status()
        .expect("git");
    assert!(git.success());

    let mut app = app_in(&folder);
    app.chat.compose.queue(SESSION, "first".into(), None);
    app.chat.compose.queue(SESSION, "removed".into(), None);
    let removed = app.chat.compose.pending[1].id;
    app.chat.compose.take_back(removed, "");

    let sent = update(&mut app, Msg::Tick);
    assert!(app.chat.compose.pending.is_empty());
    assert_eq!(snapshots(sent), 1);
    assert_eq!(snapshots(update(&mut app, Msg::Tick)), 0);
    let _ = std::fs::remove_dir_all(folder);
}
