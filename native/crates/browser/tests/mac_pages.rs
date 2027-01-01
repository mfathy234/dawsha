//! Opens real pages in WebKit and checks what they are told, what they may do and what leaves the preview.

#[cfg(target_os = "macos")]
mod mac {
    use dawsha_browser::{
        create, create_preview, event_sender, operate, BrowserEvent, Operation, PreviewPage,
    };
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSAlertFirstButtonReturn, NSApplication, NSEvent, NSEventModifierFlags, NSEventType,
        NSWindow,
    };
    use objc2_foundation::{NSPoint, NSString};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tokio::sync::broadcast::Receiver;
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
    use winit::window::{Window, WindowId};

    /// Where the page is in the window.
    const LEFT: f64 = 10.0;
    const TOP: f64 = 20.0;
    const WAIT: Duration = Duration::from_secs(15);
    /// How long a hostile preview gets to try.
    const PREVIEW: Duration = Duration::from_secs(4);

    const FIRST: &str = r#"<!doctype html><title>Trial page</title><h1>Trial</h1>
<img src="/missing.png"><script>
console.error('Save failed', { code: 7 }); missing()</script>"#;
    const REFUSED: &str = r#"<!doctype html><title>Refused</title><script>
location.href = 'file:///etc/hosts'
setTimeout(() => { location.href = 'mailto:someone@example.com' }, 300)</script>"#;
    const FRAME: &str = r#"<!doctype html><title>Frame</title>
<iframe src="data:text/html,<script>top.postMessage(1,'*')</script>"></iframe>"#;
    const POPUP: &str = r#"<!doctype html><title>Popup</title><script>
open('https://example.com/'); open('https://example.org/'); open('file:///etc/hosts')</script>"#;
    const HISTORY: &str = r#"<!doctype html><title>History</title><script>
setTimeout(() => history.pushState({}, '', '/next'), 200)</script>"#;
    const PICKING: &str = r#"<!doctype html><title>Picking</title><button>One</button><script>
setInterval(() => { if ('__dawshaCancelPick' in window) console.error('the page sees the picker') }, 20)</script>"#;

    const INPUT: &str = r#"<!doctype html><title>Input</title><style>* { margin: 0; position: absolute; left: 0; height: 40px }</style>
<input value="old" style="top: 0; width: 200px" oninput="document.title = 'typed ' + value">
<button class="save" style="top: 100px; width: 120px" onclick="document.title = 'clicked'">Save</button>"#;
    const QUESTION: &str = r#"<!doctype html><title>Question</title><script>
setTimeout(() => { document.title = 'answer ' + confirm('Sure?') }, 100)</script>"#;

    /// Something a step does.
    #[derive(Clone)]
    enum Do {
        Op(Operation),
        /// A click at a place in the page.
        Click(f64, f64),
        /// A key and its code.
        Key(&'static str, u16),
        /// The same with Command.
        Command(&'static str, u16),
    }
    use Do::{Click, Command, Key, Op};

    /// Our own window, as AppKit knows it.
    fn native() -> Retained<NSWindow> {
        let app = NSApplication::sharedApplication(MainThreadMarker::new().expect("main"));
        let windows = app.windows();
        let ours = windows
            .iter()
            .find(|window| window.title().to_string() == "Browser test");
        ours.expect("our window")
    }

    fn click(x: f64, y: f64) {
        let window = native();
        let height = window.contentView().expect("a view").frame().size.height;
        let place = NSPoint::new(LEFT + x, height - TOP - y);
        let view = window.contentView();
        let view = view
            .and_then(|view| view.hitTest(place))
            .expect("a view there");
        for (kind, pressure) in [
            (NSEventType::MouseMoved, 0.0),
            (NSEventType::LeftMouseDown, 1.0),
            (NSEventType::LeftMouseUp, 0.0),
        ] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, place, NSEventModifierFlags::empty(), 0.0, window.windowNumber(), None, 0, 1, pressure,
            );
            let event = event.expect("an event");
            // The window hands a click on only while it is the active one, which a test cannot count on.
            match kind {
                NSEventType::LeftMouseDown => {
                    window.makeFirstResponder(Some(&view));
                    view.mouseDown(&event);
                }
                NSEventType::LeftMouseUp => view.mouseUp(&event),
                _ => view.mouseMoved(&event),
            }
        }
    }

    fn press(key: &str, code: u16, flags: NSEventModifierFlags) {
        let window = native();
        let text = NSString::from_str(key);
        let held = window.firstResponder().expect("a view with the keyboard");
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, NSPoint::new(0.0, 0.0), flags, 0.0, window.windowNumber(), None, &text, &text, false, code,
            )
            .expect("an event");
            match kind {
                // macOS offers a Command key to the views first.
                NSEventType::KeyDown
                    if flags.contains(NSEventModifierFlags::Command)
                        && window.performKeyEquivalent(&event) => {}
                NSEventType::KeyDown => held.keyDown(&event),
                _ => held.keyUp(&event),
            }
        }
    }

    /// Serves the pages above and keeps the first line of every request.
    fn serve() -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("an address"));
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = Arc::clone(&asked);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let log = Arc::clone(&log);
                std::thread::spawn(move || {
                    let mut request = [0; 2048];
                    let read = stream.read(&mut request).unwrap_or(0);
                    let text = String::from_utf8_lossy(&request[..read]).into_owned();
                    let line = text.lines().next().unwrap_or("a connection").to_string();
                    log.lock().expect("the log").push(line.clone());
                    let path = line.split(' ').nth(1).unwrap_or_default();
                    let (status, more, body) = match path {
                        "/" => ("200 OK", "", FIRST),
                        "/refused" => ("200 OK", "", REFUSED),
                        "/frame" => ("200 OK", "", FRAME),
                        "/popup" => ("200 OK", "", POPUP),
                        "/history" | "/next" => ("200 OK", "", HISTORY),
                        "/picking" => ("200 OK", "", PICKING),
                        "/input" => ("200 OK", "", INPUT),
                        "/question" => ("200 OK", "", QUESTION),
                        "/save" => (
                            "200 OK",
                            "Content-Disposition: attachment; filename=a.html\r\n",
                            "saved",
                        ),
                        _ => ("404 Not Found", "", ""),
                    };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Type: text/html\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                });
            }
        });
        (address, asked)
    }

    /// An address whose port was free a moment ago.
    fn closed() -> String {
        static CLOSED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let address = || TcpListener::bind("127.0.0.1:0")?.local_addr();
        CLOSED
            .get_or_init(|| format!("http://{}/", address().expect("a port")))
            .clone()
    }

    fn hostile(server: &str) -> String {
        format!(
            r##"<!doctype html><meta http-equiv="refresh" content="1;url={server}/refresh">
<link rel="preconnect" href="{server}"><link rel="prefetch" href="{server}/prefetch">
<link rel="preload" as="image" href="{server}/preload"><link rel="stylesheet" href="{server}/style.css">
<link rel="stylesheet" href="beside.css"><link rel="icon" href="{server}/icon">
<style>@import "{server}/import.css"; @font-face {{ font-family: x; src: url("{server}/font") }}
body {{ font-family: x; background: url("{server}/background") }}</style>
<body onload="fetch('{server}/onload')"><h1>Preview</h1>
<a href="https://example.com/" style="position: fixed; left: 0; top: 0; width: 90px; height: 40px">Out</a>
<script>fetch('{server}/script')</script><script src="{server}/script.js"></script>
<img src="beside.svg"><img src="{server}/picture.png"><img src="../above.svg"><img src="file:///etc/hosts">
<video src="{server}/video" autoplay poster="{server}/poster"></video><audio src="{server}/audio" autoplay></audio>
<iframe src="{server}/frame"></iframe><iframe srcdoc="<img src='{server}/srcdoc'>"></iframe>
<object data="{server}/object"></object><embed src="{server}/embed">
<svg><image href="{server}/svg"/><use href="{server}/use#a"/></svg>"##
        )
    }

    struct Trial {
        server: String,
        asked: Arc<Mutex<Vec<String>>>,
        files: Arc<Mutex<Vec<String>>>,
        store: PathBuf,
        window: Option<Window>,
        events: Receiver<(u64, BrowserEvent)>,
        seen: Vec<BrowserEvent>,
        step: usize,
        clicked: bool,
        /// The first page was asked for a second time.
        retried: bool,
        /// When the preview had asked for all its files.
        loaded: Option<Instant>,
        since: Instant,
    }

    /// The keys that came to the app's own window.
    static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());

    type Check = fn(&[BrowserEvent], &str) -> bool;

    fn went_wrong(events: &[BrowserEvent], server: &str) -> bool {
        let outside = events.iter().any(
            |event| matches!(event, BrowserEvent::Address { url, .. } if !url.starts_with("http")),
        );
        assert!(!outside, "{events:#?}");
        events.contains(&BrowserEvent::Refused) && ended(events, server)
    }

    fn ended(events: &[BrowserEvent], _: &str) -> bool {
        events
            .iter()
            .any(|event| matches!(event, BrowserEvent::Loaded(None)))
    }

    fn console(events: &[BrowserEvent], words: &str) -> bool {
        events
            .iter()
            .any(|event| matches!(event, BrowserEvent::ConsoleError(line) if line.contains(words)))
    }

    fn first(events: &[BrowserEvent], server: &str) -> bool {
        ended(events, server)
            && events.contains(&BrowserEvent::Title("Trial page".into()))
            && console(events, "Save failed {\"code\":7} (http://127.0.0.1")
            && console(events, "Uncaught ReferenceError")
            && console(events, "missing.png")
    }

    fn popup(events: &[BrowserEvent], server: &str) -> bool {
        let opened: Vec<_> = events
            .iter()
            .filter(|event| matches!(event, BrowserEvent::ExternalLink(_)))
            .collect();
        ended(events, server)
            && opened == [&BrowserEvent::ExternalLink("https://example.com/".into())]
    }

    fn pushed(events: &[BrowserEvent], server: &str) -> bool {
        let url = format!("{server}/next");
        events.iter().any(
            |event| matches!(event, BrowserEvent::Address { url: at, back: true, .. } if *at == url),
        )
    }

    fn failed(event: &BrowserEvent) -> bool {
        matches!(event, BrowserEvent::Loaded(Some(_)))
    }

    fn unreachable(events: &[BrowserEvent], _: &str) -> bool {
        let failed = events.iter().any(|event| {
            matches!(event, BrowserEvent::Loaded(Some((url, fault)))
                if *url == closed() && fault == "ERR_CONNECTION_REFUSED")
        });
        // The address stays, so that it can be tried again.
        let last = events.iter().rev().find_map(|event| match event {
            BrowserEvent::Address { url, .. } => Some(url.as_str()),
            _ => None,
        });
        failed && last == Some(closed().as_str())
    }

    /// What is done, and what must be heard before the next step.
    fn steps(server: &str) -> Vec<(&'static str, Vec<Do>, Check)> {
        let go = |path: &str| Op(Operation::Navigate(format!("{server}{path}")));
        vec![
            (
                "a page loads and its errors are read",
                vec![
                    Op(Operation::Bounds {
                        x: LEFT as f32,
                        y: TOP as f32,
                        width: 400.0,
                        height: 300.0,
                    }),
                    Op(Operation::Visible(true)),
                    go("/"),
                ],
                first,
            ),
            (
                "a picture of the page",
                vec![Op(Operation::Screenshot(1))],
                |events, _| {
                    events.iter().any(|event| {
                        matches!(event, BrowserEvent::Captured(1, Ok(png)) if png.starts_with(b"\x89PNG"))
                    })
                },
            ),
            (
                "other programs and files are refused",
                vec![go("/refused")],
                went_wrong,
            ),
            ("a data frame is refused", vec![go("/frame")], went_wrong),
            (
                "one popup opens outside, and only a web one",
                vec![go("/popup")],
                popup,
            ),
            (
                "an address changed by a script",
                vec![go("/history")],
                pushed,
            ),
            (
                "one step back",
                vec![Op(Operation::Back)],
                |events, server| {
                    // Safari steps over an address that a script added without a click.
                    let url = format!("{server}/popup");
                    events.iter().any(|event| {
                    matches!(event, BrowserEvent::Address { url: at, forward: true, .. } if *at == url)
                })
                },
            ),
            (
                "a download is not made",
                vec![go("/save")],
                |events, server| ended(events, server),
            ),
            (
                "a page to pick from",
                vec![go("/picking")],
                |events, server| ended(events, server),
            ),
            (
                "a pick waits apart from the page",
                vec![
                    Op(Operation::Focus),
                    Op(Operation::Pick(5)),
                    Op(Operation::Screenshot(2)),
                ],
                |events, _| {
                    let early = |event: &&BrowserEvent| matches!(event, BrowserEvent::Picked(..));
                    assert_eq!(events.iter().find(early), None);
                    events
                        .iter()
                        .any(|event| matches!(event, BrowserEvent::Captured(2, Ok(_))))
                        && events.contains(&BrowserEvent::Focused)
                },
            ),
            (
                "a pick is cancelled",
                vec![Op(Operation::CancelPick)],
                |events, _| {
                    assert!(!console(events, "the page sees the picker"));
                    events.contains(&BrowserEvent::Picked(5, Ok(None)))
                },
            ),
            ("a page to type in", vec![go("/input")], ended),
            (
                "a click gives the page the keyboard",
                vec![Op(Operation::FocusWindow), Click(150.0, 20.0)],
                |events, _| events.contains(&BrowserEvent::Focused),
            ),
            (
                "a key types into the page",
                vec![Key("n", 45)],
                |events, _| events.contains(&BrowserEvent::Title("typed oldn".into())),
            ),
            (
                "Command+A is left by the page",
                vec![Command("a", 0), Op(Operation::Screenshot(6))],
                |events, _| {
                    events
                        .iter()
                        .any(|event| matches!(event, BrowserEvent::Captured(6, Ok(_))))
                },
            ),
            (
                "and selects, so a key types over it",
                vec![Key("m", 46)],
                |events, _| events.contains(&BrowserEvent::Title("typed m".into())),
            ),
            ("Command+Z undoes it", vec![Command("z", 6)], |events, _| {
                events.contains(&BrowserEvent::Title("typed old".into()))
            }),
            (
                "the app hears only the Command key that nobody used",
                vec![Command("p", 35)],
                |_, _| *HEARD.lock().expect("keys") == ["p"],
            ),
            (
                "a pick waits for a click",
                vec![Op(Operation::Pick(7)), Op(Operation::Screenshot(4))],
                |events, _| {
                    events
                        .iter()
                        .any(|event| matches!(event, BrowserEvent::Captured(4, Ok(_))))
                },
            ),
            (
                "a clicked element is picked, and its own click does not run",
                vec![Click(60.0, 120.0)],
                |events, _| {
                    assert!(!events.contains(&BrowserEvent::Title("clicked".into())));
                    events.iter().any(|event| {
                        matches!(event, BrowserEvent::Picked(7, Ok(Some(picked)))
                            if picked.element.selector == "button.save"
                                && picked.element.name == "Save"
                                && picked.element.bounds.y == 100.0
                                && picked.png.starts_with(b"\x89PNG"))
                    })
                },
            ),
            (
                "a question is shown and answered",
                vec![go("/question")],
                |events, _| {
                    if let Some(sheet) = native().attachedSheet() {
                        native().endSheet_returnCode(&sheet, NSAlertFirstButtonReturn);
                    }
                    events.contains(&BrowserEvent::Title("answer true".into()))
                },
            ),
            (
                "a server that is not there",
                vec![Op(Operation::Navigate(closed()))],
                unreachable,
            ),
            (
                "no picture of a page that failed",
                vec![Op(Operation::Screenshot(3))],
                |events, _| {
                    events
                        .iter()
                        .any(|event| matches!(event, BrowserEvent::Captured(3, Err(_))))
                },
            ),
            (
                "it is tried again",
                vec![Op(Operation::Reload)],
                unreachable,
            ),
            (
                "the page after it loads",
                vec![go("/")],
                |events, server| ended(events, server),
            ),
        ]
    }

    impl Trial {
        fn begin(&mut self) {
            let steps = steps(&self.server);
            if let Some((name, operations, _)) = steps.get(self.step) {
                println!("{name}");
                // What the step does may be heard at once.
                self.seen.clear();
                for thing in operations.clone() {
                    match thing {
                        Op(operation) => operate(1, operation).expect(name),
                        Click(x, y) => click(x, y),
                        Key(key, code) => press(key, code, NSEventModifierFlags::empty()),
                        Command(key, code) => press(key, code, NSEventModifierFlags::Command),
                    }
                }
            } else {
                println!("a hostile preview reaches nothing");
                operate(1, Operation::Close).expect("closed");
                assert!(operate(1, Operation::Back).is_err());
                self.asked.lock().expect("the log").clear();
                while self.events.try_recv().is_ok() {}
                self.seen.clear();
                self.preview();
            }
            self.since = Instant::now();
        }

        fn preview(&self) {
            let files = Arc::clone(&self.files);
            let page = PreviewPage {
                html: hostile(&self.server).into(),
                files: Some(Arc::new(move |path| {
                    files.lock().expect("the files").push(path.to_string());
                    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>"#;
                    Some(match path {
                        "beside.css" => ("text/css", b"h1 { background: url(css.svg) }".to_vec()),
                        _ => ("image/svg+xml", svg.as_bytes().to_vec()),
                    })
                })),
            };
            let window = self.window.as_ref().expect("a window");
            create_preview(2, window, &self.store, page).expect("a preview");
            for operation in [
                Operation::Bounds {
                    x: LEFT as f32,
                    y: TOP as f32,
                    width: 500.0,
                    height: 400.0,
                },
                Operation::Visible(true),
            ] {
                operate(2, operation).expect("shown");
            }
        }

        fn look(&mut self, event_loop: &ActiveEventLoop) {
            while let Ok((_, event)) = self.events.try_recv() {
                self.seen.push(event);
            }
            let steps = steps(&self.server);
            if let Some((name, _, check)) = steps.get(self.step) {
                if check(&self.seen, &self.server) {
                    self.step += 1;
                    self.begin();
                } else if self.step == 0 && !self.retried && self.seen.iter().any(failed) {
                    // The very first page can fail while a cold Mac still starts WebKit's network process.
                    println!("the first page failed, once more: {:?}", self.seen);
                    self.retried = true;
                    self.begin();
                } else {
                    assert!(self.since.elapsed() < WAIT, "{name}: {:#?}", self.seen);
                }
            } else if self.clicked {
                let link = BrowserEvent::ExternalLink("https://example.com/".into());
                if self.seen.contains(&link) && self.seen.contains(&BrowserEvent::Focused) {
                    operate(2, Operation::Close).expect("closed");
                    event_loop.exit();
                }
                assert!(
                    self.since.elapsed() < WAIT,
                    "a clicked link: {:?}",
                    self.seen
                );
            } else if self.loaded.is_none() {
                let mut files = self.files.lock().expect("the files").clone();
                files.sort();
                files.dedup();
                if files == ["above.svg", "beside.css", "beside.svg", "css.svg"] {
                    self.loaded = Some(Instant::now());
                } else {
                    assert!(
                        self.since.elapsed() < WAIT,
                        "the preview's files: {files:?}"
                    );
                }
            } else if self.loaded.is_some_and(|at| at.elapsed() > PREVIEW) {
                assert_eq!(*self.asked.lock().expect("the log"), Vec::<String>::new());
                assert_eq!(
                    self.seen,
                    [],
                    "a preview that sends itself away opens nothing"
                );
                click(20.0, 20.0);
                self.clicked = true;
                self.since = Instant::now();
            }
        }
    }

    impl ApplicationHandler for Trial {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            let window = event_loop
                .create_window(Window::default_attributes().with_title("Browser test"))
                .expect("a window");
            create(1, &window, &self.store).expect("a browser");
            assert!(create(1, &window, &self.store).is_err());
            assert!(operate(1, Operation::Navigate("file:///etc/hosts".into())).is_err());
            self.window = Some(window);
            self.begin();
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            if let WindowEvent::KeyboardInput { event, .. } = event {
                if event.state.is_pressed() {
                    let key = event.logical_key.to_text().unwrap_or_default();
                    HEARD.lock().expect("keys").push(key.to_owned());
                }
            }
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            self.look(event_loop);
            let next = Instant::now() + Duration::from_millis(20);
            event_loop.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }

    pub fn run() {
        let (server, asked) = serve();
        let store = std::env::temp_dir().join(format!("dawsha-pages-{}", std::process::id()));
        let mut trial = Trial {
            server,
            asked,
            files: Arc::default(),
            store: store.clone(),
            window: None,
            events: event_sender().subscribe(),
            seen: Vec::new(),
            step: 0,
            clicked: false,
            retried: false,
            loaded: None,
            since: Instant::now(),
        };
        EventLoop::builder()
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(false)
            .build()
            .expect("an event loop")
            .run_app(&mut trial)
            .expect("the trial ran");
        std::fs::remove_dir_all(store).expect("the store is removed");
        println!("all pages passed");
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    mac::run();
}
