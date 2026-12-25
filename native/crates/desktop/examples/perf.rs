//! Times the parts of the window and the terminal that cost most, without a window or a supervisor. Run it with
//! `cargo run --release -p dawsha-desktop --example perf`; cargo keeps its data in a test home. It prints
//! times and asserts nothing, so it is never a flaky check.

use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_core::snapshot::{Cursor, Delta, Snapshot};
use dawsha_core::style::{Color, Look, Run};
use dawsha_desktop::app::{apply, update, App, Layout, Msg};
use dawsha_desktop::redraw::{settle, Cause};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::view::view;
use iced::advanced::renderer::{Headless, Style};
use iced::{mouse, window, Color as Ink, Pixels, Size, Theme};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::io::Write;
use std::time::{Duration, Instant};

const COLS: u16 = 160;
const ROWS: u16 = 45;

fn line(session: u64, number: u64) -> (String, Vec<Run>) {
    let text = match number % 5 {
        0 => {
            format!("  Edit src/app/feature_{session}.rs:{number} updated the handler and its test")
        }
        1 => format!("    let value_{number} = state.items.iter().filter(|i| i.ready).count();"),
        2 => format!("* Working on step {number} (esc to interrupt)  12.4k tokens"),
        3 => format!("test result: ok. {number} passed; 0 failed; 0 ignored; finished in 0.42s"),
        _ => String::new(),
    };
    let run = |len, fg| Run {
        len,
        look: Look {
            fg,
            ..Look::default()
        },
    };
    let styles = match number % 5 {
        0 => vec![run(6, Color::Indexed(2)), run(40, Color::Default)],
        1 => vec![
            run(7, Color::Indexed(4)),
            run(12, Color::Indexed(3)),
            run(50, Color::Default),
        ],
        _ => Vec::new(),
    };
    (text, styles)
}

fn screen(session: u64, from: u64) -> (Vec<String>, Vec<Vec<Run>>) {
    (from..from + u64::from(ROWS))
        .map(|number| line(session, number))
        .unzip()
}

fn app_with(count: u64) -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.window = Size::new(1440.0, 900.0);
    let folder = std::env::temp_dir().to_string_lossy().into_owned();
    for id in 1..=count {
        let session = SessionId(id);
        apply(
            &mut app,
            Message::Info {
                session,
                command: "claude.exe".into(),
            },
        );
        let (lines, styles) = screen(id, 0);
        apply(
            &mut app,
            Message::Snapshot(Snapshot {
                session,
                generation: 1,
                seq: 0,
                cols: COLS,
                rows: ROWS,
                lines,
                styles,
                cursor: Cursor {
                    row: ROWS - 1,
                    col: 0,
                },
            }),
        );
        let _ = apply(
            &mut app,
            Message::Started {
                session,
                pid: 12,
                started_at: 1,
                cwd: folder.clone(),
            },
        );
    }
    app.unsent.clear();
    let _ = update(&mut app, Msg::SetLayout(Layout::Grid));
    app
}

/// Scrolls every pane up one line, as streaming output does.
fn print_line(app: &mut App, step: u64) {
    let panes: Vec<(SessionId, u64)> = app
        .panes
        .iter()
        .map(|pane| (pane.snapshot.session, pane.snapshot.seq))
        .collect();
    for (session, seq) in panes {
        let (lines, styles) = screen(session.0, step);
        apply(
            app,
            Message::Delta(Delta {
                session,
                generation: 1,
                seq: seq + 1,
                rows: lines
                    .into_iter()
                    .enumerate()
                    .map(|(row, text)| (row as u16, text))
                    .collect(),
                styles,
                cursor: Cursor {
                    row: ROWS - 1,
                    col: 0,
                },
            }),
        );
    }
}

/// The median and the 95th percentile of `times`, in milliseconds.
fn spread(mut times: Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], times[times.len() * 95 / 100])
}

fn timed(times: &mut Vec<f64>, work: impl FnOnce()) {
    let began = Instant::now();
    work();
    times.push(began.elapsed().as_secs_f64() * 1000.0);
}

fn row(name: &str, times: Vec<f64>) {
    let (median, high) = spread(times);
    println!("{name:<52} median {median:>9.3} ms   p95 {high:>9.3} ms");
}

fn window_times(renderer: &mut iced::Renderer, count: u64) {
    let mut app = app_with(count);
    for _ in 0..3 {
        let _ = update(&mut app, Msg::Tick);
    }
    let mut ticks = Vec::new();
    for _ in 0..200 {
        timed(&mut ticks, || drop(update(&mut app, Msg::Tick)));
    }
    row(
        &format!("{count:>2} sessions: idle tick, update only"),
        ticks,
    );

    let size = Size::new(1440.0, 900.0);
    let mut cache = Cache::new();
    for streaming in [false, true] {
        let (mut built, mut laid, mut drawn) = (Vec::new(), Vec::new(), Vec::new());
        for step in 0..120 {
            if streaming {
                print_line(&mut app, step);
            }
            let began = Instant::now();
            let element = view(&app, window::Id::unique());
            built.push(began.elapsed().as_secs_f64() * 1000.0);
            let began = Instant::now();
            let mut ui = UserInterface::build(element, size, std::mem::take(&mut cache), renderer);
            laid.push(began.elapsed().as_secs_f64() * 1000.0);
            timed(&mut drawn, || {
                ui.draw(
                    renderer,
                    &Theme::Dark,
                    &Style {
                        text_color: Ink::WHITE,
                    },
                    mouse::Cursor::Unavailable,
                );
            });
            cache = ui.into_cache();
        }
        let kind = if streaming { "streaming" } else { "unchanged" };
        row(&format!("{count:>2} sessions, {kind}: view"), built);
        row(&format!("{count:>2} sessions, {kind}: layout"), laid);
        row(&format!("{count:>2} sessions, {kind}: draw"), drawn);
    }
}

fn terminal_times() {
    let mut screen = dawsha_terminal::screen::Screen::new(200, 50);
    let mut output = Vec::new();
    for number in 0..40_000_u32 {
        let _ = write!(
            output,
            "\x1b[32m{number:>6}\x1b[0m compiling crate number {number} of the workspace \x1b[1;34msrc/lib.rs\x1b[0m\r\n"
        );
    }
    let began = Instant::now();
    for chunk in output.chunks(8192) {
        screen.feed(chunk);
    }
    let megabytes = output.len() as f64 / 1_048_576.0;
    println!(
        "terminal parsing: {megabytes:.1} MB at {:.0} MB/s",
        megabytes / began.elapsed().as_secs_f64()
    );
    let mut reads = Vec::new();
    for _ in 0..500 {
        timed(&mut reads, || {
            std::hint::black_box(screen.lines_and_styles());
        });
    }
    row("supervisor: read one 200x50 screen, rows and looks", reads);
    let mut idle = Vec::new();
    let seen = screen.revision();
    for _ in 0..500 {
        timed(&mut idle, || {
            std::hint::black_box(screen.revision() != seen);
        });
    }
    row("supervisor: the same screen, untouched", idle);
}

fn chat_times() {
    let folder = std::env::temp_dir().join(format!("dawsha-perf-{}", std::process::id()));
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let path = folder.join("session.jsonl");
    let entry = |number: u32| {
        let text = "The handler now checks the input before it saves. ".repeat(12);
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"2026-01-01T10:00:00Z\",\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"{number} {text}\"}}]}}}}\n"
        )
    };
    let body: String = (0..6000).map(entry).collect();
    if std::fs::write(&path, &body).is_err() {
        return;
    }
    let mut follower =
        dawsha_chat::follow::Follower::new("claude", "C:\\work", &path, 4 * 1024 * 1024);
    let mut first = Vec::new();
    timed(&mut first, || drop(follower.refresh()));
    row("chat log: first read of a long log", first);
    let mut same = Vec::new();
    let mut grown = Vec::new();
    for number in 0..200 {
        timed(&mut same, || drop(follower.refresh()));
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(&path) {
            let _ = file.write_all(entry(number).as_bytes());
        }
        timed(&mut grown, || drop(follower.refresh()));
    }
    row("chat log: refresh, nothing new", same);
    row("chat log: refresh, one message more", grown);
    let text: usize = follower.turns().iter().map(|turn| turn.text.len()).sum();
    let mut copies = Vec::new();
    for _ in 0..200 {
        timed(&mut copies, || {
            std::hint::black_box(follower.turns().to_vec());
        });
    }
    row("chat log: copy of the kept turns", copies);
    println!(
        "chat log: {} turns kept, {} KB of text",
        follower.turns().len(),
        text / 1024
    );
    let _ = std::fs::remove_dir_all(&folder);
}

/// Ten seconds of the clock with both windows open: how often each would be repainted. Before the windows were told
/// apart, every message repainted both, so the message rate was each window's repaint rate.
fn repaint_counts(printing: u64, label: &str) {
    let mut app = app_with(3);
    let _ = update(&mut app, Msg::SetLayout(Layout::Focus));
    app.focused = 0;
    app.main_window = Some(window::Id::unique());
    app.mini_window = Some(window::Id::unique());
    let start = Instant::now();
    let (mut messages, mut main, mut mini) = (0_u32, 0_u32, 0_u32);
    for millis in 1..=10_000_u64 {
        let cause = if millis % 125 == 0 {
            Cause::Clock
        } else if millis % 16 == 0 {
            let seq = app.panes[printing as usize].snapshot.seq + 1;
            apply(
                &mut app,
                Message::Delta(Delta {
                    session: SessionId(printing + 1),
                    generation: 1,
                    seq,
                    rows: vec![(0, line(printing, seq).0)],
                    styles: Vec::new(),
                    cursor: Cursor { row: 0, col: 0 },
                }),
            );
            Cause::Output
        } else {
            continue;
        };
        messages += 1;
        settle(&mut app, cause, start + Duration::from_millis(millis));
        main += u32::from(std::mem::take(&mut app.redraw.main));
        mini += u32::from(std::mem::take(&mut app.redraw.mini));
    }
    println!(
        "{label}: {} messages/s, repaints/s: main {:.1}, mini {:.1}",
        messages / 10,
        f64::from(main) / 10.0,
        f64::from(mini) / 10.0
    );
}

fn main() {
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ));
    let Some(mut renderer) = renderer else {
        eprintln!("no software renderer");
        return;
    };
    repaint_counts(0, "a visible pane printing");
    repaint_counts(1, "a hidden pane printing");
    terminal_times();
    chat_times();
    for count in [1, 9, 20] {
        window_times(&mut renderer, count);
    }
}
