use super::{answered, list, Phase, RestoreMsg};
use crate::app::{apply, load_saved_panes, update, App, Layout, Msg};
use crate::care::{Mine, Tag};
use crate::pane::Kind;
use crate::restore::{self, Saved, SavedPane};
use crate::settings::Settings;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("dawsha-panes-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("temp folder");
    folder
}

fn text(folder: &std::path::Path) -> String {
    folder.to_string_lossy().into_owned()
}

fn pane(kind: Kind, folder: &str, session: u64, tab: (usize, bool), rank: u32) -> SavedPane {
    SavedPane {
        handed: false,
        capped: false,
        account: None,
        place: None,
        kind,
        folder: folder.to_string(),
        session: Some((session, 100 * session)),
        conversation: None,
        name: None,
        tag: None,
        starred: false,
        tab: Some(tab),
        chat: false,
        of_run: false,
        rank: Some(rank),
    }
}

/// Two tabs in one pane, two sessions of one agent and folder, one without a conversation.
fn four() -> Saved {
    let (a, b) = (text(&temp("a")), text(&temp("b")));
    let mut first = pane(Kind::Claude, &a, 11, (0, false), 2);
    first.conversation = Some("aaa".into());
    first.starred = true;
    let mut shell = pane(Kind::Shell, &a, 12, (0, true), 3);
    shell.name = Some("build".into());
    shell.tag = Some(Tag::Bug.id().into());
    let new = pane(Kind::Claude, &a, 13, (1, true), 1);
    let mut codex = pane(Kind::Codex, &b, 14, (2, true), 4);
    codex.conversation = Some("ccc".into());
    codex.chat = true;
    Saved {
        panes: vec![first, shell, new, codex],
        focus: 2,
        view: Some("focus".into()),
        large: Some(3),
        ..Saved::default()
    }
}

fn pinned_key() -> String {
    crate::app::files::scm::baseline_key(SessionId(14), 1400)
}

fn open(saved: &Saved, name: &str) -> App {
    let file = temp(name).join("open-panes.json");
    std::fs::write(&file, restore::encode(saved)).expect("saved panes");
    let mut settings = Settings::default();
    let mine = Mine {
        pinned: true,
        ..Mine::default()
    };
    settings.care.set_mine(&pinned_key(), &mine);
    let mut app = App::new(None, String::new(), settings);
    app.restore.mcp_settled = true;
    app.restore.http_settled = true;
    app.session_tools.settled = true;
    load_saved_panes(&mut app, file);
    app
}

fn announce(app: &mut App, session: u64, started_at: u64, command: &str, folder: &str) {
    let session = SessionId(session);
    apply(
        app,
        Message::Info {
            session,
            command: command.into(),
        },
    );
    apply(
        app,
        Message::Started {
            session,
            pid: 1,
            started_at,
            cwd: folder.into(),
        },
    );
    apply(
        app,
        Message::Snapshot(Snapshot {
            session,
            generation: 1,
            seq: 0,
            cols: 80,
            rows: 24,
            lines: Vec::new(),
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
}

fn command(kind: Kind) -> &'static str {
    match kind {
        Kind::Shell => "pwsh.exe",
        Kind::Codex => "codex",
        _ => "claude",
    }
}

/// The list without what a new run changes: session ids, and the numbers the tab groups go by.
fn setup(mut saved: Saved) -> Saved {
    let mut groups = Vec::new();
    for pane in &mut saved.panes {
        pane.session = None;
        pane.tab = pane.tab.map(|(at, front)| {
            if !groups.contains(&at) {
                groups.push(at);
            }
            (groups.iter().position(|g| *g == at).unwrap(), front)
        });
    }
    saved.failures = 0;
    saved
}

#[derive(Default)]
struct Run {
    /// Saved panes the supervisor still has.
    alive: Vec<usize>,
    /// A saved pane whose folder is gone.
    missing: Option<usize>,
}

fn restore_run(run: &Run, order: &[usize], name: &str) {
    let mut saved = four();
    if let Some(gone) = run.missing {
        saved.panes[gone].folder = text(&temp("a").join("gone"));
    }
    let expected = setup(saved.clone());
    let case = format!("{name}, alive {:?}, order {order:?}", run.alive);
    let mut app = open(&saved, name);
    for &i in order.iter().filter(|i| run.alive.contains(i)) {
        let pane = &saved.panes[i];
        let (id, at) = pane.session.unwrap();
        announce(&mut app, id, at, command(pane.kind), &pane.folder);
    }
    let _ = answered(&mut app, true);
    if app.restore.phase == Phase::Checking {
        assert_eq!(setup(list::current(&app)), expected, "checking: {case}");
        let checked = app
            .restore
            .wanted
            .iter()
            .map(|(place, pane)| {
                let folder = restore::usable_folder(&pane.folder);
                (*place, pane.clone(), folder, false)
            })
            .collect();
        let _ = update(&mut app, Msg::Restore(RestoreMsg::Checked(checked)));
    }
    let asked: Vec<(u64, String)> = app
        .unsent
        .iter()
        .filter_map(|message| match message {
            Message::SpawnAsk {
                request,
                program,
                args,
                ..
            } => Some((*request, format!("{program} {}", args.join(" ")))),
            _ => None,
        })
        .collect();
    for &i in order {
        let Some((n, (request, _))) = asked
            .iter()
            .enumerate()
            .find(|(_, (request, _))| app.restore.asked.get(request).is_some_and(|a| a.0 == i))
        else {
            continue;
        };
        // New ids follow the order of the asks, whatever order the answers come in.
        let id = 20 + n as u64;
        let (request, kind) = (*request, saved.panes[i].kind);
        apply(
            &mut app,
            Message::SpawnAskResult {
                request,
                session: Some(SessionId(id)),
            },
        );
        let line = match &saved.panes[i].conversation {
            Some(conversation) => format!("{} -r {conversation}", command(kind)),
            None => command(kind).to_string(),
        };
        announce(&mut app, id, 5000 + id, &line, &saved.panes[i].folder);
        assert_eq!(setup(list::current(&app)), expected, "{i} arrived: {case}");
    }
    assert_eq!(app.restore.phase, Phase::Done, "{case}");
    assert_eq!(setup(list::current(&app)), expected, "{case}");
    let names: Vec<&str> = app.panes.iter().map(|pane| pane.name.as_str()).collect();
    let expected_names = ["Claude Code 2", "build", "Claude Code", Kind::Codex.label()];
    assert_eq!(names, expected_names, "{case}");
    assert_eq!(app.layout, Layout::Focus, "{case}");
    assert_eq!(app.focused, 2, "{case}");
    assert_eq!(app.large_pane(), 3, "{case}");
    assert!(app.panes[3].mine.pinned, "pin lost: {case}");
}

fn orders() -> Vec<Vec<usize>> {
    let mut found = vec![Vec::new()];
    for next in 0..4 {
        found = found
            .into_iter()
            .flat_map(|order: Vec<usize>| {
                (0..=order.len()).map(move |at| {
                    let mut order = order.clone();
                    order.insert(at, next);
                    order
                })
            })
            .collect();
    }
    found
}

#[test]
fn the_setup_comes_back_in_every_arrival_order() {
    let runs = [
        (
            "reattach",
            Run {
                alive: vec![0, 1, 2, 3],
                missing: None,
            },
        ),
        ("resume", Run::default()),
        (
            "mixed",
            Run {
                alive: vec![1, 3],
                missing: None,
            },
        ),
        (
            "missing",
            Run {
                alive: vec![0],
                missing: Some(2),
            },
        ),
    ];
    let orders = orders();
    assert_eq!(orders.len(), 24);
    for (name, run) in runs {
        for order in &orders {
            restore_run(&run, order, name);
        }
    }
}

#[test]
fn a_session_opened_while_restoring_takes_no_saved_place() {
    let saved = four();
    let mut app = open(&saved, "outside");
    let _ = answered(&mut app, true);
    announce(&mut app, 50, 9000, "claude", &saved.panes[2].folder);
    let checked = app
        .restore
        .wanted
        .iter()
        .map(|(place, pane)| (*place, pane.clone(), Some(pane.folder.clone()), false))
        .collect();
    let _ = update(&mut app, Msg::Restore(RestoreMsg::Checked(checked)));
    assert_eq!(app.restore.asked.len(), 4);
    assert_eq!(list::current(&app).panes.len(), 5);
}

#[test]
fn a_session_of_an_open_run_is_left_to_the_run() {
    let mut saved = four();
    saved.panes[0].of_run = true;
    let mut app = open(&saved, "of-run");
    let _ = answered(&mut app, true);
    let wanted: Vec<_> = app.restore.wanted.iter().map(|(place, _)| *place).collect();
    assert_eq!(wanted, [1, 2, 3]);
}

#[test]
fn panes_left_out_of_a_restore_keep_their_places() {
    let mut saved = four();
    saved.failures = restore::FAILURES_MAX;
    let mut app = open(&saved, "skipped");
    for i in [3, 1] {
        let pane = &saved.panes[i];
        let (id, at) = pane.session.unwrap();
        announce(&mut app, id, at, command(pane.kind), &pane.folder);
    }
    let _ = answered(&mut app, true);
    assert!(app.restore.skipped);
    let kept = setup(list::current(&app)).panes;
    assert_eq!(kept, setup(saved).panes);
}

#[test]
fn dragged_sizes_are_written_when_let_go() {
    let file = temp("sizes").join("settings.json");
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = Some(file.clone());
    app.window = iced::Size::new(2400.0, 1400.0);
    announce(&mut app, 1, 100, "claude", "");
    announce(&mut app, 2, 200, "claude", "");
    use crate::app::gutters::GutterMsg;
    use crate::app::sessions::SessionsMsg;
    for message in [
        Msg::Gutter(GutterMsg::Start(crate::splits::Axis::Cols, 0)),
        Msg::Gutter(GutterMsg::Drag(80.0)),
        Msg::Gutter(GutterMsg::End),
    ] {
        let _ = update(&mut app, message);
    }
    assert!(
        app.gutters.focused.is_none(),
        "a drag leaves the arrow keys to the terminal"
    );
    let written = std::fs::read_to_string(&file).expect("the sizes were not written");
    assert!(written.contains("splits"), "{written}");
    let (_, warnings) = crate::settings::parse(&written);
    assert!(warnings.is_empty(), "{warnings:?}");
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::ResizeStart));
    crate::app::sessions::resize_to(&mut app, 900.0);
    crate::app::sessions::resize_to(&mut app, 850.0);
    let _ = update(&mut app, Msg::Sessions(SessionsMsg::ResizeEnd));
    let written = std::fs::read_to_string(&file).expect("settings");
    let width = app.settings.sessions.panel_width;
    assert!(
        written.contains(&format!("\"width\":{width}"))
            || written.contains(&format!("\"width\": {width}")),
        "{written}"
    );
}

#[test]
fn a_session_found_again_keeps_the_project_it_was_launched_in() {
    let mut saved = four();
    let at = |name: &str| PathBuf::from(format!("C:/launched/{name}"));
    let launched = dawsha_knowledge::place::Place {
        key: "c:/launched/shop".into(),
        root: at("shop"),
        checkout: at("shop-wt"),
    };
    saved.panes[0].place = Some(launched.clone());
    let folder = saved.panes[0].folder.clone();
    let mut app = open(&saved, "launched");
    app.knowledge.folder = Some(temp("launched-facts"));
    announce(&mut app, 11, 1100, command(Kind::Claude), &folder);
    assert_ne!(app.panes[0].place.as_ref(), Some(&launched));
    let _ = answered(&mut app, true);
    assert_eq!(app.panes[0].place.as_ref(), Some(&launched));
}

#[test]
fn a_handed_on_chat_stays_capped_over_a_rename_and_a_restart() {
    let mut app = App::new(None, String::new(), Settings::default());
    for session in [1, 2] {
        let snapshot = Snapshot {
            session: SessionId(session),
            generation: 0,
            seq: 0,
            cols: 80,
            rows: 24,
            lines: Vec::new(),
            styles: Vec::new(),
            cursor: Cursor { row: 0, col: 0 },
        };
        app.panes
            .push(crate::pane::Pane::new(snapshot, Kind::Claude));
    }
    app.panes[0].handed = true;
    let chat = app.chat.ensure(SessionId(1));
    chat.start(SessionId(1), Kind::Claude);
    crate::app::chat_switch::renamed(&mut app, SessionId(1), SessionId(2));
    app.panes.remove(0);
    app.chat.select(Some(SessionId(2)));
    assert!(crate::app::chat_switch::capped_chat(&app));

    let file = temp("capped").join("open-panes.json");
    let kept = restore::encode(&list::current(&app));
    for text in [
        kept.clone(),
        kept.replace("\"capped\":true", "\"capped\":\"?\""),
    ] {
        std::fs::write(&file, text).expect("saved panes");
        let restore::Loaded::Saved(saved) = restore::load(&file) else {
            panic!("the list is readable");
        };
        assert!(saved.panes[0].handed && saved.panes[0].capped);
    }
}
