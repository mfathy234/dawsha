//! The Body tab: its bar, search, folding, the drawn lines and the state of a body saved to a file.

use super::super::{format_bytes, scroll};
use super::note;
use crate::app::html_view::HtmlMsg;
use crate::app::http::results::ResultMsg;
use crate::app::http::{HttpMsg, HttpState};
use crate::app::http_json::{Piece, Token};
use crate::app::http_view_data::ResponseView;
use crate::app::Msg;
use crate::ui::{self, http_kit, http_kit::Hue, Ink, Kind, Look, Role, Size};
use crate::view::html_view;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::{Rich, Span, Wrapping};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};
use serde_json::Value;
use std::collections::HashSet;

/// The height of a line of a long body, which does not wrap.
const LINE: f32 = 18.0;
/// The narrowest bar that keeps its choices and actions on one line.
const BAR_ONE_LINE: f32 = 280.0;
/// Lines built above and below the ones in view.
const SPARE: usize = 20;

fn coloured(look: &Look, pieces: &[Piece]) -> Vec<Span<'static, ()>> {
    pieces
        .iter()
        .map(|piece| {
            let color = match piece.token {
                Token::Plain => look.p.text2,
                Token::Key => http_kit::hue(look, Hue::Blue),
                Token::Text => http_kit::hue(look, Hue::Green),
                Token::Number => http_kit::hue(look, Hue::Amber),
                Token::Word => http_kit::hue(look, Hue::Purple),
            };
            Span::new(piece.text.clone()).color(color)
        })
        .collect()
}

/// The line that closes the block opened at `at`, when it can be folded.
fn block_end(view: &ResponseView, at: usize) -> Option<usize> {
    view.ends
        .get(at)
        .copied()
        .flatten()
        .filter(|end| *end > at + 1)
}

/// The lines left to draw once the folded blocks are closed.
fn open_lines(view: &ResponseView, folds: Option<&HashSet<usize>>) -> Vec<usize> {
    let mut open = Vec::with_capacity(view.lines.len());
    let mut at = 0;
    while at < view.lines.len() {
        open.push(at);
        let closed = block_end(view, at).filter(|_| folds.is_some_and(|f| f.contains(&at)));
        at = closed.unwrap_or(at) + 1;
    }
    open
}

/// One line; `folds` is absent where blocks cannot be closed.
fn line<'a>(
    look: &Look,
    view: &ResponseView,
    at: usize,
    folds: Option<&HashSet<usize>>,
    wraps: bool,
) -> Element<'a, Msg> {
    let end = block_end(view, at);
    let closed = end.filter(|_| folds.is_some_and(|f| f.contains(&at)));
    let mut spans = coloured(look, &view.lines[at]);
    // Left-to-right mark first, so a line that starts with an Arabic key keeps its indentation.
    spans.insert(0, Span::new("\u{200E}"));
    if let Some(end) = closed {
        let inside = end - at - 1;
        let close: String = view.lines[end].iter().map(|p| p.text.trim()).collect();
        spans.push(Span::new(format!(" … {inside} lines {close}")).color(look.p.text3));
    }
    let text = Rich::with_spans(spans)
        .font(ui::fonts::mono())
        .size(ui::tokens::FS1)
        .wrapping(if wraps {
            Wrapping::WordOrGlyph
        } else {
            Wrapping::None
        });
    let fold: Element<'a, Msg> = match (end, folds) {
        (Some(_), Some(_)) => ui::icon_btn(
            look,
            if closed.is_some() {
                ui::icons::CHEVRON_RIGHT
            } else {
                ui::icons::CHEVRON_DOWN
            },
            if closed.is_some() { "Open" } else { "Fold" },
            ui::IconSize::Sm,
            false,
            Some(Msg::Http(HttpMsg::ToggleFold(at))),
        ),
        _ => Space::new().into(),
    };
    let line = row![
        container(fold)
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(LINE))
            .center_y(Length::Fixed(LINE)),
        text.width(Length::Fill),
    ];
    let line = http_kit::matched(
        look,
        view.found.get(at).copied().unwrap_or(false),
        line.into(),
    );
    if wraps {
        line
    } else {
        container(line)
            .height(Length::Fixed(LINE))
            .clip(true)
            .into()
    }
}

/// The lines of a body, wrapped, then what was left out.
pub(in crate::view) fn wrapped<'a>(
    look: &Look,
    view: &ResponseView,
    folds: Option<&HashSet<usize>>,
    more: Option<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let mut lines = column![].padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]));
    for at in open_lines(view, folds) {
        lines = lines.push(line(look, view, at, folds, true));
    }
    if view.lines.is_empty() {
        lines = lines.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "The body is empty.",
        ));
    }
    scroll(look, lines.push(more))
}

/// Every line of a long body; only the ones in view are built, so it stays quick to scroll.
fn windowed<'a>(
    look: &Look,
    view: &'a ResponseView,
    folds: Option<&'a HashSet<usize>>,
    offset: f32,
) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |room| {
        let look = &look;
        let open = open_lines(view, folds);
        let first = ((offset / LINE) as usize)
            .saturating_sub(SPARE)
            .min(open.len());
        let last = (first + (room.height / LINE) as usize + 2 * SPARE).min(open.len());
        let gap = |count: usize| Space::new().height(Length::Fixed(count as f32 * LINE));
        let mut lines = column![gap(first)].padding(Padding::from([0.0, ui::tokens::SP3]));
        for at in &open[first..last] {
            lines = lines.push(line(look, view, *at, folds, false));
        }
        lines = lines.push(gap(open.len() - last));
        let wide = view.longest as f32 * ui::tokens::FS1 * 0.62 + 56.0;
        http_kit::scroll_both_watched(
            look,
            lines.width(Length::Fixed(wide.max(room.width))),
            |offset| Msg::Http(HttpMsg::Results(ResultMsg::Scrolled(offset))),
        )
    })
    .into()
}

/// A body over the body cap, which stays in a file.
fn in_file<'a>(look: &Look, response: &Value) -> Element<'a, Msg> {
    let centred = |content: Element<'a, Msg>| container(content).center_x(Length::Fill);
    let words = |role, ink, text: String| {
        ui::tc(look, role, ink, text)
            .align_x(Horizontal::Center)
            .wrapping(Wrapping::WordOrGlyph)
    };
    let mut content = column![
        words(
            Role::Label,
            Ink::Text,
            "The body was saved to a file".to_owned()
        ),
        words(
            Role::Secondary,
            Ink::Text3,
            "It is larger than the body cap, so it was not loaded into the window.".to_owned()
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_x(Horizontal::Center)
    .max_width(520.0);
    if let Some(path) = response["bodyFile"].as_str() {
        let act = |label: &'static str, message: HttpMsg| {
            ui::btn(look, Kind::Default, label)
                .size(Size::Sm)
                .on_press(Msg::Http(message))
        };
        content = content
            .push(words(Role::MonoSm, Ink::Text2, path.to_owned()).wrapping(Wrapping::Glyph));
        content = content.push(
            row![
                act("Save a copy…", HttpMsg::SaveBody),
                act("Copy path", HttpMsg::Results(ResultMsg::CopyBodyPath)),
            ]
            .spacing(ui::tokens::SP2)
            .wrap(),
        );
    }
    centred(content.into())
        .padding(ui::tokens::SP5)
        .center_y(Length::Fill)
        .into()
}

/// The content type where there is room to read it, and nothing where only "…" would show.
fn content_type<'a>(look: &Look, kind: String) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        if size.width < ui::text_width("text/", Role::MonoSm, Some(ui::fonts::mono())) * 2.0 {
            return Space::new().into();
        }
        http_kit::elided(&look, Role::MonoSm, Ink::Text3, None, kind.clone())
    })
    .height(Length::Shrink)
    .into()
}

/// The Pretty and Raw choice.
pub(in crate::view) fn modes<'a>(
    look: &Look,
    raw: bool,
    pick: impl Fn(bool) -> Msg,
) -> Element<'a, Msg> {
    http_kit::chips(
        look,
        vec![
            ("Pretty".to_owned(), !raw, pick(false)),
            ("Raw".to_owned(), raw, pick(true)),
        ],
    )
}

/// Pretty, Raw or Preview, with copy and save. A panel too narrow for one line puts the two actions under the choice.
fn body_bar<'a>(look: &Look, kind: String, shown: bool, raw: bool) -> Element<'a, Msg> {
    let look = *look;
    iced::widget::responsive(move |room| {
        let look = &look;
        let mode = |label: &str, on: bool, raw: bool, preview: bool| {
            let message = Msg::Html(HtmlMsg::Response { raw, preview });
            (label.to_owned(), on, message)
        };
        let modes = http_kit::chips(
            look,
            vec![
                mode("Pretty", !shown && !raw, false, false),
                mode("Raw", !shown && raw, true, false),
                mode("Preview", shown, raw, true),
            ],
        );
        let act = |icon, words: &'static str, message: HttpMsg| {
            let message = Some(Msg::Http(message));
            ui::icon_btn(look, icon, words, ui::IconSize::Sm, false, message)
        };
        let actions = [
            act(ui::icons::COPY, "Copy body", HttpMsg::CopyBody),
            act(
                ui::icons::DOWNLOAD,
                "Save body to a file",
                HttpMsg::SaveBody,
            ),
        ];
        let line = |items: Vec<Element<'a, Msg>>| {
            container(
                row(items)
                    .spacing(ui::tokens::SP3)
                    .align_y(Vertical::Center),
            )
            .height(Length::Fixed(36.0))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .align_y(Vertical::Center)
        };
        let space = || Element::from(Space::new().width(Length::Fill));
        if room.width < BAR_ONE_LINE {
            let mut below = vec![space()];
            below.extend(actions);
            column![line(vec![modes]), line(below)].into()
        } else {
            let mut items = vec![modes, content_type(look, kind.clone()), space()];
            items.extend(actions);
            line(items).into()
        }
    })
    .height(Length::Shrink)
    .into()
}

pub(in crate::view::http_response) fn body<'a>(
    state: &'a HttpState,
    look: &Look,
    response: &'a Value,
) -> Element<'a, Msg> {
    let bytes = response["bodyBytes"].as_u64().unwrap_or(0);
    if response["bodyText"].is_null() && (response["bodyFile"].is_string() || bytes > 0) {
        return in_file(look, response);
    }
    let kind = response["contentType"]
        .as_str()
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .to_owned();
    let shown = state.response_preview;
    let bar = body_bar(look, kind, shown, state.response_raw);
    if shown {
        let html = response["contentType"]
            .as_str()
            .is_some_and(|kind| kind.contains("html"));
        let content = if html {
            html_view::stage(html_view::Place::Response)
        } else {
            note(look, "Preview renders HTML responses in a sandboxed frame with scripts off. This response is not HTML, so use Pretty or Raw.")
        };
        return column![bar, content].into();
    }
    let view = &state.response_view;
    let search = state.tools.search.trim();
    let answer: Option<Element<'a, Msg>> = if search.starts_with('$') {
        let found = view
            .json
            .as_ref()
            .and_then(|json| crate::app::http::response_tools::query_path(json, search));
        Some(match found {
            Some(value) => {
                let value = serde_json::to_string_pretty(value).unwrap_or_default();
                let value: String = value.chars().take(2000).collect();
                ui::tc(look, Role::MonoSm, Ink::Text, format!("{search} → {value}"))
                    .wrapping(Wrapping::WordOrGlyph)
                    .into()
            }
            None => note(look, format!("{search} matches nothing")),
        })
    } else {
        (!search.is_empty()).then(|| {
            let hits = view.hits;
            let words = if hits == 1 { "match" } else { "matches" };
            note(look, format!("{hits} {words}"))
        })
    };
    let field = ui::field(look, "Search or $.items[1]", state.tools.search.clone())
        .mono()
        .compact()
        .on_input(|text| Msg::Http(HttpMsg::ResponseSearch(text)));
    // A search opens every block, so no match stays out of sight.
    let folds = (search.is_empty() || search.starts_with('$')).then_some(&state.tools.folds);
    let lines: Element<'a, Msg> = if state.results.show_all {
        windowed(look, view, folds, state.results.scroll)
    } else {
        let total = view.lines.len() + view.hidden;
        let more = (view.hidden > 0).then(|| {
            ui::btn(look, Kind::Ghost, format!("Show all {total} lines"))
                .size(Size::Sm)
                .on_press(Msg::Http(HttpMsg::Results(ResultMsg::ShowAllLines)))
                .into()
        });
        wrapped(look, view, folds, more)
    };
    column![
        bar,
        container(field).padding(Padding::from([0.0, ui::tokens::SP2]))
    ]
    .push(
        answer.map(|answer| {
            container(answer).padding(Padding::from([ui::tokens::SP1, ui::tokens::SP3]))
        }),
    )
    .push(lines)
    .into()
}

/// The size of a body, for the lines that say why it is not shown.
pub(in crate::view) fn size_of(response: &Value) -> String {
    format_bytes(response["bodyBytes"].as_u64().unwrap_or(0))
}
