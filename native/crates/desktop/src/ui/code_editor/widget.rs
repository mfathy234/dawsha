//! The widget: what the pointer and the wheel do, and when the kept view state catches up.

use super::view_state::{Setup, State};
use super::{draw, DocumentView, Event as Sent, Marks, Part};
use crate::theme::Palette;
use crate::ui::code_layout::line_height;
use crate::ui::code_layout::{NUMBER_WIDTH, TEXT_LEFT};
use dawsha_editor::{Buffer, FindOptions, Language, Selections};
use iced::advanced::input_method::{self, InputMethod, Preedit, Purpose};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::mouse::{Button, ScrollDelta};
use iced::{keyboard, window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};
use std::sync::Arc;

/// Above this a file gets no pinned headers, as in the released plain mode.
const PLAIN_CHARS: usize = 2 * 1024 * 1024;
/// The width of a scroll bar.
pub(super) const BAR: f32 = 8.0;
/// How much of the breakpoint column an embedded editor leaves out; it has no signs.
pub const EMBED_INSET: f32 = 24.0;

/// What the editor shows. Build with [`code_editor`].
pub struct CodeEditor<'a, M> {
    pub(super) buffer: &'a Buffer,
    pub(super) selections: &'a Selections,
    pub(super) view: &'a DocumentView,
    pub(super) language: Language,
    pub(super) palette: Palette,
    pub(super) dark: bool,
    pub(super) font_size: f32,
    pub(super) wrap: bool,
    pub(super) tab: usize,
    pub(super) focused: bool,
    pub(super) marks: Arc<Marks>,
    room: f32,
    pub(super) variables: Option<&'a [String]>,
    /// Sits in a surface of its own: nothing is painted behind the text and no header is pinned.
    pub(super) embedded: bool,
    pub(super) find: Option<(&'a str, FindOptions)>,
    report: Box<dyn Fn(Sent) -> M + 'a>,
}

/// An editor over a document's text and view state; `report` turns what the pointer does into messages.
#[allow(clippy::too_many_arguments)]
pub fn code_editor<'a, M>(
    buffer: &'a Buffer,
    selections: &'a Selections,
    view: &'a DocumentView,
    language: Language,
    palette: Palette,
    dark: bool,
    font_size: f32,
    report: impl Fn(Sent) -> M + 'a,
) -> CodeEditor<'a, M> {
    CodeEditor {
        buffer,
        selections,
        view,
        language,
        palette,
        dark,
        font_size,
        wrap: false,
        tab: 4,
        focused: false,
        marks: Arc::default(),
        room: 0.0,
        variables: None,
        embedded: false,
        find: None,
        report: Box::new(report),
    }
}

impl<'a, M> CodeEditor<'a, M> {
    /// Breaks long lines at the right edge.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// The width of a tab stop, in characters.
    pub fn tab(mut self, tab: usize) -> Self {
        self.tab = tab.max(1);
        self
    }

    /// Whether keys go here, which draws the caret.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// The signs and decorations of other parts of the app.
    pub fn marks(mut self, marks: Arc<Marks>) -> Self {
        self.marks = marks;
        self
    }

    /// Room above the first line for what floats over the text.
    pub fn room(mut self, room: f32) -> Self {
        self.room = room;
        self
    }

    /// Colours each `{{name}}`, by whether `known` holds its name.
    pub fn variables(mut self, known: &'a [String]) -> Self {
        self.variables = Some(known);
        self
    }

    /// Draws on the surface under it, for an editor inside another screen.
    pub fn embedded(mut self) -> Self {
        self.embedded = true;
        self
    }

    /// Lights every match of the find bar's query.
    pub fn find(mut self, find: Option<(&'a str, FindOptions)>) -> Self {
        self.find = find;
        self
    }

    fn prepare(&self, size: Size) -> std::sync::MutexGuard<'a, State> {
        let mut state = self.view.lock();
        state.prepare(
            self.buffer,
            self.selections.primary().head,
            Setup {
                language: self.language,
                dark: self.dark,
                font_size: self.font_size,
                wrap: self.wrap,
                tab: self.tab,
                size,
                room: self.room,
                plain: self.embedded || self.buffer.len_chars() > PLAIN_CHARS,
                lane: if self.embedded { 0.0 } else { BAR },
            },
        );
        state
    }

    /// The room the text is laid out in, which starts left of an embedded editor's own corner.
    fn frame(&self, bounds: Rectangle) -> Rectangle {
        let inset = if self.embedded { EMBED_INSET } else { 0.0 };
        Rectangle {
            x: bounds.x - inset,
            width: bounds.width + inset,
            ..bounds
        }
    }

    /// Composed typing: asks for it at the caret while focused, holds what is being composed
    /// and hands the finished text to the app. True when the event needs nothing more.
    fn composing(
        &self,
        local: &mut Local,
        event: &Event,
        bounds: Rectangle,
        shell: &mut Shell<'_, M>,
    ) -> bool {
        if !self.focused {
            local.preedit = None;
            return false;
        }
        match event {
            Event::Window(window::Event::RedrawRequested(_)) => {
                let head = self.selections.primary().head;
                if let Some(caret) = self.view.caret_at(self.buffer, head) {
                    shell.request_input_method(&InputMethod::Enabled {
                        cursor: Rectangle::new(
                            Point::new(bounds.x + caret.x, bounds.y + caret.top),
                            Size::new(1.0, caret.line),
                        ),
                        purpose: Purpose::Normal,
                        preedit: local.preedit.as_ref().map(Preedit::as_ref),
                    });
                }
                false
            }
            Event::InputMethod(event) if !shell.is_event_captured() => {
                match event {
                    input_method::Event::Preedit(content, selection) => {
                        local.preedit = (!content.is_empty()).then(|| Preedit {
                            content: content.clone(),
                            selection: selection.clone(),
                            text_size: Some(self.font_size.into()),
                        });
                    }
                    input_method::Event::Commit(text) => {
                        local.preedit = None;
                        self.view.put_composed(text);
                        shell.publish((self.report)(Sent::Composed));
                    }
                    input_method::Event::Opened | input_method::Event::Closed => {
                        local.preedit = None;
                    }
                }
                shell.capture_event();
                shell.request_redraw();
                true
            }
            // A key that is still composing is never a shortcut or an edit.
            Event::Keyboard(keyboard::Event::KeyPressed { .. }) if local.preedit.is_some() => {
                shell.capture_event();
                true
            }
            _ => false,
        }
    }

    fn offset_at(&self, state: &State, point: Point) -> usize {
        let row = state.row_at(point.y);
        let x = point.x - TEXT_LEFT + state.scroll.0;
        self.buffer
            .offset_of(state.position_on(self.buffer, row, x))
    }
}

#[derive(Default)]
pub(super) struct Local {
    pub(super) paint: draw::Cache,
    pub(super) sticky: draw::Cache,
    pub(super) pointer: Option<Point>,
    dragging: bool,
    /// The bar being dragged (true for the sideways one) and where it was grabbed.
    thumb: Option<(bool, f32)>,
    hovered: Option<usize>,
    last: Option<mouse::Click>,
    clicks: u8,
    modifiers: keyboard::Modifiers,
    /// The text being composed, not yet part of the document.
    preedit: Option<Preedit>,
}

/// The sideways and downward scroll thumbs, in the widget's own coordinates.
pub(super) fn thumbs(state: &State, size: Size) -> [Option<Rectangle>; 2] {
    let (max_x, max_y) = state.limits();
    let down = (max_y > 0.0).then(|| {
        let length = (size.height * size.height / (size.height + max_y)).max(24.0);
        let at = (size.height - length) * state.scroll.1 / max_y;
        Rectangle::new(Point::new(size.width - BAR, at), Size::new(BAR, length))
    });
    let side = (max_x > 0.0).then(|| {
        let room = size.width - TEXT_LEFT;
        let length = (room * room / (room + max_x)).max(24.0);
        let at = TEXT_LEFT + (room - length) * state.scroll.0 / max_x;
        Rectangle::new(Point::new(at, size.height - BAR), Size::new(length, BAR))
    });
    [side, down]
}

impl<M> Widget<M, Theme, Renderer> for CodeEditor<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Local>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Local::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        let frame = self.frame(Rectangle::with_size(size));
        self.prepare(frame.size()).colour(self.buffer);
        layout::Node::new(size)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let local = tree.state.downcast_mut::<Local>();
        let bounds = self.frame(layout.bounds());
        let inside = cursor
            .position_in(layout.bounds())
            .map(|point| Point::new(point.x + layout.bounds().x - bounds.x, point.y));
        let anywhere = cursor
            .position()
            .map(|point| Point::new(point.x - bounds.x, point.y - bounds.y));
        if self.composing(local, event, bounds, shell) {
            return;
        }
        let mut state = self.prepare(bounds.size());
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                local.modifiers = *modifiers;
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                if !state.colour(self.buffer) {
                    shell.request_redraw();
                }
                if let Some(point) = anywhere.filter(|_| local.dragging) {
                    let beyond =
                        |at: f32, low: f32, high: f32| (at - low).min(0.0) + (at - high).max(0.0);
                    let dx = beyond(point.x, TEXT_LEFT, bounds.width - 16.0);
                    let dy = beyond(point.y, 12.0, bounds.height - 12.0);
                    let before = state.scroll;
                    state.scroll.0 += dx.clamp(-40.0, 40.0) / 2.0;
                    state.scroll.1 += dy.clamp(-60.0, 60.0) / 2.0;
                    state.clamp();
                    if state.scroll != before {
                        let offset = self.offset_at(&state, point);
                        state.by_pointer = true;
                        shell.publish((self.report)(Sent::Drag { offset }));
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if inside.is_some() => {
                let line = line_height(self.font_size);
                let (mut x, mut y) = match *delta {
                    ScrollDelta::Lines { x, y } => (x * line * 3.0, y * line * 3.0),
                    ScrollDelta::Pixels { x, y } => (x, y),
                };
                if local.modifiers.shift() && x == 0.0 {
                    (x, y) = (y, 0.0);
                }
                state.scroll = (state.scroll.0 - x, state.scroll.1 - y);
                state.clamp();
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if inside.is_some() || local.pointer.is_some() {
                    shell.request_redraw();
                }
                local.pointer = inside;
                if let (Some((side, grab)), Some(point)) = (local.thumb, anywhere) {
                    let (max_x, max_y) = state.limits();
                    {
                        let [across, down] = thumbs(&state, bounds.size());
                        if let Some(thumb) = across.filter(|_| side) {
                            let room = bounds.width - TEXT_LEFT - thumb.width;
                            state.scroll.0 = (point.x - grab - TEXT_LEFT) / room.max(1.0) * max_x;
                        } else if let Some(thumb) = down.filter(|_| !side) {
                            let room = bounds.height - thumb.height;
                            state.scroll.1 = (point.y - grab) / room.max(1.0) * max_y;
                        }
                    }
                    state.clamp();
                    shell.request_redraw();
                } else if local.dragging {
                    if let Some(point) = anywhere {
                        let offset = self.offset_at(&state, point);
                        state.by_pointer = true;
                        shell.publish((self.report)(Sent::Drag { offset }));
                    }
                } else if let Some(point) = inside.filter(|point| point.x >= TEXT_LEFT) {
                    let offset = self.offset_at(&state, point);
                    if local.hovered != Some(offset) {
                        local.hovered = Some(offset);
                        shell.publish((self.report)(Sent::Hover { offset }));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) => {
                let Some(point) = inside else {
                    if self.focused {
                        shell.publish((self.report)(Sent::Blur));
                    }
                    return;
                };
                shell.capture_event();
                shell.request_redraw();
                {
                    let [across, down] = thumbs(&state, bounds.size());
                    if let Some(thumb) = down.filter(|thumb| thumb.contains(point)) {
                        local.thumb = Some((false, point.y - thumb.y));
                        return;
                    }
                    if let Some(thumb) = across.filter(|thumb| thumb.contains(point)) {
                        local.thumb = Some((true, point.x - thumb.x));
                        return;
                    }
                }
                let under = (point.y - self.room) / line_height(self.font_size);
                if let Some(&line) = (under >= 0.0)
                    .then(|| state.sticky())
                    .as_ref()
                    .and_then(|held| held.get(under as usize))
                {
                    drop(state);
                    self.view.reveal();
                    shell.publish((self.report)(Sent::Press {
                        offset: self.buffer.line_start(line).unwrap_or(0),
                        clicks: 1,
                    }));
                    return;
                }
                let row = state.row_at(point.y);
                let (line, sub) = state.rows.line_at(row);
                if point.x < TEXT_LEFT - 2.0 {
                    // There is no line there to mark or fold.
                    if state.below_text(point.y) {
                        return;
                    }
                    let foldable = point.x >= draw::FOLD_LEFT
                        && sub == 0
                        && dawsha_editor::structure::foldable(self.buffer, line, self.tab);
                    if foldable {
                        let folded = state.folds.contains(&line);
                        drop(state);
                        self.view.set_fold(self.buffer, line, !folded);
                        if !folded {
                            shell.publish((self.report)(Sent::Folded { line }));
                        }
                        return;
                    }
                    let signs = self.marks.lines.get(&line);
                    let part = if point.x >= NUMBER_WIDTH
                        && signs.is_some_and(|signs| signs.change.is_some())
                    {
                        Part::Change
                    } else if point.x < draw::GLYPH_RIGHT {
                        if signs.is_some_and(|signs| signs.test.is_some()) {
                            Part::Test
                        } else {
                            Part::Breakpoint
                        }
                    } else {
                        Part::Number
                    };
                    let marked = signs.is_some_and(|signs| signs.breakpoint.is_some());
                    let part = if part == Part::Breakpoint && marked && local.modifiers.shift() {
                        Part::Menu
                    } else {
                        part
                    };
                    let at = cursor.position().unwrap_or(Point::ORIGIN);
                    shell.publish((self.report)(Sent::Gutter { line, part, at }));
                    return;
                }
                let click = mouse::Click::new(point, Button::Left, local.last);
                local.clicks = match click.kind() {
                    mouse::click::Kind::Single => 1,
                    mouse::click::Kind::Double => 2,
                    mouse::click::Kind::Triple => 3,
                };
                local.last = Some(click);
                local.dragging = !local.modifiers.alt();
                let offset = self.offset_at(&state, point);
                state.by_pointer = true;
                shell.publish((self.report)(Sent::Press {
                    offset,
                    clicks: local.clicks,
                }));
            }
            Event::Mouse(mouse::Event::ButtonPressed(Button::Right)) => {
                if let Some((point, at)) = inside.zip(cursor.position()) {
                    if point.x < TEXT_LEFT - 2.0 {
                        let line = state.rows.line_at(state.row_at(point.y)).0;
                        shell.publish((self.report)(Sent::Gutter {
                            line,
                            part: Part::Menu,
                            at,
                        }));
                        shell.capture_event();
                        return;
                    }
                    let offset = self.offset_at(&state, point);
                    shell.publish((self.report)(Sent::Context { offset, at }));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)) => {
                if local.dragging {
                    shell.publish((self.report)(Sent::Release));
                }
                local.dragging = false;
                local.thumb = None;
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = self.frame(layout.bounds());
        let inside = cursor
            .position_in(layout.bounds())
            .map(|point| Point::new(point.x + layout.bounds().x - bounds.x, point.y));
        match inside {
            Some(point) if point.x >= TEXT_LEFT && point.x < bounds.width - BAR => {
                mouse::Interaction::Text
            }
            Some(point) if point.x < draw::GLYPH_RIGHT || point.x >= NUMBER_WIDTH => {
                mouse::Interaction::Pointer
            }
            _ => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let local = tree.state.downcast_ref::<Local>();
        let state = self.view.lock();
        draw::draw(self, &state, local, renderer, self.frame(layout.bounds()));
    }
}

impl<'a, M: 'a> From<CodeEditor<'a, M>> for Element<'a, M> {
    fn from(editor: CodeEditor<'a, M>) -> Self {
        Element::new(editor)
    }
}
