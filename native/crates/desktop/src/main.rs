//! Dawsha Native (preview): terminal panes for shells and coding agents, drawn from a supervisor
//! process that keeps sessions alive when this window closes.
#![windows_subsystem = "windows"]

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::Snapshot;
use dawsha_desktop::input::{bytes_for, is_paste, paste_bytes};
use dawsha_desktop::layout::{grid, term_size, Rect};
use dawsha_desktop::link::Link;
use iced::widget::{button, column, container, rich_text, row, span, text, Column};
use iced::{
    keyboard, time, window, Background, Color, Element, Font, Length, Size, Subscription, Task,
};
use std::time::Duration;

const CELL_W: f32 = 8.4;
const CELL_H: f32 = 18.0;
const FONT_SIZE: f32 = 14.0;
const PAD: f32 = 8.0;
const GAP: f32 = 6.0;
const TOOLBAR_H: f32 = 44.0;

const AGENTS: [(&str, &str, &str); 4] = [
    ("Shell", "DAWSHA_NATIVE_SHELL", ""),
    ("Claude Code", "DAWSHA_NATIVE_CLAUDE", "claude"),
    ("Codex", "DAWSHA_NATIVE_CODEX", "codex"),
    ("Antigravity", "DAWSHA_NATIVE_AGY", "agy"),
];

struct Pane {
    snapshot: Snapshot,
    /// Claude Code prints right-to-left text already laid out (visual order); its lines are turned
    /// back into reading order before drawing, because the text shaper lays them out again.
    visual_order: bool,
    /// Set when the program ended: the pane stays, showing its last screen, until dismissed.
    exit: Option<Option<i32>>,
}

struct App {
    link: Option<Link>,
    status: String,
    panes: Vec<Pane>,
    focused: usize,
    window: Size,
    commands: std::collections::HashMap<SessionId, String>,
}

#[derive(Debug, Clone)]
enum Msg {
    Tick,
    Start(usize),
    Focus(usize),
    Key(keyboard::Event),
    Paste(Option<String>),
    Resized(Size),
}

fn boot() -> (App, Task<Msg>) {
    let (link, status) = match Link::open() {
        Ok(link) => (Some(link), String::new()),
        Err(e) => (None, format!("Could not reach the session supervisor: {e}")),
    };
    (
        App {
            link,
            status,
            panes: Vec::new(),
            focused: 0,
            window: Size::new(1280.0, 800.0),
            commands: std::collections::HashMap::new(),
        },
        Task::none(),
    )
}

fn update(app: &mut App, msg: Msg) -> Task<Msg> {
    match msg {
        Msg::Tick => drain(app),
        Msg::Start(i) => start(app, i),
        Msg::Focus(i) => app.focused = i,
        Msg::Key(event) if is_paste(&event) => return iced::clipboard::read().map(Msg::Paste),
        Msg::Key(event) => {
            if let Some(bytes) = bytes_for(&event) {
                send_input(app, bytes);
            }
        }
        Msg::Paste(Some(text)) => send_input(app, paste_bytes(&text)),
        Msg::Paste(None) => {}
        Msg::Resized(size) => {
            app.window = size;
            resize_all(app);
        }
    }
    Task::none()
}

fn send_input(app: &mut App, bytes: Vec<u8>) {
    // An ended pane takes no input: Enter or Escape dismisses it, other keys do nothing.
    if app.panes.get(app.focused).is_some_and(|p| p.exit.is_some()) {
        if bytes == b"\r" || bytes == b"\x1b" {
            app.panes.remove(app.focused);
            app.focused = app.focused.min(app.panes.len().saturating_sub(1));
            resize_all(app);
        }
        return;
    }
    if let (Some(link), Some(pane)) = (app.link.as_ref(), app.panes.get(app.focused)) {
        link.send(&Message::Input {
            session: pane.snapshot.session,
            bytes,
        });
    }
}

fn start(app: &mut App, index: usize) {
    let Some(link) = app.link.as_ref() else {
        return;
    };
    let (_, var, default) = AGENTS[index];
    let program = std::env::var(var)
        .ok()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| {
            if default.is_empty() {
                default_shell()
            } else {
                default.to_string()
            }
        });
    let (cols, rows) = next_size(app);
    let (program, args) = if index == 0 {
        (program, vec![])
    } else {
        ("cmd.exe".to_string(), vec!["/k".to_string(), program])
    };
    link.send(&Message::Spawn {
        program,
        args,
        cols,
        rows,
    });
}

/// PowerShell 7 when it is installed, otherwise the Windows PowerShell every Windows has.
fn default_shell() -> String {
    let on_path = |exe: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file()))
    };
    if on_path("pwsh.exe") {
        "pwsh.exe".into()
    } else {
        "powershell.exe".into()
    }
}

fn next_size(app: &App) -> (u16, u16) {
    let rects = grid(app.panes.len() + 1, content_area(app.window), GAP);
    rects
        .last()
        .map_or((80, 24), |r| term_size(*r, CELL_W, CELL_H, PAD))
}

fn content_area(window: Size) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        w: (window.width - 2.0 * GAP).max(1.0),
        h: (window.height - TOOLBAR_H - 2.0 * GAP).max(1.0),
    }
}

fn resize_all(app: &mut App) {
    let Some(link) = app.link.as_ref() else {
        return;
    };
    let rects = grid(app.panes.len(), content_area(app.window), GAP);
    for (pane, rect) in app.panes.iter().zip(rects) {
        let (cols, rows) = term_size(rect, CELL_W, CELL_H, PAD);
        if pane.exit.is_none() && (cols, rows) != (pane.snapshot.cols, pane.snapshot.rows) {
            link.send(&Message::Resize {
                session: pane.snapshot.session,
                cols,
                rows,
            });
        }
    }
}

fn drain(app: &mut App) {
    let Some(link) = app.link.as_ref() else {
        return;
    };
    let messages: Vec<Message> = link.inbox.try_iter().collect();
    let mut changed = false;
    for message in messages {
        changed |= apply(app, message);
    }
    if changed {
        resize_all(app);
    }
}

fn apply(app: &mut App, message: Message) -> bool {
    match message {
        Message::Snapshot(snapshot) => match position(app, snapshot.session) {
            Some(i) => app.panes[i].snapshot = snapshot,
            None => {
                let visual_order = app
                    .commands
                    .get(&snapshot.session)
                    .is_some_and(|c| is_claude(c));
                app.panes.push(Pane {
                    snapshot,
                    visual_order,
                    exit: None,
                });
                app.focused = app.panes.len() - 1;
                return true;
            }
        },
        Message::Delta(delta) => {
            if let Some(i) = position(app, delta.session) {
                if let Ok(next) = app.panes[i].snapshot.apply(&delta) {
                    app.panes[i].snapshot = next;
                } else {
                    app.panes[i].snapshot.seq = delta.seq;
                }
            }
        }
        Message::Exit { session, code } => {
            if let Some(i) = position(app, session) {
                app.panes[i].exit = Some(code);
            }
        }
        Message::Info { session, command } => {
            if let Some(i) = position(app, session) {
                app.panes[i].visual_order = is_claude(&command);
            }
            app.commands.insert(session, command);
        }
        Message::Bye => {
            app.link = None;
            app.status = "This window was replaced by a newer Dawsha Native window.".into();
        }
        _ => {}
    }
    false
}

/// Whether a session runs Claude Code, which prints Arabic in visual order. Only the program that
/// is launched counts (after `cmd.exe /k` or `/c`), not folder names in its path.
pub(crate) fn is_claude(command: &str) -> bool {
    let stem = |t: &str| {
        let name = t
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(t)
            .to_ascii_lowercase();
        name.split('.').next().unwrap_or_default().to_string()
    };
    command
        .split_whitespace()
        .find(|t| !t.starts_with('/') && stem(t) != "cmd")
        .is_some_and(|t| stem(t) == "claude")
}

fn position(app: &App, session: SessionId) -> Option<usize> {
    app.panes.iter().position(|p| p.snapshot.session == session)
}

fn view(app: &App) -> Element<'_, Msg> {
    let mut bar = row![]
        .spacing(8)
        .padding(6)
        .height(Length::Fixed(TOOLBAR_H));
    for (i, (label, _, _)) in AGENTS.iter().enumerate() {
        bar = bar.push(
            button(text(*label).size(14)).on_press_maybe(app.link.as_ref().map(|_| Msg::Start(i))),
        );
    }
    if !app.status.is_empty() {
        bar = bar.push(text(app.status.clone()).size(14));
    }
    let rects = grid(app.panes.len(), content_area(app.window), GAP);
    let mut body = iced::widget::Stack::new()
        .width(Length::Fill)
        .height(Length::Fill);
    for (i, (pane, rect)) in app.panes.iter().zip(rects).enumerate() {
        body = body.push(
            container(pane_view(pane, i == app.focused, i)).padding(iced::Padding {
                top: rect.y,
                left: rect.x,
                right: 0.0,
                bottom: 0.0,
            }),
        );
    }
    if app.panes.is_empty() && app.link.is_some() {
        body = body.push(
            container(text("Start a shell or an agent from the bar above.").size(16))
                .center(Length::Fill),
        );
    }
    column![bar, container(body).padding(GAP)].into()
}

fn pane_view(pane: &Pane, focused: bool, index: usize) -> Element<'_, Msg> {
    let snap = &pane.snapshot;
    let lines: Column<'_, Msg> =
        Column::with_children(snap.lines.iter().enumerate().map(|(row, line)| {
            let line = display_line(line, pane.visual_order);
            if focused
                && pane.exit.is_none()
                && usize::from(snap.cursor.row) == row
                && !dawsha_terminal::bidi::has_arabic(&line)
            {
                cursor_line(line, usize::from(snap.cursor.col))
            } else {
                text(line)
                    .font(Font::MONOSPACE)
                    .size(FONT_SIZE)
                    .line_height(iced::Pixels(CELL_H))
                    .into()
            }
        }));
    let lines = match pane.exit {
        Some(code) => Column::new()
            .push(
                text(match code {
                    Some(c) => format!("Ended with code {c}. Press Enter to close."),
                    None => "Ended. Press Enter to close.".to_string(),
                })
                .size(FONT_SIZE)
                .color(Color::from_rgb8(0xd9, 0xb3, 0x6a)),
            )
            .push(lines),
        None => lines,
    };
    let border = if pane.exit.is_some() {
        Color::from_rgb8(0xb0, 0x8a, 0x3e)
    } else if focused {
        Color::from_rgb8(0x2f, 0xb3, 0x80)
    } else {
        Color::from_rgb8(0x44, 0x44, 0x44)
    };
    let w = f32::from(snap.cols) * CELL_W + 2.0 * PAD;
    let h = f32::from(snap.rows) * CELL_H + 2.0 * PAD;
    button(
        container(lines)
            .padding(PAD)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .style(move |_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(0x14, 0x14, 0x14))),
                text_color: Some(Color::from_rgb8(0xe6, 0xe6, 0xe6)),
                border: iced::Border {
                    color: border,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                ..container::Style::default()
            }),
    )
    .padding(0)
    .style(|_, _| button::Style::default())
    .on_press(Msg::Focus(index))
    .into()
}

/// The text to draw for one row. The text shaper applies the bidi algorithm, so a visual-order
/// row (Claude Code lays out right-to-left text itself) is first put back into reading order; the
/// shaper then draws it the way Claude did. Rows from other programs are already in reading order.
fn display_line(line: &str, visual_order: bool) -> String {
    if visual_order {
        dawsha_terminal::bidi::logical_from_visual(line)
    } else {
        line.to_string()
    }
}

fn cursor_line<'a>(line: String, col: usize) -> Element<'a, Msg> {
    let chars: Vec<char> = line.chars().collect();
    let before: String = chars.iter().take(col).collect();
    let at: String = chars.get(col).map_or(" ".to_string(), |c| c.to_string());
    let after: String = chars.iter().skip(col + 1).collect();
    let spans: Vec<iced::widget::text::Span<'_, (), Font>> = vec![
        span(before).font(Font::MONOSPACE),
        span(at)
            .font(Font::MONOSPACE)
            .background(Color::from_rgb8(0x2f, 0xb3, 0x80))
            .color(Color::BLACK),
        span(after).font(Font::MONOSPACE),
    ];
    rich_text(spans)
        .size(FONT_SIZE)
        .line_height(iced::Pixels(CELL_H))
        .into()
}

fn subscription(_: &App) -> Subscription<Msg> {
    Subscription::batch([
        time::every(Duration::from_millis(16)).map(|_| Msg::Tick),
        keyboard::listen().map(Msg::Key),
        window::resize_events().map(|(_, size)| Msg::Resized(size)),
    ])
}

fn main() -> iced::Result {
    iced::application(boot, update, view)
        .subscription(subscription)
        .title("Dawsha Native (preview)")
        .window_size(Size::new(1280.0, 800.0))
        .theme(|_: &App| iced::Theme::Dark)
        .run()
}

#[cfg(test)]
mod tests {
    use super::{display_line, is_claude};

    #[test]
    fn claude_commands_are_recognised() {
        assert!(is_claude("cmd.exe /k claude"));
        assert!(is_claude("cmd.exe /k C:\\tools\\claude.cmd"));
        assert!(is_claude("C:/x/claude.exe --resume"));
        assert!(!is_claude("cmd.exe /k codex"));
        assert!(!is_claude("cmd.exe /k claudette"));
    }

    #[test]
    fn folders_named_claude_do_not_count() {
        assert!(!is_claude("C:\\Temp\\claude\\s\\shell.cmd"));
        assert!(!is_claude("cmd.exe /k C:\\Users\\me\\.claude\\codex.cmd"));
        assert!(is_claude("cmd.exe /k C:\\Temp\\claude\\fake\\claude.cmd"));
    }

    #[test]
    fn claude_rows_go_back_to_reading_order_for_the_shaper() {
        let logical = "مرحبا بالعالم";
        let visual = dawsha_terminal::bidi::visual_from_logical(logical);
        assert_eq!(display_line(&visual, true), logical);
        assert_eq!(display_line(logical, false), logical);
        assert_eq!(display_line("plain", true), "plain");
    }
}
