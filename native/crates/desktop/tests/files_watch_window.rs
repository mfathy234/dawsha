use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::settings::Settings;
use std::time::Duration;

#[test]
fn leaving_files_drops_its_project_watch() {
    let root = std::env::temp_dir().join(format!("dawsha-watch-window-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.watch = Some(dawsha_files::watch_project(
        &root,
        Box::new(|_| {}),
        Duration::from_millis(20),
        Box::new(|_| {}),
        100,
    ));

    let _task = app::update(&mut app, Msg::SetLayout(Layout::Tools));

    assert_eq!(app.layout, Layout::Tools);
    assert!(app.files.watch.is_none());
}
