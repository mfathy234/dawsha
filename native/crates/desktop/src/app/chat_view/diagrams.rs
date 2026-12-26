//! Mermaid and PlantUML pictures of the thread: drawn away from the window thread, kept, and saved as SVG.

use super::{msg, turns_by_row, ChatViewMsg, Msg};
use crate::app::App;
use crate::chat_view_state::{Diagram, DIAGRAM_MAX};
use crate::diagram_draw::{self, Colors, Format};
use dawsha_chat::markdown::Block;
use dawsha_chat::ToolCard;
use iced::advanced::svg::Data;
use iced::Task;
use std::sync::Arc;

/// The two diagram languages a fence can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Mermaid,
    PlantUml,
}

/// The diagram a fence tag asks for, or None for ordinary code.
pub fn language(tag: &str) -> Option<Language> {
    match tag.trim().to_ascii_lowercase().as_str() {
        "mermaid" => Some(Language::Mermaid),
        "plantuml" | "puml" | "uml" => Some(Language::PlantUml),
        _ => None,
    }
}

fn diagram_sources<'a>(blocks: &'a [Block], out: &mut Vec<(Language, &'a str)>) {
    for block in blocks {
        match block {
            Block::Code {
                text,
                lang,
                unclosed: false,
            } if !text.trim().is_empty() => out.extend(language(lang).map(|l| (l, text.as_str()))),
            Block::Quote(inner) => diagram_sources(inner, out),
            _ => {}
        }
    }
}

/// The diagram blocks of the thread's messages and plans.
fn wanted(app: &App) -> Vec<(Language, String)> {
    let view = &app.chat.view;
    let mut found = Vec::new();
    for turn in turns_by_row(app).into_iter().flatten() {
        let plan = match turn.tool.as_ref().and_then(|call| call.card.as_ref()) {
            Some(ToolCard::Plan(plan)) => view.docs.get(plan.as_str()),
            _ => None,
        };
        for doc in view.docs.get(&turn.text).into_iter().chain(plan) {
            diagram_sources(doc, &mut found);
        }
    }
    found
        .into_iter()
        .filter(|(_, source)| source.len() <= DIAGRAM_MAX)
        .map(|(language, source)| (language, source.to_string()))
        .collect()
}

/// Starts drawing each diagram of the thread that has no picture yet. A PlantUML picture looks the same in every
/// theme, so it is kept once.
pub fn draw(app: &mut App) -> Task<Msg> {
    let now = Colors::now(&app.settings);
    let mut tasks = Vec::new();
    for (language, source) in wanted(app) {
        let colors = match language {
            Language::Mermaid => now,
            Language::PlantUml => Colors::default(),
        };
        let key = (colors, source.clone());
        if app.chat.view.diagrams.contains_key(&key) {
            continue;
        }
        app.chat.view.diagrams.insert(key, Diagram::Drawing);
        let jar = app.settings.more.plantuml_jar_path.clone();
        let text = source.clone();
        let drawn = async move {
            match language {
                Language::Mermaid => diagram_draw::paint(&text, colors)
                    .map(|picture| (picture.svg, picture.width))
                    .map_err(|fault| fault.full()),
                Language::PlantUml => plantuml(jar, text).await,
            }
        };
        tasks.push(crate::work::perform(drawn, move |result| {
            msg(ChatViewMsg::DiagramDrawn(colors, source.clone(), result))
        }));
    }
    Task::batch(tasks)
}

/// Draws the thread again once it is shown in other colours than it was drawn in.
pub fn recolor(app: &mut App, colors: Colors) -> Task<Msg> {
    if app
        .chat
        .view
        .colors
        .replace(colors)
        .is_none_or(|old| old == colors)
    {
        return Task::none();
    }
    draw(app)
}

/// Java draws in a folder of its own that holds nothing, so a reply's text can include no file of a project.
async fn plantuml(jar: String, source: String) -> Result<(Arc<str>, f32), String> {
    let (done, drawn) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let folder = dawsha_recordings::paths::user_data_dir().join("chat-diagrams");
        let drawn = std::fs::create_dir_all(&folder)
            .map_err(|_| "Could not prepare the diagram folder.".to_string())
            .and_then(|()| crate::plantuml::draw_in(&jar, &folder, &source));
        let _ = done.send(drawn);
    });
    let bytes = drawn
        .await
        .map_err(|_| "PlantUML could not draw this diagram.".to_string())??;
    let picture = on_paper(&String::from_utf8_lossy(&bytes));
    let width = width_of(&picture);
    Ok((picture.into(), width))
}

/// PlantUML asks for its white background in CSS, which the window's renderer leaves out.
fn on_paper(svg: &str) -> String {
    let body = svg
        .find("<svg")
        .and_then(|at| svg[at..].find('>').map(|end| at + end + 1));
    match body.filter(|_| svg.contains("background:#FFFFFF")) {
        Some(at) => format!(
            "{}<rect width=\"100%\" height=\"100%\" fill=\"#FFFFFF\"/>{}",
            &svg[..at],
            &svg[at..]
        ),
        None => svg.to_string(),
    }
}

fn width_of(picture: &str) -> f32 {
    picture
        .split_once("viewBox=\"")
        .and_then(|(_, rest)| rest.split('"').next())
        .and_then(|view| view.split_whitespace().nth(2))
        .and_then(|width| width.parse().ok())
        .unwrap_or(640.0)
}

/// The kept drawing of a block: the one of these colours, or the theme-less one, or an older theme's while the new
/// one is being drawn.
pub fn drawn<'a>(app: &'a App, source: &str) -> Option<&'a Diagram> {
    let now = Colors::now(&app.settings);
    let diagrams = &app.chat.view.diagrams;
    let kept = |colors: Colors| {
        diagrams
            .get(&(colors, source.to_string()))
            .filter(|diagram| !matches!(diagram, Diagram::Drawing))
    };
    kept(now).or_else(|| kept(Colors::default())).or_else(|| {
        diagrams
            .iter()
            .find(|((_, text), diagram)| text == source && matches!(diagram, Diagram::Drawn(..)))
            .map(|(_, diagram)| diagram)
    })
}

pub(super) fn save(app: &App, source: String) -> Task<Msg> {
    let Some(Diagram::Drawn(picture, _)) = drawn(app, &source) else {
        return Task::none();
    };
    let Data::Bytes(picture) = picture.data().clone() else {
        return Task::none();
    };
    let ground = Colors::now(&app.settings).stage;
    let svg = String::from_utf8_lossy(&picture).into_owned();
    // A PlantUML picture brings its own paper.
    let svg = match svg.contains("fill=\"#FFFFFF\"") {
        true => svg,
        false => diagram_draw::with_ground(&svg, ground),
    };
    crate::work::perform(
        diagram_draw::save(svg.into(), "diagram".into(), Format::Svg, ground),
        |result| msg(ChatViewMsg::Saved(result.map(|_| ()))),
    )
}
