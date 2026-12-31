//! The command palette: the search row, the grouped results and the hints at the foot.

mod chats;

use super::home_marks::agent_mark;
use crate::app::palette::chats::hit_of;
use crate::app::palette::{
    CommandMsg, Line, Palette as State, FOOT_HEIGHT, HEAD_HEIGHT, INPUT_ID, LABEL_HEIGHT, LIST_END,
    LIST_ID, ROW_HEIGHT, TOP,
};
use crate::app::{App, Msg};
use crate::commands::Command;
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, mouse_area, opaque, row, Space};
use iced::{Element, Length, Padding};

const WIDTH: f32 = 940.0;
/// The recording picker keeps its narrower list.
const RECORDING_WIDTH: f32 = 640.0;
const HINT_WIDTH: f32 = 160.0;
/// A recording says its project, start, length and size, which needs more room.
const RECORDING_HINT_WIDTH: f32 = 340.0;
const LEAD: f32 = 20.0;

fn send(message: CommandMsg) -> Msg {
    Msg::Commands(message)
}

fn head<'a>(state: &'a State, look: &Look) -> Element<'a, Msg> {
    let content = row![
        ui::icon_ink(look, ui::icons::SEARCH, ui::tokens::ICON_MD, Ink::Text3),
        ui::palette::search_input(
            look,
            if state.recordings {
                "Search recordings by title, project, agent or date"
            } else {
                "Search in every chat"
            },
            &state.query,
            INPUT_ID.into(),
            |query| send(CommandMsg::Query(query)),
        ),
        if state.recordings {
            ui::icon_btn(
                look,
                ui::icons::CLOSE,
                "Close",
                ui::IconSize::Md,
                false,
                Some(send(CommandMsg::Close)),
            )
        } else {
            ui::line(look, Role::Secondary, Ink::Text2, found_words(state)).into()
        },
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    container(content)
        .height(Length::Fixed(HEAD_HEIGHT - 1.0))
        .padding(Padding {
            left: ui::tokens::SP5,
            right: ui::tokens::SP3,
            ..Padding::ZERO
        })
        .align_y(Vertical::Center)
        .into()
}

/// "5 results" for what was found, nothing while nothing is typed.
fn found_words(state: &State) -> String {
    if state.query.trim().is_empty() {
        return String::new();
    }
    let shown = state.len();
    let hidden = state
        .search
        .found
        .total
        .saturating_sub(state.search.found.hits.len());
    match shown + hidden {
        1 => "1 result".into(),
        count => format!("{count} results"),
    }
}

fn label<'a>(look: &Look, words: &str) -> Element<'a, Msg> {
    container(ui::line(look, Role::Body, Ink::Text3, words.to_string()))
        .height(Length::Fixed(LABEL_HEIGHT))
        .padding(Padding {
            top: ui::tokens::SP3,
            left: ui::tokens::SP5,
            ..Padding::ZERO
        })
        .into()
}

fn result<'a>(
    app: &App,
    look: &Look,
    command: &Command,
    number: usize,
    indexes: &[usize],
    width: f32,
) -> Element<'a, Msg> {
    let hint = command.hint.as_ref().map(|hint| {
        let room = if command.group == "Recordings" {
            RECORDING_HINT_WIDTH
        } else {
            HINT_WIDTH
        };
        ui::fit_width(hint, room, Role::MonoSm, None)
    });
    let hint_width = hint.as_ref().map_or(0.0, |h| {
        ui::text_width(h, Role::MonoSm, None) + ui::tokens::SP3
    });
    let keys = command.shortcut();
    let keys_width = keys
        .as_ref()
        .map_or(0.0, |k| ui::palette::keycaps_width(k) + ui::tokens::SP3);
    let lead = command.mark.map_or(0.0, |_| LEAD + ui::tokens::SP3);
    // The row's margin and padding, the mark and the gap after it, and the scrollbar.
    let room = width - 2.0 * (ui::tokens::SP2 + ui::tokens::SP3) - lead - 10.0;
    let title = ui::fit_width(
        &command.title,
        (room - hint_width - keys_width).max(40.0),
        Role::Body,
        None,
    );
    // A cut title loses its "…" position to the highlight of the letter it replaced.
    let shown = title.chars().count() - usize::from(title != command.title);
    let indexes: Vec<usize> = indexes.iter().copied().filter(|&i| i < shown).collect();
    let mut content = row![];
    if let Some(kind) = command.mark {
        let mark = agent_mark(look, kind, app.settings.theme);
        content = content.push(container(mark).width(Length::Fixed(LEAD)));
    }
    content = content.push(
        container(ui::palette::matched(look, &title, &indexes))
            .width(Length::Fill)
            .clip(true),
    );
    let mut content = content.spacing(ui::tokens::SP3).align_y(Vertical::Center);
    if let Some(hint) = hint {
        content = content.push(ui::line(look, Role::MonoSm, Ink::Text3, hint));
    }
    if let Some(keys) = keys {
        content = content.push(ui::palette::keycaps(look, &keys));
    }
    mouse_area(ui::palette::result_face(ROW_HEIGHT, content))
        .interaction(iced::mouse::Interaction::Pointer)
        .on_press(send(CommandMsg::Run(number)))
        .into()
}

/// Why the recording picker has no row.
fn no_recordings<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let words = |words: &'static str| -> Element<'a, Msg> {
        ui::line(look, Role::Body, Ink::Text3, words).into()
    };
    match app.panel.recordings.entries.as_deref() {
        None => words("Loading recordings…"),
        Some([]) if app.settings.record_sessions => {
            words("No recordings yet. Sessions you start from now on are recorded.")
        }
        Some([]) => row![
            words("Recording is off, so there is nothing to replay."),
            ui::btn(look, ui::Kind::Primary, "Turn on recording")
                .size(ui::Size::Sm)
                .on_press(Msg::SetRecordSessions(true)),
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Vertical::Center)
        .into(),
        Some(_) => words("No recordings match that."),
    }
}

/// Only the labels and rows in view are built; spaces stand for the rest.
fn results<'a>(app: &'a App, state: &'a State, look: &Look, width: f32) -> Element<'a, Msg> {
    let height = state.view_height(app.window.height);
    let terms = dawsha_sessions::search::fold::terms(&state.query);
    if state.is_empty() {
        let words = if state.recordings {
            no_recordings(app, look)
        } else if let Some(error) = &state.search.error {
            ui::line(look, Role::Body, Ink::Needs, error.clone()).into()
        } else {
            let words = "Nothing found. Try fewer words, or choose Everything.";
            ui::line(look, Role::Body, Ink::Text3, words).into()
        };
        return container(words)
            .height(Length::Fixed(height))
            .padding(Padding::from([ui::tokens::SP6, ui::tokens::SP4]))
            .into();
    }
    let lines = state.lines();
    let total = lines
        .last()
        .map_or(0.0, |(top, line)| top + state.line_height(line));
    let shown = |top: f32, size: f32| {
        top + size >= state.scroll - ROW_HEIGHT && top <= state.scroll + height + ROW_HEIGHT
    };
    let mut list = column![];
    let (mut first, mut end) = (None, 0.0);
    let (mut pushed, mut lit) = (0, None);
    for (top, line) in lines {
        if !shown(top, state.line_height(&line)) {
            continue;
        }
        if first.is_none() {
            first = Some(top);
            list = list.push(Space::new().height(Length::Fixed(top)));
            pushed += 1;
        }
        end = top + state.line_height(&line);
        list = list.push(match line {
            Line::Label(words) => label(look, words),
            Line::Row(number, index, indexes) => {
                if number == state.selected {
                    lit = Some(pushed);
                }
                match state.items.get(index) {
                    Some(command) => match hit_of(&state.search, command) {
                        Some(hit) => chats::chat_row(app, look, hit, number, &terms, width),
                        None => result(app, look, command, number, indexes, width),
                    },
                    None => Space::new().height(Length::Fixed(ROW_HEIGHT)).into(),
                }
            }
        });
        pushed += 1;
    }
    list = list.push(Space::new().height(Length::Fixed((total - end).max(0.0) + LIST_END)));
    let mark = ui::slide::Mark::Row {
        fill: look.p.raised,
        inset: ui::tokens::SP2,
        radius: ui::tokens::R_CONTROL,
    };
    let list = ui::slide::glide(list, lit, state.selected, mark);
    let scroll = ui::palette::result_list(look, LIST_ID.into(), list, |viewport| {
        send(CommandMsg::Scrolled(viewport.absolute_offset().y))
    });
    let inset = container(scroll)
        .height(Length::Fixed(height))
        .padding(Padding {
            right: 2.0,
            ..Padding::ZERO
        });
    mouse_area(inset)
        .on_move(|point| send(CommandMsg::Pointer(point.y)))
        .into()
}

/// The list, with the chosen chat's preview beside it.
fn body<'a>(app: &'a App, state: &'a State, look: &Look, width: f32) -> Element<'a, Msg> {
    let height = state.view_height(app.window.height);
    let terms = dawsha_sessions::search::fold::terms(&state.query);
    let room = width - chats::PREVIEW_WIDTH - 1.0;
    let shown = chats::preview(app, look, state, height, &terms).filter(|_| room >= 320.0);
    match shown {
        Some(preview) => row![
            container(results(app, state, look, room)).width(Length::Fill),
            container(ui::seam_v(look)).height(Length::Fixed(height)),
            preview,
        ]
        .into(),
        None => results(app, state, look, width),
    }
}

fn foot<'a>(look: &Look, recordings: bool) -> Element<'a, Msg> {
    if !recordings {
        return container(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            crate::system_words::on("Searched on this PC only", "Searched on this Mac only"),
        ))
        .height(Length::Fixed(FOOT_HEIGHT - 1.0))
        .width(Length::Fill)
        .padding(Padding::from([0.0, ui::tokens::SP4 + 2.0]))
        .align_y(Vertical::Center)
        .into();
    }
    let hint = |key: &str, words: &str| {
        row![
            ui::palette::keycaps::<Msg>(look, key),
            ui::line(look, Role::Secondary, Ink::Text3, words.to_string()),
        ]
        .spacing(ui::tokens::SP1 + 2.0)
        .align_y(Vertical::Center)
    };
    let content = row![
        hint("Enter", "replay"),
        hint("Tab", "next group"),
        hint("↑ ↓", "move"),
        hint("Esc", "close"),
    ]
    .spacing(ui::tokens::SP4)
    .align_y(Vertical::Center);
    container(content)
        .height(Length::Fixed(FOOT_HEIGHT - 1.0))
        .width(Length::Fill)
        .padding(Padding::from([0.0, ui::tokens::SP4]))
        .align_y(Vertical::Center)
        .into()
}

/// The open palette over a scrim; a click outside closes it.
pub(super) fn palette_layer<'a>(app: &'a App, p: Palette) -> Option<Element<'a, Msg>> {
    let state = app.keyboard.palette.as_ref()?;
    let look = Look::new(p);
    let most = if state.recordings {
        RECORDING_WIDTH
    } else {
        WIDTH
    };
    let width = most.min(app.window.width - 2.0 * ui::tokens::SP4);
    let filters = (!state.recordings).then(|| chats::filters(app, &look, state));
    let body = column![head(state, &look)]
        .push(filters)
        .push(ui::seam(&look))
        .push(body(app, state, &look, width))
        .push(ui::seam(&look))
        .push(foot(&look, state.recordings));
    let panel = ui::focus::layer(opaque(ui::palette::panel(&look, width, body)));
    let placed = container(panel)
        .center_x(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: TOP,
            ..Padding::ZERO
        });
    Some(ui::modal(
        &look,
        Space::new(),
        placed,
        send(CommandMsg::Close),
    ))
}
