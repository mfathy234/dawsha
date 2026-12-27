//! The main window without Windows' title bar: its own buttons, the places it is moved by, and the room both frames
//! keep for them.

use dawsha_core::ids::SessionId;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::title_bar::TitleMsg;
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::appearance::FrameStyle;
use dawsha_desktop::pane::{Kind, Pane};
use dawsha_desktop::settings::{parse, to_json, Settings};
use dawsha_desktop::theme::FRAME_BAR;
use dawsha_system::CloseBehavior;
use iced::advanced::clipboard;
use iced::advanced::renderer::Headless;
use iced::{mouse, window, Event, Pixels, Point, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

const SIZE: Size = Size::new(1440.0, 900.0);

fn app(frame: FrameStyle) -> App {
    let mut settings = Settings::default();
    settings.appearance.frame = frame;
    settings.companion = false;
    let mut app = App::new(None, String::new(), settings);
    app.settings_file = None;
    app.window = SIZE;
    app.main_window = Some(window::Id::unique());
    app.layout = Layout::Home;
    app.title_bar.merged = true;
    app
}

fn with_session(mut app: App) -> App {
    let snapshot = Snapshot {
        session: SessionId(1),
        generation: 1,
        seq: 0,
        cols: 40,
        rows: 4,
        lines: vec![String::new(); 4],
        styles: vec![],
        cursor: Cursor { row: 0, col: 0 },
    };
    app.panes.push(Pane::new(snapshot, Kind::Claude));
    app.layout = Layout::Focus;
    app
}

/// What a click with `button` at `at` sends.
fn click(app: &App, at: Point, button: mouse::Button) -> Vec<Msg> {
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer is available");
    let mut ui = UserInterface::build(
        dawsha_desktop::view::view(app, app.main_window.expect("the main window")),
        SIZE,
        Cache::new(),
        &mut renderer,
    );
    let events = [
        mouse::Event::CursorMoved { position: at },
        mouse::Event::ButtonPressed(button),
        mouse::Event::ButtonReleased(button),
    ];
    let mut sent = Vec::new();
    for event in events {
        let _ = ui.update(
            &[Event::Mouse(event)],
            mouse::Cursor::Available(at),
            &mut renderer,
            &mut clipboard::Null,
            &mut sent,
        );
    }
    sent
}

fn title(app: &App, x: f32, y: f32) -> Option<TitleMsg> {
    click(app, Point::new(x, y), mouse::Button::Left)
        .into_iter()
        .find_map(|message| match message {
            Msg::Title(message) => Some(message),
            _ => None,
        })
}

fn buttons_answer(app: &App) {
    let end = SIZE.width;
    assert!(matches!(title(app, end - 1.0, 1.0), Some(TitleMsg::Close)));
    assert!(matches!(
        title(app, end - 69.0, 20.0),
        Some(TitleMsg::Maximize)
    ));
    assert!(matches!(
        title(app, end - 115.0, 20.0),
        Some(TitleMsg::Minimize)
    ));
}

#[test]
fn the_buttons_stand_at_the_window_s_corner_in_both_frames() {
    for frame in [FrameStyle::TopBar, FrameStyle::Sidebar] {
        buttons_answer(&app(frame));
        buttons_answer(&with_session(app(frame)));
    }
}

#[test]
fn an_open_menu_or_the_settings_never_cover_the_buttons() {
    let mut app = app(FrameStyle::TopBar);
    app.show_new = true;
    buttons_answer(&app);
    app.show_new = false;
    app.show_settings = true;
    buttons_answer(&app);
}

#[test]
fn free_places_of_the_bar_move_the_window_and_its_controls_do_not() {
    let app = app(FrameStyle::TopBar);
    // Above the controls, which are lower than the bar.
    for x in [3.0, 300.0, 700.0, 1100.0] {
        assert!(
            matches!(title(&app, x, 3.0), Some(TitleMsg::Press)),
            "{x} of the bar"
        );
    }
    let right = click(&app, Point::new(700.0, 3.0), mouse::Button::Right);
    assert!(right
        .iter()
        .any(|message| matches!(message, Msg::Title(TitleMsg::Menu))));
    assert!(title(&app, 30.0, 24.0).is_none(), "the logo is a button");
    assert!(title(&app, 700.0, 300.0).is_none(), "the page is no bar");
}

#[test]
fn the_sidebar_frame_is_moved_by_its_row_and_its_sidebar() {
    let app = with_session(app(FrameStyle::Sidebar));
    assert!(matches!(title(&app, 150.0, 4.0), Some(TitleMsg::Press)));
    assert!(matches!(title(&app, 900.0, 3.0), Some(TitleMsg::Press)));
}

#[test]
fn windows_own_title_bar_leaves_nothing_of_this() {
    let mut app = app(FrameStyle::TopBar);
    app.title_bar.merged = false;
    for x in [3.0, 700.0, SIZE.width - 20.0, SIZE.width - 69.0] {
        assert!(title(&app, x, 3.0).is_none(), "{x}");
    }
    assert_eq!(app.caption_room(), 0.0);
}

#[test]
fn the_sidebar_frame_keeps_a_row_where_the_buttons_would_cover_something() {
    let mut app = app(FrameStyle::Sidebar);
    assert_eq!(app.top_height(), FRAME_BAR, "a page has its row");
    app.title_bar.merged = false;
    assert_eq!(app.top_height(), 0.0, "and none without the buttons");
    let mut app = with_session(app);
    app.title_bar.merged = true;
    app.panel.open = true;
    assert_eq!(app.top_height(), FRAME_BAR, "the docked panel has a head");
    app.panel.open = false;
    assert_eq!(app.top_height(), 0.0, "the tabs share the buttons' line");
    app.layout = Layout::Panel;
    assert_eq!(app.top_height(), FRAME_BAR, "a panel has a head of its own");
    app.layout = Layout::Focus;
    app.show_settings = true;
    assert_eq!(app.top_height(), FRAME_BAR, "Settings have a head too");
}

#[test]
fn close_asks_what_closing_the_window_always_asked() {
    let mut app = app(FrameStyle::TopBar);
    app.settings.close_behavior = CloseBehavior::Tray;
    app.tray_ready = true;
    app.window_visible = true;
    let _ = update(&mut app, Msg::Title(TitleMsg::Close));
    assert!(!app.window_visible, "it hides in the tray");
}

#[test]
fn the_choice_is_on_until_someone_turns_it_off_and_is_kept() {
    let (settings, _) = parse("{}");
    assert!(settings.merged_title_bar);
    let off = Settings {
        merged_title_bar: false,
        rail_icons: dawsha_desktop::appearance::RailIcons::Small,
        tried_projects: ["p1".to_owned()].into(),
        ..Settings::default()
    };
    let (read, _) = parse(&to_json(&off));
    assert!(!read.merged_title_bar);
    assert_eq!(
        read.rail_icons,
        dawsha_desktop::appearance::RailIcons::Small
    );
    assert!(read.tried_projects.contains("p1"));
    let (read, _) = parse(&to_json(&Settings::default()));
    assert!(read.merged_title_bar);
}
