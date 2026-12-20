//! Drawing: the top bar, the session list, the pane grid and the dialogs, in Quiet Slate.

use crate::app::{confirm_name, App, Layout, Msg, LAUNCHERS};
use crate::paint::paint;
use crate::pane::{Kind, Pane};
use crate::selection::Point;
use crate::settings::Theme;
use crate::theme::{
    mark, palette, Palette, GAP, PANE_HEADER, PANE_PAD, RADIUS_CONTROL, RADIUS_POP, SIDEBAR,
    TOP_BAR,
};
use dawsha_core::style::{is_plain, look_at, Look, Run};
use iced::widget::text::Span;
use iced::widget::{
    button, center, column, container, mouse_area, opaque, rich_text, row, span, stack, text,
    Column, Space,
};
use iced::{Background, Border, Color, Element, Font, Length, Padding};

/// The whole window.
pub fn view(app: &App) -> Element<'_, Msg> {
    let p = palette(app.settings.theme);
    let body = row![sidebar(app, p), grid(app, p)].height(Length::Fill);
    let page = container(column![top_bar(app, p), body])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| surface(p.bg, None));
    let mut layers = stack![page];
    if app.show_settings {
        layers = layers.push(settings_panel(app, p));
    }
    if app.show_folders {
        layers = layers.push(folder_menu(app, p));
    }
    if app.show_resume {
        layers = layers.push(resume_menu(app, p));
    }
    if let Some(name) = confirm_name(app) {
        layers = layers.push(confirm_dialog(name, p));
    }
    if let Some(action) = app.confirm_bridge {
        layers = layers.push(bridge_dialog(action, p));
    }
    layers.into()
}

fn top_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    let theme = app.settings.theme;
    let mut bar = row![text("Dawsha").size(14).font(bold()).color(p.text)]
        .spacing(8)
        .padding(Padding::from([0.0, 12.0]))
        .height(Length::Fixed(TOP_BAR))
        .align_y(iced::Alignment::Center);
    bar = bar.push(Space::new().width(Length::Fixed(8.0)));
    let folder = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    bar = bar.push(
        button(
            row![
                text("Folder").size(12).color(p.text3),
                text(folder).size(13),
                text("▾").size(11).color(p.text3)
            ]
            .spacing(6),
        )
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| control(p, status, app.show_folders))
        .on_press(Msg::ToggleFolders),
    );
    bar = bar.push(
        button(text("Resume").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, app.show_resume))
            .on_press_maybe(app.link.as_ref().map(|_| Msg::ToggleResume)),
    );
    for (i, (kind, _, _)) in LAUNCHERS.iter().enumerate() {
        let label = row![mark_view(*kind, theme), text(kind.label()).size(13)]
            .spacing(7)
            .align_y(iced::Alignment::Center);
        bar = bar.push(
            button(label)
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, false))
                .on_press_maybe(app.link.as_ref().map(|_| Msg::Start(i))),
        );
    }
    bar = bar.push(Space::new().width(Length::Fill));
    bar = bar.push(segment(
        "Grid",
        app.layout == Layout::Grid,
        Msg::SetLayout(Layout::Grid),
        p,
    ));
    bar = bar.push(segment(
        "Focus",
        app.layout == Layout::Focus,
        Msg::SetLayout(Layout::Focus),
        p,
    ));
    bar = bar.push(Space::new().width(Length::Fixed(8.0)));
    if !app.status.is_empty() {
        let note = row![
            text(app.status.clone())
                .size(12)
                .color(p.err)
                .wrapping(iced::widget::text::Wrapping::None),
            button(text("×").size(13).color(p.err))
                .padding(Padding::from([0.0, 6.0]))
                .style(|_, _| button::Style::default())
                .on_press(Msg::DismissStatus),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        bar = bar.push(container(note).max_width(520.0).clip(true));
    }
    bar = bar.push(
        button(text("Settings").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, app.show_settings))
            .on_press(Msg::ToggleSettings),
    );
    container(bar)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.chrome)),
            border: Border {
                color: p.line,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn sidebar(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut list = Column::new().spacing(2).padding(Padding::from([10.0, 8.0]));
    list = list.push(
        container(text("SESSIONS").size(11).color(p.text3)).padding(Padding::from([0.0, 6.0])),
    );
    if app.panes.is_empty() {
        list = list.push(
            container(text("None running").size(12).color(p.text3))
                .padding(Padding::from([6.0, 6.0])),
        );
    }
    for (i, pane) in app.panes.iter().enumerate() {
        list = list.push(session_row(app, pane, i, p));
    }
    container(list)
        .width(Length::Fixed(SIDEBAR))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.chrome)),
            border: Border {
                color: p.line,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn session_row<'a>(app: &'a App, pane: &'a Pane, i: usize, p: Palette) -> Element<'a, Msg> {
    let focused = i == app.focused;
    let content = row![
        mark_view(pane.kind, app.settings.theme),
        text(pane.name.clone())
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        status_pill(pane, p),
        close_button(i, p),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    button(content)
        .width(Length::Fill)
        .padding(Padding::from([5.0, 6.0]))
        .style(move |_, status| row_style(p, status, focused))
        .on_press(Msg::Focus(i))
        .into()
}

fn status_pill(pane: &Pane, p: Palette) -> Element<'_, Msg> {
    let (label, color) = match pane.exit {
        Some(Some(0)) => ("Done".to_string(), p.text3),
        Some(Some(code)) => (format!("Exit {code}"), p.err),
        Some(None) => ("Ended".to_string(), p.text3),
        None if pane.offset > 0 => ("Scrolled".to_string(), p.needs),
        None => match pane.activity {
            Some(dawsha_status::rules::RuleState::Blocked) => ("Needs you".to_string(), p.needs),
            Some(dawsha_status::rules::RuleState::Working) => ("Working".to_string(), p.accent),
            Some(dawsha_status::rules::RuleState::Idle) => ("Idle".to_string(), p.text3),
            None => ("Live".to_string(), p.accent),
        },
    };
    container(text(label).size(11).color(color))
        .padding(Padding::from([1.0, 7.0]))
        .style(move |_| container::Style {
            background: Some(Background::Color(Color { a: 0.15, ..color })),
            border: Border {
                radius: 999.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn close_button<'a>(i: usize, p: Palette) -> Element<'a, Msg> {
    button(text("×").size(14).color(p.text3))
        .padding(Padding::from([0.0, 6.0]))
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hovered.then_some(Background::Color(p.raised)),
                text_color: if hovered { p.err } else { p.text3 },
                border: Border {
                    radius: (RADIUS_CONTROL - 2.0).into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        })
        .on_press(Msg::AskClose(i))
        .into()
}

fn grid(app: &App, p: Palette) -> Element<'_, Msg> {
    let mut layer = stack![].width(Length::Fill).height(Length::Fill);
    for (i, rect) in app.visible() {
        let Some(pane) = app.panes.get(i) else {
            continue;
        };
        let placed = container(pane_view(app, pane, i, rect.w, rect.h, p)).padding(Padding {
            top: rect.y,
            left: rect.x,
            right: 0.0,
            bottom: 0.0,
        });
        layer = layer.push(placed);
    }
    if app.panes.is_empty() {
        layer = layer.push(empty_state(app, p));
    }
    container(layer)
        .padding(GAP)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn empty_state(app: &App, p: Palette) -> Element<'_, Msg> {
    let message = if app.link.is_some() {
        "Start a shell or an agent from the bar above. Sessions keep running when this window closes."
    } else {
        "Not connected to the session supervisor."
    };
    center(text(message).size(14).color(p.text2)).into()
}

fn pane_view<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    w: f32,
    h: f32,
    p: Palette,
) -> Element<'a, Msg> {
    let focused = i == app.focused;
    let header = pane_header(app, pane, i, p);
    let body = mouse_area(terminal_text(app, pane, focused, p))
        .on_move(move |point| Msg::Hover(i, point))
        .on_press(Msg::Press(i))
        .on_release(Msg::Release)
        .on_double_click(Msg::DoubleClick(i))
        .on_scroll(move |delta| Msg::Wheel(i, delta));
    let border = if pane.ended() {
        p.needs
    } else if focused {
        p.accent
    } else {
        p.line2
    };
    container(column![
        header,
        container(body).padding(PANE_PAD).height(Length::Fill)
    ])
    .width(Length::Fixed(w))
    .height(Length::Fixed(h))
    .clip(true)
    .style(move |_| container::Style {
        background: Some(Background::Color(p.well)),
        text_color: Some(p.term_fg),
        border: Border {
            color: border,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn pane_header<'a>(app: &'a App, pane: &'a Pane, i: usize, p: Palette) -> Element<'a, Msg> {
    let mut bar = row![
        mark_view(pane.kind, app.settings.theme),
        text(pane.name.clone()).size(12).font(bold()).color(p.text),
    ]
    .spacing(8)
    .padding(Padding::from([0.0, 8.0]))
    .height(Length::Fixed(PANE_HEADER))
    .align_y(iced::Alignment::Center);
    if let Some(code) = pane.exit {
        let note = match code {
            Some(c) => format!("Ended with code {c}. Press Enter to close."),
            None => "Ended. Press Enter to close.".to_string(),
        };
        bar = bar.push(text(note).size(12).color(p.needs));
    } else if pane.offset > 0 {
        bar = bar.push(
            text(format!(
                "{} lines back. Type or Shift+PageDown to return.",
                pane.offset
            ))
            .size(12)
            .color(p.needs),
        );
    }
    bar = bar.push(Space::new().width(Length::Fill));
    bar = bar.push(close_button(i, p));
    let header = container(bar)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.surface)),
            border: Border {
                color: p.line,
                width: 0.0,
                radius: RADIUS_CONTROL.into(),
            },
            ..container::Style::default()
        });
    button(header)
        .padding(0)
        .style(|_, _| button::Style::default())
        .on_press(Msg::Focus(i))
        .into()
}

fn terminal_text<'a>(app: &'a App, pane: &'a Pane, focused: bool, p: Palette) -> Element<'a, Msg> {
    let (_, cell_h) = app.cell();
    let size = app.settings.font_size;
    let dark = app.settings.theme == Theme::Dark;
    let cursor = (focused && !pane.ended() && pane.offset == 0).then_some(pane.snapshot.cursor);
    let rows = pane.snapshot.lines.iter().enumerate().map(|(r, raw)| {
        let line = pane.display_line(raw);
        let runs = pane.snapshot.styles.get(r).map_or(&[][..], Vec::as_slice);
        let selected = pane.selection.filter(|s| {
            let (a, b) = s.ordered();
            !s.is_empty() && (a.row..=b.row).contains(&r)
        });
        let cursor_col = cursor
            .filter(|c| usize::from(c.row) == r && !dawsha_terminal::bidi::has_arabic(&line))
            .map(|c| usize::from(c.col));
        // Plain rows (most of them) skip the per-character work.
        if cursor_col.is_none() && selected.is_none() && is_plain(runs) {
            return text(line)
                .font(Font::MONOSPACE)
                .size(size)
                .line_height(iced::Pixels(cell_h))
                .into();
        }
        // Visual-order rows were turned back into reading order, so their runs no longer line up
        // character by character; they keep only the row's first look.
        let runs: Vec<Run> =
            if pane.kind.prints_visual_order() && dawsha_terminal::bidi::has_arabic(raw) {
                runs.first()
                    .map(|r| {
                        vec![Run {
                            len: u16::MAX,
                            look: r.look,
                        }]
                    })
                    .unwrap_or_default()
            } else {
                runs.to_vec()
            };
        let chars: Vec<char> = line.chars().collect();
        let cell = |c: usize| Cell {
            look: look_at(&runs, c),
            selected: selected.is_some_and(|s| s.contains(Point { row: r, col: c })),
            cursor: Some(c) == cursor_col,
        };
        let spans = row_spans(&chars, &runs, cursor_col, cell, &p, dark);
        rich_text(spans)
            .size(size)
            .line_height(iced::Pixels(cell_h))
            .into()
    });
    Column::with_children(rows).width(Length::Fill).into()
}

/// What decides how one character is drawn.
#[derive(Clone, Copy, PartialEq)]
struct Cell {
    look: Look,
    selected: bool,
    cursor: bool,
}

/// Splits a row into spans of characters that are drawn the same way. The row runs as far as its
/// text, its styled cells (a coloured background can reach past the last character) and the cursor.
fn row_spans<'a>(
    chars: &[char],
    runs: &[Run],
    cursor: Option<usize>,
    cell: impl Fn(usize) -> Cell,
    p: &Palette,
    dark: bool,
) -> Vec<Span<'a, (), Font>> {
    let styled: usize = runs.iter().map(|r| usize::from(r.len)).sum();
    let len = chars
        .len()
        .max(styled.min(4096))
        .max(cursor.map_or(0, |c| c + 1));
    let mut spans = Vec::new();
    let mut start = 0;
    while start < len {
        let kind = cell(start);
        let mut end = start + 1;
        while end < len && cell(end) == kind {
            end += 1;
        }
        let piece: String = (start..end)
            .map(|i| chars.get(i).copied().unwrap_or(' '))
            .collect();
        spans.push(cell_span(piece, kind, p, dark));
        start = end;
    }
    spans
}

fn cell_span<'a>(piece: String, cell: Cell, p: &Palette, dark: bool) -> Span<'a, (), Font> {
    let look = paint(cell.look, p, dark);
    let s = span(piece)
        .font(look.font)
        .underline(look.underline)
        .strikethrough(look.strike);
    if cell.cursor {
        return s.background(p.accent).color(p.on_accent);
    }
    let s = s.color(look.fg);
    match (cell.selected, look.bg) {
        (true, _) => s.background(p.selection),
        (false, Some(bg)) => s.background(bg),
        (false, None) => s,
    }
}

fn confirm_dialog<'a>(name: String, p: Palette) -> Element<'a, Msg> {
    let card = column![
        text(format!("Close {name}?")).size(16).font(bold()).color(p.text),
        text(format!(
            "{name} is still running. Closing it ends the program and everything it started. This cannot be undone."
        ))
        .size(13)
        .color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelClose),
            button(text(format!("Close {name}")).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| danger(p, status))
                .on_press(Msg::ConfirmClose),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(420.0));
    modal(card, p)
}

/// The status bridge row: whether Claude Code reports session status to Dawsha, and a button to change it.
fn bridge_row(app: &App, p: Palette) -> Element<'_, Msg> {
    use crate::bridge::BridgeAction;
    let (state, action) = match &app.bridge {
        Some(b) if b.error.is_some() => ("Settings file has a problem", None),
        Some(b) if b.installed => ("Installed", Some(("Remove", BridgeAction::Remove))),
        Some(_) => ("Not installed", Some(("Install", BridgeAction::Install))),
        None => ("Claude Code folder not found", None),
    };
    let mut line = row![column![
        text("Session status from Claude Code")
            .size(13)
            .color(p.text),
        text(state).size(11).color(p.text3),
    ]
    .width(Length::Fill),]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    if let Some((label, act)) = action {
        line = line.push(
            button(text(label).size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::AskBridge(act)),
        );
    }
    line.into()
}

/// Confirms an edit of Claude Code's settings.json, naming the file on the message and the button.
fn bridge_dialog<'a>(action: crate::bridge::BridgeAction, p: Palette) -> Element<'a, Msg> {
    let path = crate::bridge::claude_settings_path().map_or_else(
        || "settings.json".to_string(),
        |path| path.display().to_string(),
    );
    let (title, body, confirm) = match action {
        crate::bridge::BridgeAction::Install => (
            "Edit Claude Code's settings.json?".to_string(),
            format!(
                "Dawsha will set the status line in {path} so Claude Code reports each session's status. \
                 Your current status line keeps working: Dawsha passes its input on. \
                 A copy of the file is saved next to it as settings.json.dawsha-backup."
            ),
            "Edit settings.json",
        ),
        crate::bridge::BridgeAction::Remove => (
            "Remove the status bridge from settings.json?".to_string(),
            format!("Dawsha will put back the status line {path} had before. Session status will stop updating."),
            "Remove from settings.json",
        ),
    };
    let card = column![
        text(title).size(16).font(bold()).color(p.text),
        text(body).size(13).color(p.text2),
        row![
            Space::new().width(Length::Fill),
            button(text("Cancel").size(13))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| control(p, status, false))
                .on_press(Msg::CancelBridge),
            button(text(confirm).size(13).font(bold()))
                .padding(Padding::from([5.0, 12.0]))
                .style(move |_, status| primary(p, status))
                .on_press(Msg::ConfirmBridge),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(Length::Fixed(460.0));
    modal(card, p)
}

fn settings_panel(app: &App, p: Palette) -> Element<'_, Msg> {
    let s = &app.settings;
    let theme_row = row![
        text("Theme").size(13).color(p.text).width(Length::Fill),
        segment(
            "Dark",
            s.theme == Theme::Dark,
            Msg::SetTheme(Theme::Dark),
            p
        ),
        segment(
            "Light",
            s.theme == Theme::Light,
            Msg::SetTheme(Theme::Light),
            p
        ),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);
    let font_row = row![
        text("Font size").size(13).color(p.text).width(Length::Fill),
        segment("−", false, Msg::FontSize(s.font_size - 1.0), p),
        text(format!("{}", s.font_size)).size(13).color(p.text2),
        segment("+", false, Msg::FontSize(s.font_size + 1.0), p),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    let confirm_row = row![
        text("Ask before closing a running session")
            .size(13)
            .color(p.text)
            .width(Length::Fill),
        segment("On", s.confirm_close, Msg::SetConfirmClose(true), p),
        segment("Off", !s.confirm_close, Msg::SetConfirmClose(false), p),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);
    let shell = s
        .shell
        .clone()
        .unwrap_or_else(|| "PowerShell (default)".into());
    let card = column![
        row![
            text("Settings")
                .size(16)
                .font(bold())
                .color(p.text)
                .width(Length::Fill),
            button(text("Done").size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| primary(p, status))
                .on_press(Msg::ToggleSettings),
        ]
        .align_y(iced::Alignment::Center),
        theme_row,
        font_row,
        confirm_row,
        row![
            text("Shell").size(13).color(p.text).width(Length::Fill),
            text(shell).size(13).color(p.text2)
        ],
        bridge_row(app, p),
        text("Saved to settings.json in the Dawsha Native data folder.")
            .size(11)
            .color(p.text3),
    ]
    .spacing(14)
    .width(Length::Fixed(440.0));
    modal(card, p)
}

/// The Resume menu: saved Claude Code and Codex sessions for the current folder.
fn resume_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let theme = app.settings.theme;
    let folder = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    let mut list = Column::new().spacing(2);
    list = list.push(text(format!("Resume in {folder}")).size(11).color(p.text3));
    match &app.resumable {
        None => list = list.push(text("Looking for sessions…").size(12).color(p.text2)),
        Some(found) if found.is_empty() => {
            let hint = if app.settings.folder.is_some() {
                "No Claude Code, Codex or Antigravity sessions were saved in this folder yet."
            } else {
                "Choose a folder first: sessions are listed per folder."
            };
            list = list.push(text(hint).size(12).color(p.text2));
        }
        Some(found) => {
            for session in found {
                let kind = match session.agent {
                    dawsha_agents::scan::Agent::Claude => Kind::Claude,
                    dawsha_agents::scan::Agent::Codex => Kind::Codex,
                    dawsha_agents::scan::Agent::Agy => Kind::Antigravity,
                };
                let item = row![
                    mark_view(kind, theme),
                    text(session.title.clone())
                        .size(13)
                        .color(p.text)
                        .width(Length::Fill),
                    text(ago(session.modified)).size(11).color(p.text3),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center);
                list = list.push(
                    button(item)
                        .width(Length::Fill)
                        .padding(Padding::from([5.0, 8.0]))
                        .style(move |_, status| row_style(p, status, false))
                        .on_press(Msg::Resume(session.clone())),
                );
            }
        }
    }
    popover(
        list.width(Length::Fixed(460.0)),
        196.0,
        Msg::ToggleResume,
        p,
    )
}

/// "5 min ago", "3 h ago", "2 days ago".
fn ago(when: std::time::SystemTime) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(when)
        .map_or(0, |d| d.as_secs());
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        86_400..=172_799 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86_400),
    }
}

/// A menu card under the top bar at `left`; a click outside it sends `close`.
fn popover<'a>(content: Column<'a, Msg>, left: f32, close: Msg, p: Palette) -> Element<'a, Msg> {
    let card = container(content)
        .padding(10)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.pop)),
            text_color: Some(p.text),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_POP.into(),
            },
            shadow: iced::Shadow {
                color: Color {
                    a: 0.35,
                    ..Color::BLACK
                },
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            },
            ..container::Style::default()
        });
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(close);
    let placed = container(card).padding(Padding {
        top: TOP_BAR - 4.0,
        left,
        right: 0.0,
        bottom: 0.0,
    });
    stack![backdrop, placed].into()
}

/// The folder menu: recent folders and the system picker, under the top bar's folder button.
fn folder_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let current = app.settings.folder.as_deref();
    let mut list = Column::new().spacing(2);
    list = list.push(text("New sessions start in").size(11).color(p.text3));
    for folder in &app.settings.recent_folders {
        let on = current.is_some_and(|c| crate::recent::same(c, folder));
        let item = column![
            text(crate::recent::label(folder)).size(13).color(p.text),
            text(folder.clone()).size(11).color(p.text3),
        ];
        list = list.push(
            button(item)
                .width(Length::Fill)
                .padding(Padding::from([4.0, 8.0]))
                .style(move |_, status| row_style(p, status, on))
                .on_press(Msg::UseFolder(folder.clone())),
        );
    }
    if app.settings.recent_folders.is_empty() {
        list = list.push(text("No folders yet.").size(12).color(p.text2));
    }
    list = list.push(
        button(text("Choose a folder…").size(13))
            .width(Length::Fill)
            .padding(Padding::from([5.0, 8.0]))
            .style(move |_, status| control(p, status, false))
            .on_press(Msg::PickFolder),
    );
    let card = container(list.width(Length::Fixed(320.0)))
        .padding(10)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.pop)),
            text_color: Some(p.text),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_POP.into(),
            },
            shadow: iced::Shadow {
                color: Color {
                    a: 0.35,
                    ..Color::BLACK
                },
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            },
            ..container::Style::default()
        });
    // A click outside the menu closes it.
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Msg::ToggleFolders);
    let placed = container(card).padding(Padding {
        top: TOP_BAR - 4.0,
        left: 96.0,
        right: 0.0,
        bottom: 0.0,
    });
    stack![backdrop, placed].into()
}

/// A centred card over a dimmed window; clicks outside the card do nothing.
fn modal<'a>(card: Column<'a, Msg>, p: Palette) -> Element<'a, Msg> {
    let card = container(card)
        .padding(20)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.pop)),
            text_color: Some(p.text),
            border: Border {
                color: p.line2,
                width: 1.0,
                radius: RADIUS_POP.into(),
            },
            shadow: iced::Shadow {
                color: Color {
                    a: 0.4,
                    ..Color::BLACK
                },
                offset: iced::Vector::new(0.0, 10.0),
                blur_radius: 28.0,
            },
            ..container::Style::default()
        });
    opaque(center(card).style(move |_| surface(p.scrim, None)))
}

fn segment<'a>(label: &'a str, on: bool, msg: Msg, p: Palette) -> Element<'a, Msg> {
    button(text(label).size(12))
        .padding(Padding::from([3.0, 10.0]))
        .style(move |_, status| control(p, status, on))
        .on_press(msg)
        .into()
}

fn mark_view<'a>(kind: Kind, theme: Theme) -> Element<'a, Msg> {
    let (letter, bg, fg) = mark(kind, theme);
    let line = palette(theme).line2;
    container(
        text(letter)
            .size(11)
            .font(Font {
                weight: iced::font::Weight::Semibold,
                ..Font::MONOSPACE
            })
            .color(fg),
    )
    .width(Length::Fixed(20.0))
    .height(Length::Fixed(20.0))
    .center_x(Length::Fixed(20.0))
    .center_y(Length::Fixed(20.0))
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: if kind == Kind::Shell {
                line
            } else {
                Color::TRANSPARENT
            },
            width: 1.0,
            radius: (RADIUS_CONTROL - 2.0).into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn bold() -> Font {
    Font {
        weight: iced::font::Weight::Semibold,
        ..Font::DEFAULT
    }
}

fn surface(color: Color, border: Option<Border>) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: border.unwrap_or_default(),
        ..container::Style::default()
    }
}

fn control(p: Palette, status: button::Status, on: bool) -> button::Style {
    let bg = match (on, status) {
        (true, _) => p.pop,
        (false, button::Status::Hovered | button::Status::Pressed) => p.pop,
        (false, button::Status::Disabled) => p.surface,
        (false, _) => p.raised,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if status == button::Status::Disabled {
            p.text3
        } else {
            p.text
        },
        border: Border {
            color: if on { p.accent } else { p.line2 },
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..button::Style::default()
    }
}

fn row_style(p: Palette, status: button::Status, focused: bool) -> button::Style {
    let bg = match (focused, status) {
        (true, _) => Some(p.raised),
        (false, button::Status::Hovered | button::Status::Pressed) => Some(p.surface),
        _ => None,
    };
    button::Style {
        background: bg.map(Background::Color),
        text_color: p.text,
        border: Border {
            radius: RADIUS_CONTROL.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

fn primary(p: Palette, _status: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(p.accent)),
        text_color: p.on_accent,
        border: Border {
            color: p.accent,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..button::Style::default()
    }
}

fn danger(p: Palette, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hovered {
            p.err
        } else {
            Color { a: 0.9, ..p.err }
        })),
        text_color: p.bg,
        border: Border {
            color: p.err,
            width: 1.0,
            radius: RADIUS_CONTROL.into(),
        },
        ..button::Style::default()
    }
}
