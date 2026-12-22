//! Key and pointer events sent through the screen's own widgets.
mod db_support;

use dawsha_desktop::app::{self, App, DbMsg, GridMsg, Layout, Msg, CELL_TEXT_ID};
use dawsha_desktop::view::view;
use db_support::*;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{focusable, Operation, Scrollable};
use iced::advanced::{clipboard, mouse};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::{event, window, Event, Pixels, Point, Rectangle, Size, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};

/// The window the app would be: it keeps widget state between events.
struct Screen {
    renderer: iced::Renderer,
    cache: Cache,
    cursor: mouse::Cursor,
}

impl Screen {
    fn new(app: &mut App) -> Self {
        let _ = app::update(app, Msg::SetLayout(Layout::Databases));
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

    fn send(&mut self, app: &mut App, event: Event) {
        let cursor = self.cursor;
        let mut messages = Vec::new();
        let status = self.with(app, |ui, renderer| {
            let events = std::slice::from_ref(&event);
            let mut clip = clipboard::Null;
            ui.update(events, cursor, renderer, &mut clip, &mut messages)
                .1
        });
        if let (Event::Keyboard(key), Some(event::Status::Ignored)) = (&event, status.first()) {
            messages.push(Msg::Key(key.clone()));
        }
        for message in messages {
            let task = app::update(app, message);
            drive(app, task);
        }
    }

    fn key(&mut self, app: &mut App, key: Named, modifiers: Modifiers) {
        let event = iced::keyboard::Event::KeyPressed {
            key: Key::Named(key),
            modified_key: Key::Named(key),
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        };
        self.send(app, Event::Keyboard(event));
    }

    fn focus(&mut self, app: &App, id: &'static str) {
        self.with(app, |ui, renderer| {
            let mut operation = focusable::focus::<()>(iced::widget::Id::new(id));
            ui.operate(renderer, &mut operation);
        });
    }

    fn bounds(&mut self, app: &App, id: String) -> Rectangle {
        struct Find(iced::widget::Id, Option<Rectangle>);
        impl Operation for Find {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn scrollable(
                &mut self,
                id: Option<&iced::widget::Id>,
                bounds: Rectangle,
                _content: Rectangle,
                _translation: Vector,
                _state: &mut dyn Scrollable,
            ) {
                if id == Some(&self.0) {
                    self.1 = Some(bounds);
                }
            }
        }
        let mut find = Find(iced::widget::Id::from(id), None);
        self.with(app, |ui, renderer| ui.operate(renderer, &mut find));
        find.1.expect("the scrollable is on screen")
    }

    fn pointer(&mut self, app: &mut App, at: Point, event: mouse::Event) {
        self.cursor = mouse::Cursor::Available(at);
        self.send(app, Event::Mouse(event));
    }
}

fn editing(app: &App) -> Option<(usize, usize)> {
    let doc = app.db.active_doc()?;
    doc.grid.editing.as_ref().map(|c| (c.row, c.column))
}

#[test]
fn ctrl_enter_in_the_editor_runs_the_query() {
    let _one = lock();
    let (mut app, _file) = ready("key-run");
    let mut screen = Screen::new(&mut app);
    send(&mut app, DbMsg::NewQuery);
    let text = std::sync::Arc::new("SELECT * FROM Orders".to_owned());
    send(
        &mut app,
        DbMsg::Edit(iced::widget::text_editor::Action::Edit(
            iced::widget::text_editor::Edit::Paste(text),
        )),
    );
    screen.focus(&app, "db-sql");
    screen.key(&mut app, Named::Enter, Modifiers::CTRL);
    let doc = app.db.active_doc().expect("open");
    assert!(doc.result.is_some());
    assert_eq!(doc.editor.text().trim(), "SELECT * FROM Orders");
}

#[test]
fn f2_opens_a_cell_and_enter_tab_shift_tab_and_escape_work_in_it() {
    let _one = lock();
    let (mut app, _file) = ready("key-cell");
    let mut screen = Screen::new(&mut app);
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    grid(&mut app, GridMsg::Pick(0, 1));
    screen.key(&mut app, Named::F2, Modifiers::empty());
    assert_eq!(editing(&app), Some((0, 1)));
    screen.focus(&app, CELL_TEXT_ID);
    screen.key(&mut app, Named::Tab, Modifiers::empty());
    assert_eq!(editing(&app), Some((0, 2)));
    screen.focus(&app, CELL_TEXT_ID);
    screen.key(&mut app, Named::Tab, Modifiers::SHIFT);
    assert_eq!(editing(&app), Some((0, 1)));
    screen.focus(&app, CELL_TEXT_ID);
    screen.key(&mut app, Named::Escape, Modifiers::empty());
    assert_eq!(editing(&app), None);
    screen.key(&mut app, Named::Enter, Modifiers::empty());
    assert_eq!(editing(&app), Some((0, 1)));
    screen.focus(&app, CELL_TEXT_ID);
    screen.key(&mut app, Named::Enter, Modifiers::empty());
    assert_eq!(editing(&app), None);
    assert_eq!(app.db.pending_changes(), 0, "unchanged text is no change");
}

#[test]
fn a_double_click_edits_and_dragging_an_edge_widens_the_column() {
    let _one = lock();
    let (mut app, _file) = ready("key-pointer");
    let mut screen = Screen::new(&mut app);
    send(&mut app, DbMsg::OpenTable("Customers".into(), false));
    let doc = app.db.active_doc().expect("open");
    let (id, widths) = (doc.id, doc.grid.widths.clone());
    let first = doc.grid.order[0];
    let body = screen.bounds(&app, format!("db-body-{id}"));
    let cell = Point::new(body.x + widths[0] + 20.0, body.y + 15.0);
    let press = mouse::Event::ButtonPressed(mouse::Button::Left);
    let release = mouse::Event::ButtonReleased(mouse::Button::Left);
    for _ in 0..2 {
        screen.pointer(&mut app, cell, press);
        screen.pointer(&mut app, cell, release);
    }
    assert_eq!(editing(&app), Some((first, 1)));
    grid(&mut app, GridMsg::Cancel);

    let head = screen.bounds(&app, format!("db-head-{id}"));
    let edge = Point::new(head.x + widths[0] - 2.0, head.y + 15.0);
    screen.pointer(&mut app, edge, press);
    for step in [0.0, 30.0, 60.0] {
        let at = Point::new(edge.x + step, edge.y);
        screen.pointer(&mut app, at, mouse::Event::CursorMoved { position: at });
    }
    screen.pointer(&mut app, Point::new(edge.x + 60.0, edge.y), release);
    assert!(app
        .db
        .active_doc()
        .is_some_and(|d| d.grid.resizing.is_none()));
    let after = app.db.active_doc().map(|d| d.grid.widths[0]);
    assert_eq!(after, Some(widths[0] + 60.0));
}
