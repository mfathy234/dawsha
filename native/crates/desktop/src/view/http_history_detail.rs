//! One past call: its row in a list, its actions and what was kept of it; and the request's History tab.

use super::super::http_response::{changes, detail, format_bytes, format_ms};
use super::local;
use crate::app::http::results::{self, ResultMsg};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, responsive, row};
use iced::{Element, Length, Padding};
use serde_json::Value;

const TABS: [&str; 5] = ["Body", "Headers", "Tests", "Timing", "Request as sent"];

#[path = "http_history_row.rs"]
mod past;
pub(in crate::view) use past::run_row;
use past::{caller, clock, hue_of, status_word, NARROW};

fn say(message: ResultMsg) -> Msg {
    Msg::Http(HttpMsg::Results(message))
}

fn note<'a>(look: &Look, words: impl Into<String>) -> Element<'a, Msg> {
    container(ui::tc(look, Role::Secondary, Ink::Text3, words.into()))
        .padding(ui::tokens::SP3)
        .into()
}

fn head<'a>(state: &'a HttpState, look: &Look, entry: &'a Value) -> Element<'a, Msg> {
    let response = &entry["response"];
    let id = entry["id"].as_str().unwrap_or("").to_owned();
    let status = entry["status"].as_u64().map_or_else(
        || "Failed".to_owned(),
        |code| {
            format!("{code} {}", response["statusText"].as_str().unwrap_or(""))
                .trim()
                .to_owned()
        },
    );
    let quiet = |words: String| -> Element<'a, Msg> {
        ui::line(look, Role::MonoSm, Ink::Text2, words).into()
    };
    let mut facts = vec![http_kit::hued(look, hue_of(entry), status)];
    facts.extend(entry["totalMs"].as_f64().map(|ms| quiet(format_ms(ms))));
    facts.extend(
        entry["bodyBytes"]
            .as_u64()
            .map(|bytes| quiet(format_bytes(bytes))),
    );
    facts.extend(response["contentType"].as_str().and_then(|kind| {
        let kind = kind.split(';').next().unwrap_or("");
        (!kind.is_empty()).then(|| quiet(kind.to_owned()))
    }));
    let when = local(entry).map_or_else(String::new, |time| {
        time.format("%-d %b %Y, %H:%M:%S · ").to_string()
    });
    facts.push(
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{when}{}", caller(entry)),
        )
        .wrapping(Wrapping::Word)
        .into(),
    );
    let action = |words: &'static str, message: Option<Msg>| -> Element<'a, Msg> {
        ui::btn(look, Kind::Ghost, words)
            .size(Size::Sm)
            .on_press_maybe(message)
            .into()
    };
    let earlier = results::previous_run(&state.history, entry).is_some();
    let comparing = state.results.compare.as_deref() == Some(id.as_str());
    let body = response["bodyText"]
        .as_str()
        .is_some_and(|body| !body.is_empty());
    let actions = vec![
        action(
            if comparing {
                "Back to the response"
            } else {
                "Compare with previous run"
            },
            (earlier && !response.is_null()).then(|| say(ResultMsg::ToggleCompare(id.clone()))),
        ),
        action(
            "Copy as cURL",
            response["sent"]
                .is_object()
                .then(|| say(ResultMsg::CopyCurl(id.clone()))),
        ),
        action(
            "Copy response",
            body.then(|| say(ResultMsg::CopyRunResponse(id.clone()))),
        ),
        action("Open as new request", Some(say(ResultMsg::OpenRun(id)))),
    ];
    let url = format!(
        "{} {}",
        entry["method"].as_str().unwrap_or("GET"),
        entry["url"].as_str().unwrap_or("")
    );
    column![
        row(facts)
            .spacing(ui::tokens::SP3)
            .align_y(Vertical::Center)
            .wrap(),
        http_kit::elided(look, Role::MonoSm, Ink::Text2, None, url),
        row(actions).spacing(ui::tokens::SP1).wrap(),
    ]
    .spacing(ui::tokens::SP2)
    .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP3]))
    .into()
}

fn text<'a>(look: &Look, content: String) -> Element<'a, Msg> {
    ui::scroll_sized(
        look,
        container(ui::tc(look, Role::MonoSm, Ink::Text, content).wrapping(Wrapping::WordOrGlyph))
            .padding(ui::tokens::SP3),
        Length::Fill,
        Length::Fill,
    )
}

fn body<'a>(state: &'a HttpState, look: &Look, response: &'a Value) -> Element<'a, Msg> {
    let raw = state.results.run_raw;
    let choice = container(detail::lines::modes(look, raw, |raw| {
        say(ResultMsg::RunRaw(raw))
    }))
    .padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2]));
    let shown: Element<'a, Msg> = match response["bodyText"].as_str() {
        None => note(
            look,
            format!(
                "The body is {}, larger than the body cap, so it was not kept.",
                detail::lines::size_of(response)
            ),
        ),
        Some("") => note(look, "The response had no body."),
        Some(_) => {
            let view = &state.results.run_view;
            let more = (view.hidden > 0).then(|| {
                note(
                    look,
                    format!(
                        "{} more lines. Copy the response to see them all.",
                        view.hidden
                    ),
                )
            });
            detail::lines::wrapped(look, view, None, more)
        }
    };
    let cut = (response["truncated"] == true).then(|| {
        note(
            look,
            format!(
                "Showing the first part of {}.",
                detail::lines::size_of(response)
            ),
        )
    });
    column![choice].push(cut).push(shown).into()
}

fn sent<'a>(look: &Look, response: &Value) -> Element<'a, Msg> {
    let sent = &response["sent"];
    if !sent.is_object() {
        return note(look, "The request as sent was not kept for this call.");
    }
    let mut lines = format!(
        "{} {}\n",
        sent["method"].as_str().unwrap_or(""),
        sent["url"].as_str().unwrap_or("")
    );
    for header in sent["headers"].as_array().into_iter().flatten() {
        lines.push_str(&format!(
            "{}: {}\n",
            header["key"].as_str().unwrap_or(""),
            header["value"].as_str().unwrap_or("")
        ));
    }
    match sent["bodyPreview"].as_str() {
        Some(body) if !body.is_empty() => {
            lines.push('\n');
            lines.push_str(body);
        }
        _ => lines.push_str("\nNo body was sent. Secrets are shown as ••••."),
    }
    text(look, lines)
}

fn compared<'a>(state: &'a HttpState, look: &Look, entry: &Value) -> Element<'a, Msg> {
    let Some((_, result)) = state
        .results
        .compare_view
        .as_ref()
        .filter(|(of, _)| entry["id"] == *of)
    else {
        return note(look, "Loading the earlier run…");
    };
    match result {
        Err(reason) => note(look, *reason),
        Ok(diff) => {
            let side = |entry: Option<&Value>| {
                entry.map_or_else(String::new, |entry| {
                    format!("{} ({})", clock(entry), status_word(entry))
                })
            };
            let sides = format!(
                "Left: {} · Right: {}",
                side(results::previous_run(&state.history, entry)),
                side(Some(entry))
            );
            ui::scroll_sized(
                look,
                column![note(look, sides), changes::body_rows(look, diff)],
                Length::Fill,
                Length::Fill,
            )
        }
    }
}

/// The call's facts and actions over its kept response.
pub(super) fn open_call<'a>(
    state: &'a HttpState,
    look: &Look,
    entry: &'a Value,
) -> Element<'a, Msg> {
    let response = &entry["response"];
    let rows = |key: &str| response[key].as_array().map_or(&[][..], Vec::as_slice);
    let comparing = state.results.compare.as_deref() == entry["id"].as_str();
    let content: Element<'a, Msg> = if response.is_null() {
        note(
            look,
            if entry["status"].is_null() {
                "This call failed before a response arrived, so there is nothing stored."
            } else {
                "The response was not kept for this call (the runner can skip saving responses)."
            },
        )
    } else if let Some(error) = response["error"].as_str() {
        text(look, error.to_owned())
    } else if comparing {
        compared(state, look, entry)
    } else {
        let mut tabs = row![].spacing(ui::tokens::SP_H);
        for (index, label) in TABS.into_iter().enumerate() {
            tabs = tabs.push(http_kit::pill_tab(
                look,
                None,
                Some(label.to_owned()),
                None,
                state.history_tab == index,
                Msg::Http(HttpMsg::HistoryTab(index)),
            ));
        }
        let inner: Element<'a, Msg> = match state.history_tab {
            0 => body(state, look, response),
            1 => detail::pairs(look, rows("headers"), ["key", "value"], "No headers."),
            2 => detail::test_rows(look, rows("tests")),
            3 if response["timing"].is_object() => detail::timing(look, response),
            3 => note(look, "Timing was not kept for this call."),
            _ => sent(look, response),
        };
        column![
            container(tabs.wrap()).padding(Padding::from([ui::tokens::SP1, ui::tokens::SP2])),
            inner
        ]
        .into()
    };
    column![head(state, look, entry), ui::card::seam(look), content]
        .height(Length::Fill)
        .into()
}

/// The request's History tab: its calls over the picked one.
pub(in crate::view) fn request_history<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let Some(picked) = results::picked_call(state) else {
        return container(ui::empty(
            look,
            "No runs yet",
            "Every time this request is sent, by you, an agent or the runner, it is listed here \
             with its response.",
            Vec::new(),
        ))
        .into();
    };
    let look_copy = *look;
    responsive(move |room| runs_and_call(state, look_copy, picked, room.height)).into()
}

/// Shorter than this, the list and the open call scroll together instead of running over.
const SHORT: f32 = 330.0;

/// The runs above the open one.
fn runs_and_call<'a>(
    state: &'a HttpState,
    look_copy: Look,
    picked: &'a Value,
    height: f32,
) -> Element<'a, Msg> {
    let look = &look_copy;
    let list = responsive(move |room| {
        let look = &look_copy;
        let mut rows = column![].spacing(ui::tokens::SP_H);
        for entry in results::request_runs(state) {
            let id = entry["id"].as_str().unwrap_or("").to_owned();
            rows = rows.push(run_row(
                look,
                entry,
                entry["id"] == picked["id"],
                false,
                room.width < NARROW,
                say(ResultMsg::PickRun(id)),
            ));
        }
        ui::scroll_sized(
            look,
            container(rows).padding(ui::tokens::SP2),
            Length::Fill,
            Length::Fill,
        )
    });
    let short = height < SHORT;
    let (list_height, call_height) = if short {
        (Length::Fixed(96.0), Length::Fixed(SHORT - 96.0))
    } else {
        (Length::FillPortion(34), Length::FillPortion(66))
    };
    let both = column![
        container(list).height(list_height),
        ui::card::seam(look),
        container(open_call(state, look, picked)).height(call_height),
    ];
    if short {
        ui::scroll(look, both)
    } else {
        both.into()
    }
}
