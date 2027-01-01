//! Dawsha: terminal panes for shells and coding agents, drawn from a supervisor
//! process that keeps sessions alive when this window closes.
#![windows_subsystem = "windows"]

use dawsha_desktop::app::{autostart_indexes, load_settings, update, App, Msg};
use dawsha_desktop::link::Link;
use dawsha_desktop::single::{self, Ask, Claim};
use dawsha_desktop::ui::motion::{set_reduced, system_reduced_motion};
use dawsha_desktop::view::view;
use dawsha_desktop::{redraw, wake};
use iced::{keyboard, time, window, Size, Subscription, Task};
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;
use std::time::Duration;

/// What later starts hand to this window, taken once by `boot`.
static HANDOVER: Mutex<Option<Receiver<Vec<Ask>>>> = Mutex::new(None);

fn arguments() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

fn working_folder() -> String {
    std::env::current_dir()
        .map(|folder| folder.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn boot() -> (App, Task<Msg>) {
    set_reduced(system_reduced_motion());
    dawsha_desktop::ui::focus::set_high_contrast(dawsha_winsafe::high_contrast());
    let cli_name = dawsha_cli::pipe_name();
    let (cli_sender, cli_receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = dawsha_cli::serve(&cli_name, move |request| {
            match dawsha_cli::parse(&request.args, &request.cwd) {
                Ok(dawsha_cli::CliCommand::Help) => dawsha_cli::Reply {
                    ok: true,
                    exit: 0,
                    out: dawsha_cli::HELP_TEXT.into(),
                },
                Ok(dawsha_cli::CliCommand::Version) => dawsha_cli::Reply {
                    ok: true,
                    exit: 0,
                    out: format!("Dawsha {}", env!("CARGO_PKG_VERSION")),
                },
                _ => {
                    let (reply, receiver) = std::sync::mpsc::channel();
                    if cli_sender.send((request, reply)).is_err() {
                        return dawsha_cli::Reply {
                            ok: false,
                            exit: 1,
                            out: "dawsha: the window is unavailable.".into(),
                        };
                    }
                    wake::now();
                    match receiver.recv() {
                        Ok(reply) => reply,
                        Err(_) => dawsha_cli::Reply {
                            ok: false,
                            exit: 1,
                            out: "dawsha: the window did not answer.".into(),
                        },
                    }
                }
            }
        });
    });
    std::thread::spawn(|| {
        if let Some(at) = dawsha_desktop::bridge::locations() {
            dawsha_status::refresh_bridge(&at);
        }
    });
    let resumed = dawsha_desktop::app::resume_data_import(&dawsha_supervisor::paths::data_dir());
    let (mut settings, warnings) = load_settings();
    let may_save = !dawsha_desktop::app::settings_are_locked(&warnings);
    let (link, mut status) = match Link::open() {
        Ok(link) => (Some(link), String::new()),
        Err(e) => (None, format!("Could not reach the session supervisor: {e}")),
    };
    if status.is_empty() {
        status = warnings
            .iter()
            .map(|w| format!("settings.json: {w}."))
            .collect::<Vec<_>>()
            .join(" ");
    }
    if let Some(resumed) = resumed.filter(|_| status.is_empty()) {
        status = resumed;
    }
    #[cfg(windows)]
    let tray_ready = match dawsha_desktop::tray::install() {
        Ok(()) => true,
        Err(e) => {
            if status.is_empty() {
                status = e;
            }
            false
        }
    };
    #[cfg(not(windows))]
    let tray_ready = false;
    let pending = std::env::var("DAWSHA_NATIVE_AUTOSTART")
        .map(|l| autostart_indexes(&l))
        .unwrap_or_default();
    let start_hidden = tray_ready
        && settings.close_behavior == dawsha_system::CloseBehavior::Tray
        && std::env::args().any(|argument| argument == "--hidden");
    let mut starts = Vec::new();
    // DAWSHA_NATIVE_PANEL=accounts|usage|skills|session opens the side panel on that tab at start
    // (for screenshots and demos).
    if let Some(tab) = std::env::var("DAWSHA_NATIVE_PANEL")
        .ok()
        .and_then(|t| dawsha_desktop::panel::PanelTab::from_name(&t))
    {
        starts.push(Msg::SelectTab(tab));
    }
    // DAWSHA_NATIVE_FOLDER=<path> starts in that folder (for screenshots and demos).
    if let Ok(folder) = std::env::var("DAWSHA_NATIVE_FOLDER") {
        if !folder.trim().is_empty() {
            starts.push(Msg::UseFolder(folder));
        }
    }
    if settings.home_layout.opens_at_start(
        !settings.recent_folders.is_empty(),
        std::env::var("DAWSHA_HOME_ON_START").ok().as_deref(),
    ) {
        starts.push(Msg::SetLayout(dawsha_desktop::app::Layout::Home));
    }
    // DAWSHA_NATIVE_LAYOUT=home|missions|services|delivery|chat|focus|grid|files opens that layout at start.
    if let Some(layout) = std::env::var("DAWSHA_NATIVE_LAYOUT")
        .ok()
        .and_then(|name| dawsha_desktop::app::Layout::from_name(&name))
    {
        starts.push(Msg::SetLayout(layout));
    }
    starts.extend(demo_starts());
    // DAWSHA_ORCH_EXAMPLE=<state> shows a made-up run of the Orchestrator, to photograph its screens (debug builds).
    #[cfg(debug_assertions)]
    if let Ok(kind) = std::env::var("DAWSHA_ORCH_EXAMPLE") {
        starts.push(Msg::OrchUi(dawsha_desktop::orch::OrchUiMsg::Example(kind)));
    }
    let greets = dawsha_desktop::old_app::take_greeting() && warnings.is_empty();
    if greets {
        starts.push(Msg::DataImport(Box::new(
            dawsha_desktop::data_import::ImportMsg::Greet,
        )));
    } else if dawsha_desktop::app::start_flow::first_run(&settings, &warnings) {
        // Only with no settings file yet: whoever has saved settings keeps every page.
        if !dawsha_desktop::app::settings_path().exists() {
            settings.pages = dawsha_desktop::page_bar::PagePrefs::first_run();
        }
        starts.push(Msg::StartUi(
            dawsha_desktop::app::start_flow::StartMsg::FirstRun,
        ));
    }
    // The installed copy takes Dawsha 1's place; any other copy only looks and leaves it.
    starts.push(Msg::DataImport(Box::new(
        dawsha_desktop::data_import::ImportMsg::Tidy,
    )));
    let (main, opened) = window::open(window::Settings {
        size: Size::new(1280.0, 800.0),
        // Shown once its title bar is settled, below.
        visible: false,
        min_size: Some(Size::new(960.0, 600.0)),
        exit_on_close_request: false,
        icon: dawsha_desktop::app_icon::window_icon(),
        ..window::Settings::default()
    });
    let mut app = App::new(link, status, settings);
    let (remote_bridge, remote_receiver) = dawsha_desktop::remote::RemoteBridge::new();
    let (remote_command_sender, remote_status_receiver, remote_cancel_generation) =
        dawsha_desktop::remote_service::spawn_worker_controlled(
            dawsha_supervisor::paths::data_dir(),
            remote_bridge.clone(),
            Box::<dawsha_desktop::tunnel::CloudflaredTunnel>::default(),
            app.remote_permissions.clone(),
        );
    let _ = remote_command_sender.send(dawsha_desktop::remote_service::RemoteCommand::SetPinEmail(
        app.settings.remote_pin_email.clone(),
    ));
    if remote_command_sender
        .send(
            dawsha_desktop::remote_service::RemoteCommand::SetAutoReconnect(
                app.settings.remote_auto_reconnect,
            ),
        )
        .is_err()
    {
        app.remote_status = "The remote access service is unavailable.".to_owned();
    }
    app.remote_bridge = Some(remote_bridge);
    app.remote_receiver = Some(remote_receiver);
    app.remote_command_sender = Some(remote_command_sender);
    app.remote_status_receiver = Some(remote_status_receiver);
    app.remote_cancel_generation = Some(remote_cancel_generation);
    app.tray_ready = tray_ready;
    app.awake.power = Some(Box::<dawsha_winsafe::SystemPowerSource>::default());
    app.old_app = dawsha_desktop::old_app::installed_name();
    set_reduced(app.reduced_motion);
    app.window_visible = !start_hidden;
    app.window_is_focused = !start_hidden;
    app.cli_receiver = Some(cli_receiver);
    app.settings_file = may_save.then(dawsha_desktop::app::settings_path);
    app.layouts.store = Some(std::sync::Arc::new(std::sync::Mutex::new(
        dawsha_store::layout_snapshots::LayoutSnapshotStore::new(
            dawsha_supervisor::paths::data_dir().join("layout-snapshots.json"),
        ),
    )));
    app.notification_folder = Some(dawsha_supervisor::paths::data_dir());
    app.chat_search.folder = Some(dawsha_supervisor::paths::data_dir().join("chat-search"));
    app.knowledge.folder = Some(dawsha_supervisor::paths::data_dir().join("knowledge"));
    app.knowledge.home = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from);
    let orchestrator = dawsha_supervisor::paths::data_dir().join("orchestrator");
    app.inbox_held.open(orchestrator.join("inbox.json"));
    app.slow.data = Some(dawsha_supervisor::paths::data_dir());
    app.slow.claude_cache = std::env::var_os("LOCALAPPDATA").map(|local| {
        std::path::PathBuf::from(local)
            .join("claude-cli-nodejs")
            .join("Cache")
    });
    app.pending_autostart = pending;
    app.main_window = Some(main);
    app.sessions.opener = Some(dawsha_desktop::external::open_web_url);
    let asked_light = dawsha_desktop::graphics::prefer_light();
    let opened = opened.map(move |_| {
        if asked_light {
            dawsha_desktop::graphics::chosen();
        }
    });
    let settled = dawsha_desktop::app::title_bar::open(&mut app, main, !start_hidden);
    let mut tasks = std::iter::once(opened.discard().chain(settled))
        .chain(starts.into_iter().map(Task::done))
        .collect::<Vec<_>>();
    tasks.push(dawsha_desktop::app::prepare_mcp(&app));
    app.handover = HANDOVER.lock().ok().and_then(|mut held| held.take());
    app.jump_folders = Some(vec![String::new()]);
    dawsha_desktop::app::load_saved_panes(
        &mut app,
        dawsha_supervisor::paths::data_dir().join("open-panes.json"),
    );
    let asked: Vec<Ask> = single::asks(&arguments(), &working_folder())
        .into_iter()
        .filter(|ask| *ask != Ask::Show)
        .collect();
    if !asked.is_empty() {
        tasks.push(Task::done(Msg::Handover(asked)));
    }
    tasks.push(dawsha_desktop::app::http::agents::prepare());
    tasks.push(dawsha_desktop::app::session_tools::prepare());
    tasks.push(dawsha_desktop::app::orchestrator::prepare());
    tasks.push(dawsha_desktop::app::background::restore(&mut app));
    tasks.push(dawsha_desktop::work::perform(
        async { dawsha_desktop::app::race::load() },
        |records| Msg::Race(dawsha_desktop::app::race::RaceMsg::Loaded(records)),
    ));
    tasks.push(dawsha_desktop::app::missions_start(&mut app));
    // A chosen code font sets the terminal cell width, so its metrics are read at start, not only
    // when Settings opens.
    // DAWSHA_NATIVE_SETTINGS=fonts also scrolls Settings to the font rows once it has drawn.
    if std::env::var("DAWSHA_NATIVE_SETTINGS").as_deref() == Ok("fonts") {
        tasks.push(dawsha_desktop::work::perform(
            tokio::time::sleep(std::time::Duration::from_millis(800)),
            |()| Msg::SettingsScroll(480.0),
        ));
    }
    if app.settings.code_font.is_some() {
        app.font_families_loading = true;
        tasks.push(dawsha_desktop::work::perform(
            async { dawsha_desktop::font_list::load_system_families() },
            Msg::FontsLoaded,
        ));
    }
    (app, Task::batch(tasks))
}

/// One message, and the windows it changed handed to the toolkit.
fn step(app: &mut App, message: Msg) -> Task<Msg> {
    let task = update(app, message);
    redraw::publish(app);
    task
}

fn framed(app: &App, window: window::Id) -> iced::Element<'_, Msg> {
    if app.main_window == Some(window) && app.main_sleeps() {
        return dawsha_desktop::ui::asleep(Msg::MainMinimized(false));
    }
    dawsha_desktop::ui::frame_limit(view(app, window))
}

fn subscription(app: &App) -> Subscription<Msg> {
    wake::set_dragging(app.drags_pointer());
    wake::set_away(!app.window_is_focused);
    let mut parts = vec![
        time::every(wake::pace(app)).map(|_| Msg::Tick),
        Subscription::run_with(wake::seen(app), wake::arrivals).map(|()| Msg::Tick),
        Subscription::run_with(wake::reads_every_frame(app), wake::output).map(|()| Msg::Output),
        iced::event::listen_raw(|event, _status, _window| {
            if let iced::Event::Window(window::Event::RedrawRequested(_)) = event {
                wake::drawn();
            }
            None
        }),
        keys(app),
        iced::event::listen_with(|event, _status, id| match event {
            iced::Event::Window(window::Event::Moved(to)) => {
                wake::window_moved(id, to).then_some(Msg::Window(id, window::Event::Moved(to)))
            }
            iced::Event::Window(event) => Some(Msg::Window(id, event)),
            _ => None,
        }),
        away_subscription(),
        time::every(Duration::from_secs(5)).map(|_| Msg::TaskbarPoll),
    ];
    parts.extend(app.debug_subscription());
    // Command+Q closes the main window, so quitting saves and asks as the close button does.
    #[cfg(target_os = "macos")]
    if let Some(main) = app.main_window {
        let quits = iced::event::listen_with(|event, _status, _window| match event {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                repeat: false,
                ..
            }) => {
                let latin = dawsha_desktop::input::latin(&key, physical_key);
                (modifiers.logo() && latin == Some('q')).then_some(())
            }
            _ => None,
        });
        parts.push(
            quits
                .with(main)
                .map(|(main, ())| Msg::Window(main, window::Event::CloseRequested)),
        );
    }
    if app.layout == dawsha_desktop::app::Layout::Files {
        parts.push(iced::event::listen_with(
            |event, _status, _window| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    wake::pointer_moved(position);
                    wake::dragging().then_some(Msg::CursorMoved(position))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => Some(Msg::Files(dawsha_desktop::files_ui::FilesMsg::DragEnd)),
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
                    iced::mouse::Button::Left,
                )) => Some(Msg::Files(dawsha_desktop::files_ui::FilesMsg::TabPress)),
                _ => None,
            },
        ));
    }
    if app.recording_replay.as_ref().is_some_and(|r| r.playing) {
        parts.push(window::frames().map(|_| Msg::Tick));
    }
    #[cfg(windows)]
    if app.settings.snap_window {
        parts.push(Subscription::run_with(
            (
                app.settings.snap_window,
                app.settings.snap_window_key.clone(),
            ),
            snap_events,
        ));
    }
    if app.day_play.moving() {
        parts
            .push(window::frames().map(|at| Msg::Day(dawsha_desktop::app::day::DayMsg::Frame(at))));
    }
    if app.browser.open || app.browser.opening {
        parts.push(Subscription::run(browser_events));
    }
    Subscription::batch(parts)
}

#[cfg(windows)]
fn snap_events(config: &(bool, String)) -> impl iced::futures::Stream<Item = Msg> {
    let shortcut = config.1.clone();
    iced::stream::channel(8, async move |mut output| {
        use iced::futures::SinkExt;
        let parsed = match dawsha_desktop::snap::parse_shortcut(&shortcut) {
            Ok(parsed) => parsed,
            Err(error) => {
                let _ = output.send(Msg::SnapShortcutError(error.into())).await;
                return;
            }
        };
        let (hotkey, presses) =
            match dawsha_winsafe::snap::Hotkey::register(parsed.modifiers, parsed.key) {
                Ok(registered) => registered,
                Err(error) => {
                    let _ = output.send(Msg::SnapShortcutError(error)).await;
                    return;
                }
            };
        let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            let _hotkey = hotkey;
            loop {
                match presses.recv_timeout(Duration::from_millis(100)) {
                    Ok(()) if send.send(()).is_ok() => {}
                    Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) if send.is_closed() => break,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
        while receive.recv().await.is_some() {
            if output.send(Msg::SnapWindow).await.is_err() {
                break;
            }
        }
    })
}

fn browser_events() -> impl iced::futures::Stream<Item = Msg> {
    iced::stream::channel(64, async |mut output| {
        use iced::futures::SinkExt;
        let mut events = dawsha_browser::event_sender().subscribe();
        loop {
            match events.recv().await {
                Ok((id, event)) => {
                    let message =
                        Msg::Browser(dawsha_desktop::browser_ui::BrowserMsg::Event(id, event));
                    if output.send(message).await.is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}

fn away_subscription() -> Subscription<Msg> {
    Subscription::run(|| {
        iced::futures::stream::unfold(
            dawsha_winsafe::SystemPresenceSource::default(),
            |mut source| async move {
                tokio::time::sleep(Duration::from_secs(5)).await;
                match tokio::task::spawn_blocking(move || {
                    let facts = dawsha_winsafe::PresenceSource::read(&mut source);
                    (source, facts)
                })
                .await
                {
                    Ok((source, Ok(facts))) => Some((
                        Msg::AwayPoll(dawsha_system::away::AwayFacts {
                            window_focused: false,
                            locked: facts.locked,
                            suspended: facts.suspended,
                            idle_seconds: facts.idle_seconds,
                        }),
                        source,
                    )),
                    Ok((source, Err(error))) => Some((Msg::AwayPollError(error), source)),
                    Err(_) => Some((
                        Msg::AwayPollError("The presence check could not finish.".into()),
                        dawsha_winsafe::SystemPresenceSource::default(),
                    )),
                }
            },
        )
    })
}

fn title(app: &App, window: window::Id) -> String {
    if Some(window) == app.mini_window {
        "Dawsha Mini".into()
    } else {
        match dawsha_desktop::app::taskbar::badge_count(app.waiting) {
            0 => "Dawsha".into(),
            count => format!("({count}) Dawsha"),
        }
    }
}

/// Key presses no widget used; while the palette is open or a shortcut is recorded, every one.
fn keys(app: &App) -> Subscription<Msg> {
    // A focused field keeps Escape to itself; the rename row and the care dialogs must still see it.
    let field = app.sidebar.care.renaming.is_some()
        || app.sidebar.care.dialog.is_some()
        || app.sidebar.project_care.dialog.is_some()
        || app.when_done.dialog.is_some()
        || app.show_resume
        || app.start.new.is_some()
        || app.start.chat.is_some()
        || app.start.tour.is_some();
    if app.keyboard.wants_all_keys() || field {
        iced::event::listen_with(|event, status, _| match event {
            iced::Event::Keyboard(event) => {
                // Enter or Space that pressed a focused button is not also the dialog's.
                let used = status == iced::event::Status::Captured
                    && dawsha_desktop::ui::focus::took_key();
                (!used).then(|| Msg::Key(dawsha_desktop::input::meant(event)))
            }
            _ => None,
        })
    } else if app.drawing.open.is_some() {
        // A focused field keeps its own keys; Escape still reaches the drawing.
        iced::event::listen_with(|event, status, _| match event {
            iced::Event::Keyboard(event) => {
                let escape = matches!(
                    event,
                    keyboard::Event::KeyPressed {
                        key: keyboard::Key::Named(keyboard::key::Named::Escape),
                        ..
                    }
                );
                (status == iced::event::Status::Ignored || escape)
                    .then(|| Msg::Key(dawsha_desktop::input::meant(event)))
            }
            _ => None,
        })
    } else {
        keyboard::listen().map(|event| Msg::Key(dawsha_desktop::input::meant(event)))
    }
}

fn theme(app: &App, _window: window::Id) -> iced::Theme {
    match app.settings.theme.is_light() {
        false => iced::Theme::Dark,
        true => iced::Theme::Light,
    }
}

/// The colour under everything a window draws. Lantern's see-through bars need its own ground there.
fn style(app: &App, theme: &iced::Theme) -> iced::theme::Style {
    let mut style = iced::theme::Base::base(theme);
    if app.settings.theme.is_lantern() {
        style.background_color = dawsha_desktop::theme::palette_of(&app.settings).bg;
    }
    style
}

fn main() -> iced::Result {
    #[cfg(target_os = "macos")]
    dawsha_core::mac_env::init(true);
    let data_dir = dawsha_supervisor::paths::data_dir();
    // A portable copy never falls back to another folder: it says so and stops before touching anything.
    if dawsha_core::portable::root().is_some() {
        if let Err(error) = dawsha_core::portable::check_writable(&data_dir) {
            rfd::MessageDialog::new()
                .set_title("Dawsha")
                .set_description(format!(
                    "Dawsha cannot write to its data folder:\n{}\n{error}\n\nMove the Dawsha folder somewhere you can write to, such as Documents, then start it again.",
                    data_dir.display()
                ))
                .show();
            return Ok(());
        }
    }
    let (sender, receiver) = mpsc::channel();
    let claim = single::claim(
        &single::pipe_name(&data_dir, &dawsha_supervisor::paths::pipe_name()),
        &data_dir.join("window.key"),
        &arguments(),
        &working_folder(),
        move |asks| {
            // A closing window has nobody left to act on it.
            let _ = sender.send(asks);
            wake::now();
        },
    );
    match claim {
        Claim::First => {}
        Claim::Second => return Ok(()),
        Claim::Unanswered => {
            if !arguments().iter().any(|argument| argument == "--hidden") {
                rfd::MessageDialog::new()
                    .set_title("Dawsha")
                    .set_description(
                        dawsha_desktop::system_words::on(
                            "Dawsha is already open but is not answering. Close it in Task Manager, then start it again.",
                            "Dawsha is already open but is not answering. Close it in Activity Monitor, then start it again.",
                        ),
                    )
                    .show();
            }
            return Ok(());
        }
    }
    if let Ok(mut held) = HANDOVER.lock() {
        *held = Some(receiver);
    }
    // Waiting for the screen would hold up both windows, for as long as the slower of two screens takes.
    iced_winit::set_redraw_filter(redraw::take);
    let mut app = iced::daemon(boot, step, framed).settings(iced::Settings {
        vsync: false,
        ..iced::Settings::default()
    });
    for font in dawsha_desktop::ui::fonts::FILES {
        app = app.font(*font);
    }
    app.default_font(dawsha_desktop::ui::fonts::ui())
        .subscription(subscription)
        .title(title)
        .theme(theme)
        .style(style)
        .run()
}

/// Start-up options for screenshots and demos: DAWSHA_NATIVE_THEME=<theme id>,
/// DAWSHA_NATIVE_FILES_MODE=explorer|search|scm|debug|tests|profiler,
/// DAWSHA_NATIVE_OPEN=<project-relative file> and DAWSHA_NATIVE_SETTINGS=1.
fn demo_starts() -> Vec<Msg> {
    use dawsha_desktop::files_ui::{FilesMode, FilesMsg};
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
    let mut starts = Vec::new();
    if let Some(theme) =
        var("DAWSHA_NATIVE_THEME").and_then(|t| dawsha_desktop::settings::Theme::from_id(&t))
    {
        starts.push(Msg::SetTheme(theme));
    }
    let mode = var("DAWSHA_NATIVE_FILES_MODE").and_then(|m| match m.as_str() {
        "explorer" => Some(FilesMode::Explorer),
        "search" => Some(FilesMode::Search),
        "scm" => Some(FilesMode::SourceControl),
        "debug" => Some(FilesMode::Debug),
        "tests" => Some(FilesMode::Tests),
        "profiler" => Some(FilesMode::Profiler),
        _ => None,
    });
    if let Some(path) = var("DAWSHA_NATIVE_OPEN") {
        starts.push(Msg::Files(FilesMsg::Open(path, None)));
    }
    if let Some(mode) = mode {
        starts.push(Msg::Files(FilesMsg::SetMode(mode)));
    }
    if var("DAWSHA_NATIVE_SETTINGS").is_some() {
        starts.push(Msg::ToggleSettings);
    }
    // DAWSHA_NATIVE_DB=<connection> or <connection>/<table>, with the databases layout.
    if let Some(spec) = var("DAWSHA_NATIVE_DB") {
        starts.push(Msg::Databases(dawsha_desktop::app::DbMsg::Demo(spec)));
    }
    starts
}
