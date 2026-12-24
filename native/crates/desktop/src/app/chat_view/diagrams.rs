//! Mermaid and PlantUML pictures of the thread: drawn away from the window thread, kept, and saved as SVG.

use super::{msg, turns_by_row, ChatViewMsg, Msg};
use crate::app::App;
use crate::chat_view_state::{Diagram, DIAGRAM_MAX};
use crate::ui::look::Look;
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
    let dark = !Look::new(crate::theme::palette_of(&app.settings)).light;
    let mut tasks = Vec::new();
    for (language, source) in wanted(app) {
        let dark = dark && language == Language::Mermaid;
        let key = (dark, source.clone());
        if app.chat.view.diagrams.contains_key(&key) {
            continue;
        }
        app.chat.view.diagrams.insert(key, Diagram::Drawing);
        let jar = app.settings.more.plantuml_jar_path.clone();
        let text = source.clone();
        let drawn = async move {
            match language {
                Language::Mermaid => paint(&text, dark),
                Language::PlantUml => plantuml(jar, text).await,
            }
        };
        tasks.push(crate::work::perform(drawn, move |result| {
            msg(ChatViewMsg::DiagramDrawn(dark, source.clone(), result))
        }));
    }
    Task::batch(tasks)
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
    let width = width_of(&picture);
    Ok((picture.into(), width))
}

/// The kept drawing of a block: the one of this theme, or the theme-less one.
pub fn drawn<'a>(app: &'a App, source: &str) -> Option<&'a Diagram> {
    let dark = !Look::new(crate::theme::palette_of(&app.settings)).light;
    let diagrams = &app.chat.view.diagrams;
    diagrams
        .get(&(dark, source.to_string()))
        .or_else(|| diagrams.get(&(false, source.to_string())))
}

pub(super) fn save(app: &App, source: String) -> Task<Msg> {
    let Some(Diagram::Drawn(picture, _)) = drawn(app, &source) else {
        return Task::none();
    };
    let Data::Bytes(picture) = picture.data().clone() else {
        return Task::none();
    };
    crate::work::perform(
        async move {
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
            file.write(&picture)
                .await
                .map_err(|_| "Could not save this diagram.".to_string())
        },
        |result| msg(ChatViewMsg::Saved(result)),
    )
}
