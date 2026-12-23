//! Mermaid pictures of the thread: drawn away from the window thread, once for each theme, and saved as SVG.

use super::{msg, turns_by_row, ChatViewMsg, Msg};
use crate::app::App;
use crate::chat_view_state::{Diagram, DIAGRAM_MAX};
use crate::ui::look::Look;
use dawsha_chat::markdown::Block;
use dawsha_chat::ToolCard;
use iced::Task;
use std::sync::Arc;

fn diagram_sources<'a>(blocks: &'a [Block], out: &mut Vec<&'a str>) {
    for block in blocks {
        match block {
            Block::Code {
                text,
                lang,
                unclosed: false,
            } if lang.eq_ignore_ascii_case("mermaid") && !text.trim().is_empty() => out.push(text),
            Block::Quote(inner) => diagram_sources(inner, out),
            _ => {}
        }
    }
}

/// Starts drawing each Mermaid block of the thread that has no picture for this theme yet.
pub fn draw(app: &mut App) -> Task<Msg> {
    let dark = !Look::new(crate::theme::palette_of(&app.settings)).light;
    let view = &app.chat.view;
    let plans = turns_by_row(app).into_iter().flatten().filter_map(|turn| {
        match turn.tool.as_ref().and_then(|call| call.card.as_ref()) {
            Some(ToolCard::Plan(plan)) => view.docs.get(plan.as_str()),
            _ => None,
        }
    });
    let mut wanted = Vec::new();
    let messages = turns_by_row(app)
        .into_iter()
        .flatten()
        .filter_map(|turn| view.docs.get(&turn.text));
    for doc in messages.chain(plans) {
        diagram_sources(doc, &mut wanted);
    }
    let wanted: Vec<String> = wanted
        .into_iter()
        .filter(|source| source.len() <= DIAGRAM_MAX)
        .filter(|source| !view.diagrams.contains_key(&(dark, source.to_string())))
        .map(str::to_owned)
        .collect();
    let tasks: Vec<Task<Msg>> = wanted
        .into_iter()
        .map(|source| {
            app.chat
                .view
                .diagrams
                .insert((dark, source.clone()), Diagram::Drawing);
            let text = source.clone();
            Task::perform(async move { paint(&text, dark) }, move |result| {
                msg(ChatViewMsg::DiagramDrawn(dark, source.clone(), result))
            })
        })
        .collect();
    Task::batch(tasks)
}

/// Draws one Mermaid source as SVG with its own width. A drawing that would load anything is refused.
pub fn paint(source: &str, dark: bool) -> Result<(Arc<str>, f32), String> {
    let theme = if dark {
        mermaid_svg::Theme::dark()
    } else {
        mermaid_svg::Theme::default()
    };
    let picture = mermaid_svg::render_with(source, &theme)
        .map_err(|error| error.to_string().lines().next().unwrap_or("").to_string())?;
    if picture.contains("<image") || picture.contains("<script") {
        return Err("The diagram asks to load another file.".into());
    }
    let width = picture
        .split_once("viewBox=\"")
        .and_then(|(_, rest)| rest.split('"').next())
        .and_then(|view| view.split_whitespace().nth(2))
        .and_then(|width| width.parse().ok())
        .unwrap_or(640.0);
    Ok((picture.into(), width))
}

pub(super) fn save(app: &App, source: String) -> Task<Msg> {
    let dark = !Look::new(crate::theme::palette_of(&app.settings)).light;
    Task::perform(
        async move {
            let (picture, _) = paint(&source, dark)?;
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Save diagram")
                .set_file_name("diagram.svg")
                .add_filter("SVG", &["svg"])
                .save_file()
                .await
            else {
                return Ok(());
            };
            if !dawsha_core::local_path::is_local(file.path()) {
                return Err("Network and device paths are not used.".to_string());
            }
            file.write(picture.as_bytes())
                .await
                .map_err(|_| "Could not save this diagram.".to_string())
        },
        |result| msg(ChatViewMsg::Saved(result)),
    )
}
