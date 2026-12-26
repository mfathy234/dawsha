//! A diagram going somewhere else: the clipboard, a file, a session's message box.

use super::{say, source_at, wrap, DiagramMsg, Place};
use crate::app::notebook::find;
use crate::app::{App, Msg};
use crate::diagram_draw::{self as draw, Colors, Format};
use crate::{note_blocks as blocks, notebook};
use iced::Task;
use std::sync::Arc;

/// The name a saved file starts with.
pub(in crate::app) fn stem(title: &str) -> String {
    let mut name = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            name.extend(c.to_lowercase());
        } else if !name.ends_with('-') && !name.is_empty() {
            name.push('-');
        }
    }
    let name: String = name.chars().take(60).collect();
    let name = name.trim_end_matches('-');
    if name.is_empty() {
        "diagram".to_string()
    } else {
        name.to_string()
    }
}

/// Puts the drawing on the clipboard as a picture. Only a press reaches this.
pub(in crate::app) async fn copy_picture(
    svg: Arc<str>,
    ground: [u8; 3],
) -> Result<Option<String>, String> {
    const FAILED: &str = "Could not copy the picture.";
    let pixels = draw::raster(&svg, ground).ok_or(FAILED)?;
    let image = arboard::ImageData {
        width: pixels.width() as usize,
        height: pixels.height() as usize,
        bytes: pixels.take().into(),
    };
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_image(image))
        .map_err(|_| FAILED)?;
    Ok(None)
}

pub(in crate::app) fn said(result: Result<Option<String>, String>, copied: bool) -> Option<String> {
    match result {
        Ok(Some(name)) => Some(format!("Saved as {name}")),
        Ok(None) => copied.then(|| "Copied as a picture".to_string()),
        Err(why) => Some(why),
    }
}

/// Copies or saves the editor's drawing, or with `place` the drawing of a note.
pub(super) fn out(app: &mut App, place: Option<Place>, format: Option<Format>) -> Task<Msg> {
    let colors = Colors::now(&app.settings);
    let picture = match &place {
        Some(place) => source_at(app, place).and_then(|source| {
            let drawn = app.notebook.diagrams.art.get(colors, &source)?;
            drawn.as_ref().ok().cloned()
        }),
        None => app
            .notebook
            .diagrams
            .editor
            .as_ref()
            .and_then(|e| e.picture.clone()),
    };
    let title = match (&place, app.notebook.diagrams.editor.as_ref()) {
        (Some((id, _)), _) => find(app, id),
        (None, Some(editor)) => editor.note().and_then(|id| find(app, id)),
        _ => None,
    };
    let name = stem(title.map_or("", |item| item.text.as_str()));
    let Some(picture) = picture else {
        app.status = "There is no drawing yet.".to_string();
        return Task::none();
    };
    let work = async move {
        match format {
            Some(format) => {
                let svg = draw::with_ground(&picture.svg, colors.stage);
                draw::save(svg.into(), name, format, colors.stage).await
            }
            None => copy_picture(picture.svg, colors.stage).await,
        }
    };
    let copied = format.is_none();
    crate::work::perform(work, move |result| {
        let words = said(result, copied);
        match &place {
            Some(place) => wrap(DiagramMsg::CardSaid(place.clone(), words)),
            None => wrap(DiagramMsg::Said(words)),
        }
    })
}

/// Only fills the message box of the session; Enter is never pressed.
pub(super) fn send_to(app: &mut App, index: usize) -> Task<Msg> {
    let Some(editor) = app.notebook.diagrams.editor.as_ref() else {
        return Task::none();
    };
    let note = editor.note().and_then(|id| find(app, id));
    let from = note.map_or_else(String::new, |item| {
        format!(" from the note “{}”", item.text)
    });
    let fence = blocks::add("", &editor.source());
    let text = notebook::clean_body(&format!(
        "Change this diagram{from}:\n\n{}",
        fence.trim_end()
    ));
    let words = match crate::app::pr_watch::insert_into_pane(app, index, &text) {
        Ok(name) => {
            format!("It is in {name}’s message box. Nothing is sent until you press Enter.")
        }
        Err(why) => why,
    };
    say(app, words)
}
