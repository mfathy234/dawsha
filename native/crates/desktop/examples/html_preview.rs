//! Tries the HTML preview by hand: a made-up project page that tries to get out, opened in Files without a supervisor.
//! Run it with `cargo run -p dawsha-desktop --example html_preview`; cargo keeps its data in a test home.
//!
//! What to see: the heading stays "Scripts are off", the green square beside the page shows, every other picture is
//! broken, the two web links open the system browser, nothing else does anything, and the terminal never prints
//! "LEAK". Esc and the app's shortcuts still work after a click in the page.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::files_ui::FilesMsg;
use dawsha_desktop::settings::Settings;
use iced::{window, Size, Subscription, Task};
use std::io::Read;
use std::net::TcpListener;
use std::path::PathBuf;

const PICTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" fill="#3fa66a"/></svg>"##;

fn page(server: &str) -> String {
    format!(
        r##"<!doctype html><meta charset="utf-8"><title>Preview trial</title>
<meta http-equiv="refresh" content="3;url={server}refresh">
<link rel="preconnect" href="{server}">
<link rel="stylesheet" href="{server}style.css">
<body style="font-family: sans-serif; padding: 16px">
<h1 id="t">Scripts are off</h1>
<script>document.getElementById('t').textContent = 'A SCRIPT RAN'; fetch('{server}script')</script>
<p dir="rtl">معاينة صفحة</p>
<p><img src="beside.svg" alt="beside the page"> <img src="{server}picture.png" alt="web picture">
<img src="../outside.svg" alt="above the folder"> <img src="file:///C:/Windows/Web/Screen/img100.jpg" alt="file path"></p>
<p><a href="https://example.com">Web link</a> | <a href="https://example.org" target="_blank">New window link</a> |
<a href="file:///C:/Windows/win.ini">File link</a> | <a href="mailto:someone@example.com">Mail link</a> |
<a href="other.html">Project link</a> | <a href="beside.svg" download>Download</a></p>
<form action="{server}form" method="post"><input name="password" type="password"> <button>Send a form</button></form>
<iframe src="{server}frame"></iframe>
"##
    )
}

fn serve() -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/", listener.local_addr()?);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 256];
            let read = stream.read(&mut request).unwrap_or(0);
            let line = String::from_utf8_lossy(&request[..read]);
            eprintln!("LEAK: {}", line.lines().next().unwrap_or("a connection"));
        }
    });
    Ok(address)
}

fn project(server: &str) -> std::io::Result<PathBuf> {
    let root = std::env::temp_dir().join(format!("dawsha-html-trial-{}", std::process::id()));
    std::fs::create_dir_all(root.join("site"))?;
    std::fs::write(root.join("site/page.html"), page(server))?;
    std::fs::write(root.join("site/beside.svg"), PICTURE)?;
    std::fs::write(root.join("outside.svg"), PICTURE)?;
    Ok(root)
}

fn boot(folder: String) -> (App, Task<Msg>) {
    let (main, opened) = window::open(window::Settings {
        size: Size::new(1280.0, 800.0),
        ..window::Settings::default()
    });
    let settings = Settings {
        folder: Some(folder.clone()),
        ..Settings::default()
    };
    let mut app = App::new(None, String::new(), settings);
    app.main_window = Some(main);
    app.window_visible = true;
    app.layout = Layout::Files;
    app.files.folder = Some(folder);
    let load = Task::done(Msg::Files(FilesMsg::Open(
        "site/page.html".to_string(),
        None,
    )));
    (app, opened.discard().chain(load))
}

fn events() -> impl iced::futures::Stream<Item = Msg> {
    use dawsha_desktop::browser_ui::BrowserMsg;
    iced::stream::channel(64, async |mut output| {
        use iced::futures::SinkExt;
        let mut events = dawsha_browser::event_sender().subscribe();
        while let Ok((id, event)) = events.recv().await {
            let message = Msg::Browser(BrowserMsg::Event(id, event));
            if output.send(message).await.is_err() {
                break;
            }
        }
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = project(&serve()?)?.to_string_lossy().into_owned();
    let mut app = iced::daemon(
        move || boot(folder.clone()),
        update,
        dawsha_desktop::view::view,
    );
    for font in dawsha_desktop::ui::fonts::FILES {
        app = app.font(*font);
    }
    app.default_font(dawsha_desktop::ui::fonts::ui())
        .subscription(|_| {
            Subscription::batch([
                Subscription::run(events),
                window::events().map(|(id, event)| Msg::Window(id, event)),
                iced::time::every(std::time::Duration::from_millis(50)).map(|_| Msg::Tick),
                window::close_events().map(|_| Msg::Quit),
            ])
        })
        .run()?;
    Ok(())
}
