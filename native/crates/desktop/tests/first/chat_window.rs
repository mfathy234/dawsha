//! The thread builds only the rows near the screen: it still follows its end, stays put while rows above are measured,
//! and copies a selection that runs through rows it has not built.

use dawsha_chat::{ToolCall, Turn};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Snapshot};
use dawsha_desktop::app::chat_select::selected_text;
use dawsha_desktop::app::chat_view::{row_id, thread_id, ChatViewMsg};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::chat_select::{Pos, SelectMsg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation};
use iced::advanced::{clipboard, mouse};
use iced::futures::StreamExt;
use iced::{window, Event, Pixels, Point, Rectangle, Size, Task, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::collections::VecDeque;
use std::time::Instant;

const SESSION: SessionId = SessionId(1);
const ROWS: usize = 300;

fn turn(role: &str, text: String) -> Turn {
    Turn {
        role: role.into(),
        text,
        ..Turn::default()
    }
}

/// A long thread of what a session holds: short and long messages, lists, code, a table, Arabic and tool calls.
fn turns() -> Vec<Turn> {
    let long = "## What changed\n\nThree things:\n\n1. Build what is near\n2. Remember heights\n\n```rust\nfn near() {}\n```\n\n| File | Lines |\n|---|---|\n| `a.rs` | 12 |\n\nهذا نص عربي للتجربة.";
    (0..ROWS)
        .map(|at| match at % 6 {
            0 => turn("user", format!("Please fix thing {at}. مرحبا")),
            1 | 2 => Turn {
                tool: Some(Box::new(ToolCall {
                    id: format!("t{at}"),
                    verb: "Ran".into(),
                    target: format!("cargo test -p thing_{at}"),
                    done: true,
                    ..ToolCall::default()
                })),
                ..turn("tool", String::new())
            },
            3 => turn("assistant", format!("Short note {at}.")),
            4 => turn("assistant", format!("{long}\n\nEnd of {at}.")),
            _ => turn("assistant", format!("Done with {at}. ").repeat(30)),
        })
        .collect()
}

fn thread() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    apply(
        &mut app,
        Message::Snapshot(Snapshot {
            session: SESSION,
            generation: 1,
            seq: 0,
            cols: 20,
            rows: 4,
            lines: vec![String::new(); 4],
            styles: vec![],
            cursor: Cursor { row: 0, col: 0 },
        }),
    );
    apply(
        &mut app,
        Message::Info {
            session: SESSION,
            command: "claude".into(),
        },
    );
    let _ = update(&mut app, Msg::SetLayout(Layout::Chat));
    app.chat.apply_read(SESSION, turns(), None);
    app.unsent.clear();
    app
}

/// Where the thread is scrolled to and where some of its rows stand.
#[derive(Default)]
struct Look {
    rows: Vec<(Id, Option<Rectangle>)>,
    /// The list's bounds, its content's height and how far it is scrolled.
    list: Option<(Rectangle, f32, f32)>,
}

impl Operation for Look {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        for (wanted, found) in &mut self.rows {
            if id == Some(wanted) {
                *found = Some(bounds);
            }
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&thread_id(SESSION)) {
            self.list = Some((bounds, content.height, translation.y));
        }
    }
}

/// The window the app would be: it keeps widget state between frames and answers what the widgets ask for.
struct Screen {
    renderer: iced::Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl Screen {
    fn new() -> Self {
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            Default::default(),
            Pixels(13.0),
            Some("tiny-skia"),
        ))
        .expect("software renderer is available");
        Self {
            renderer,
            cache: Cache::new(),
            cursor: mouse::Cursor::Unavailable,
        }
    }

    fn with<T>(
        &mut self,
        app: &App,
        work: impl FnOnce(
            &mut UserInterface<'_, Msg, iced::Theme, iced::Renderer>,
            &mut iced::Renderer,
        ) -> T,
    ) -> T {
        let mut ui = UserInterface::build(
            view(app, window::Id::unique()),
            Size::new(1440.0, 900.0),
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let out = work(&mut ui, &mut self.renderer);
        self.cache = ui.into_cache();
        out
    }

    fn run(&mut self, app: &mut App, task: Task<Msg>) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let mut queue = VecDeque::from([task]);
        while let Some(task) = queue.pop_front() {
            let Some(mut stream) = iced_runtime::task::into_stream(task) else {
                continue;
            };
            while let Some(action) = runtime.block_on(stream.next()) {
                match action {
                    iced_runtime::Action::Output(message @ Msg::ChatView(_)) => {
                        queue.push_back(update(app, message));
                    }
                    iced_runtime::Action::Widget(operation) => self.operate(app, operation),
                    _ => {}
                }
            }
        }
    }

    fn operate(&mut self, app: &App, operation: Box<dyn Operation>) {
        self.with(app, |ui, renderer| {
            let mut current = Some(operation);
            while let Some(mut operation) = current.take() {
                ui.operate(renderer, operation.as_mut());
                if let Outcome::Chain(next) = operation.finish() {
                    current = Some(next);
                }
            }
        });
    }

    /// One event as the window sends it, and everything the app does with what the widgets answer.
    fn send(&mut self, app: &mut App, event: Event) {
        let cursor = self.cursor;
        let mut messages = Vec::new();
        self.with(app, |ui, renderer| {
            let mut clip = clipboard::Null;
            let _ = ui.update(&[event], cursor, renderer, &mut clip, &mut messages);
        });
        for message in messages {
            let task = update(app, message);
            self.run(app, task);
        }
    }

    /// Draws until the thread has nothing more to say.
    fn settle(&mut self, app: &mut App) {
        for _ in 0..6 {
            self.send(
                app,
                Event::Window(window::Event::RedrawRequested(Instant::now())),
            );
        }
    }

    fn look(&mut self, app: &App, rows: &[usize]) -> Look {
        let mut look = Look {
            rows: rows
                .iter()
                .map(|row| (row_id(SESSION, *row), None))
                .collect(),
            list: None,
        };
        self.with(app, |ui, renderer| ui.operate(renderer, &mut look));
        look
    }

    /// The list's bounds, its content's height and how far it is scrolled.
    fn list(&mut self, app: &App) -> (Rectangle, f32, f32) {
        self.look(app, &[]).list.expect("the thread is on screen")
    }

    /// Whether a row is built, and where it is on screen.
    fn row(&mut self, app: &App, row: usize) -> Option<f32> {
        let look = self.look(app, &[row]);
        let (_, _, scrolled) = look.list?;
        look.rows[0].1.map(|bounds| bounds.y - scrolled)
    }

    /// The first row that starts inside the list.
    fn first_in_view(&mut self, app: &App) -> usize {
        let (bounds, ..) = self.list(app);
        (0..ROWS)
            .find(|row| self.row(app, *row).is_some_and(|y| y > bounds.y + 40.0))
            .expect("a row is in view")
    }
}

fn latest(screen: &mut Screen, app: &mut App) {
    let task = update(app, Msg::ChatView(ChatViewMsg::Latest));
    screen.run(app, task);
    screen.settle(app);
}

#[test]
fn the_thread_follows_its_end_and_stays_put_while_rows_above_are_measured() {
    let mut app = thread();
    let mut screen = Screen::new();
    latest(&mut screen, &mut app);
    let (bounds, content, scrolled) = screen.list(&app);
    assert!(
        (scrolled - (content - bounds.height)).abs() < 1.0,
        "it starts at its end"
    );
    assert!(
        screen.row(&app, ROWS - 1).is_some(),
        "the newest row is built"
    );
    assert!(
        screen.row(&app, 5).is_none(),
        "a row far above is not built"
    );

    // The reply grows while the end is followed.
    let mut grown = turns();
    grown[ROWS - 1]
        .text
        .push_str(&"\n\nAnother paragraph of the reply.".repeat(12));
    app.chat.apply_read(SESSION, grown.clone(), None);
    latest(&mut screen, &mut app);
    let (bounds, taller, scrolled) = screen.list(&app);
    assert!(taller > content + 100.0, "the reply grew");
    assert!(
        (scrolled - (taller - bounds.height)).abs() < 1.0,
        "the end is still in sight"
    );

    // Scrolling up builds and measures rows above the screen; what is on screen moves only by the scroll itself.
    screen.cursor = mouse::Cursor::Available(Point::new(bounds.center_x(), bounds.center_y()));
    let mut corrected = false;
    for _ in 0..12 {
        let wheel = mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: 420.0 },
        };
        let (_, before, _) = screen.list(&app);
        // The wheel alone, before the app hears of it: the rows stand as they stood.
        let cursor = screen.cursor;
        let mut messages = Vec::new();
        screen.with(&app, |ui, renderer| {
            let mut clip = clipboard::Null;
            let _ = ui.update(
                &[Event::Mouse(wheel)],
                cursor,
                renderer,
                &mut clip,
                &mut messages,
            );
        });
        let mark = screen.first_in_view(&app);
        let stood = screen.row(&app, mark).expect("the marked row is built");
        for message in messages {
            let task = update(&mut app, message);
            screen.run(&mut app, task);
        }
        screen.settle(&mut app);
        let stands = screen.row(&app, mark).expect("the marked row stays built");
        assert!(
            (stands - stood).abs() < 1.0,
            "row {mark} moved from {stood} to {stands}"
        );
        corrected |= (screen.list(&app).1 - before).abs() > 1.0;
    }
    assert!(corrected, "rows above were measured on the way up");
    assert!(app.chat.view.scrolled_up);

    // Reading up here, a reply that grows at the end moves nothing.
    let mark = screen.first_in_view(&app);
    let stood = screen.row(&app, mark).expect("the marked row is built");
    grown[ROWS - 1]
        .text
        .push_str(&"\n\nMore of the reply.".repeat(12));
    app.chat.apply_read(SESSION, grown, None);
    screen.settle(&mut app);
    assert_eq!(screen.row(&app, mark).map(f32::round), Some(stood.round()));
}

#[test]
fn a_selection_through_rows_that_are_not_built_copies_whole() {
    let mut app = thread();
    let mut screen = Screen::new();
    latest(&mut screen, &mut app);
    let pos = |row, at| Pos { row, part: 0, at };
    let press = SelectMsg::Press {
        at: iced::Point::ORIGIN,
        from: pos(9, 0),
        to: pos(9, 0),
        shift: false,
    };
    for message in [
        press,
        SelectMsg::Drag {
            to: pos(ROWS - 3, 10),
            at: iced::Point::ORIGIN,
        },
    ] {
        let _ = update(&mut app, Msg::ChatView(ChatViewMsg::Select(message)));
    }
    screen.settle(&mut app);
    assert!(
        screen.row(&app, 150).is_none(),
        "the middle of the selection is not built"
    );
    let copied = selected_text(&app);
    assert!(copied.starts_with("Short note 9."), "{}", &copied[..40]);
    assert!(
        copied.ends_with("Short note"),
        "{}",
        &copied[copied.len() - 40..]
    );
    for row in [12, 150, 288] {
        assert!(
            copied.contains(&format!("Please fix thing {row}.")),
            "row {row} is copied"
        );
    }
    assert!(copied.contains("End of 148."));
}

#[test]
fn a_chat_that_comes_back_on_screen_stands_where_it_stood() {
    let mut app = thread();
    let mut screen = Screen::new();
    latest(&mut screen, &mut app);
    let away = |screen: &mut Screen, app: &mut App| {
        for layout in [Layout::Notes, Layout::Chat] {
            let task = update(app, Msg::SetLayout(layout));
            // The page is drawn before what the update asked for is answered, as in the window.
            screen.settle(app);
            screen.run(app, task);
            screen.settle(app);
        }
    };
    away(&mut screen, &mut app);
    let (bounds, content, scrolled) = screen.list(&app);
    assert!(
        (scrolled - (content - bounds.height)).abs() < 1.0,
        "the newest row"
    );
    assert!(!app.chat.view.scrolled_up);

    // Reading further up, the same rows are there again.
    screen.cursor = mouse::Cursor::Available(Point::new(bounds.center_x(), bounds.center_y()));
    let wheel = mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: 900.0 },
    };
    screen.send(&mut app, Event::Mouse(wheel));
    screen.settle(&mut app);
    let stood = screen.list(&app).2;
    away(&mut screen, &mut app);
    assert!(app.chat.view.scrolled_up);
    assert!((screen.list(&app).2 - stood).abs() < 1.0);
}
