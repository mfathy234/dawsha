//! Tries the built-in browser by hand: serves one local page and opens it in the Files screen's Browser tab, without a
//! supervisor. Run it with `cargo run -p dawsha-desktop --example browser_page`; cargo keeps its data in a test home.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::browser_ui::BrowserMsg;
use dawsha_desktop::files_ui::FilesBottomPanel;
use dawsha_desktop::settings::Settings;
use iced::{window, Size, Subscription, Task};
use std::io::{Read, Write};
use std::net::TcpListener;

const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>Browser pane trial</title>
<body style="font-family: sans-serif; padding: 16px">
<h1 data-testid="title">Browser pane trial</h1>
<p><button class="save" onclick="console.error('Save failed', { code: 7 })">Log an error</button>
<button onclick="history.pushState({}, '', '/next')">Change the address</button>
<input aria-label="Name" value="اسم"></p>
<p><a href="https://example.com" target="_blank">Popup (system browser)</a> |
<a href="file:///C:/Windows/win.ini">A local file (refused)</a> |
<a href="mailto:someone@example.com">Another program (refused)</a> |
<a href="/" download="page.html">A download (refused)</a> |
<a href="http://localhost:1/">A server that is not there</a></p>
<iframe src="data:text/html,a data frame must not load"></iframe>
<script>setTimeout(() => missing(), 500)</script>
"#;

fn serve() -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/", listener.local_addr()?);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 2048];
            if stream.read(&mut request).is_err() {
                continue;
            }
            let answer = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PAGE}",
                PAGE.len()
            );
            if let Err(error) = stream.write_all(answer.as_bytes()) {
                eprintln!("The trial page was not sent: {error}");
            }
        }
    });
    Ok(address)
}

fn boot(address: String) -> (App, Task<Msg>) {
    let (main, opened) = window::open(window::Settings {
        size: Size::new(1280.0, 800.0),
        ..window::Settings::default()
    });
    let mut app = App::new(None, String::new(), Settings::default());
    app.main_window = Some(main);
    app.window_visible = true;
    app.layout = Layout::Files;
    app.files.bottom_panel = FilesBottomPanel::Browser;
    app.files.bottom_panel_open = true;
    app.files.bottom_panel_height = 420.0;
    app.browser.address = address;
    let load = Task::done(Msg::Browser(BrowserMsg::Navigate));
    (app, opened.discard().chain(load))
}

fn events() -> impl iced::futures::Stream<Item = Msg> {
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
    let address = serve()?;
    let mut app = iced::daemon(
        move || boot(address.clone()),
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
                window::close_events().map(|_| Msg::Quit),
            ])
        })
        .run()?;
    Ok(())
}
