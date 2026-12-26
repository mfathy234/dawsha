//! The drawing leaving the editor: the clipboard, a file, or a session's message box.

use super::{links, show, App, DrawingMsg, Msg, Open};
use crate::app::notebook::diagrams::{copy_picture, said};
use crate::diagram_draw::{self as draw, Format};
use crate::drawing::svg::{self, Colors};
use crate::notebook::Link;
use dawsha_core::ids::SessionId;
use iced::Task;
use std::path::PathBuf;

/// The open session the note is linked to: where it is and what it is called.
pub fn target(app: &App, open: &Open) -> Option<(usize, String)> {
    let item = super::notebook::find(app, open.note.as_deref()?)?;
    item.links.iter().find_map(|linked| match &linked.to {
        Link::Session { id } => {
            let index = links::pane_of(app, id)?;
            let pane = app.panes.get(index).filter(|pane| !pane.ended())?;
            Some((index, pane.name.clone()))
        }
        Link::Task { .. } => None,
    })
}

pub(super) fn say(app: &mut App, words: String) {
    match app.drawing.open.as_mut() {
        Some(open) => open.editor.said = Some(words),
        None => app.status = words,
    }
}

/// The document of what is on the sheet now.
fn document(app: &App) -> Option<String> {
    let open = app.drawing.open.as_ref()?;
    let palette = crate::theme::palette_of(&app.settings);
    Some(svg::document(open.editor.items(), &Colors::of(&palette)))
}

fn told(result: Result<Option<String>, String>, copied: bool) -> Msg {
    Msg::Drawing(DrawingMsg::Told(said(result, copied)))
}

fn ground(app: &App) -> [u8; 3] {
    draw::Colors::now(&app.settings).stage
}

pub(super) fn copy(app: &mut App) -> Task<Msg> {
    let Some(document) = document(app) else {
        return Task::none();
    };
    let work = copy_picture(document.into(), ground(app));
    crate::work::perform(work, |result| told(result, true))
}

pub(super) fn save_as(app: &mut App, png: bool) -> Task<Msg> {
    let Some(document) = document(app) else {
        return Task::none();
    };
    let ground = ground(app);
    let Some(open) = app.drawing.open.as_mut() else {
        return Task::none();
    };
    open.save_menu = false;
    let name = show::file_stem(&open.editor.name);
    let svg = draw::with_ground(&document, ground);
    let format = if png { Format::Png } else { Format::Svg };
    let work = draw::save(svg.into(), name, format, ground);
    crate::work::perform(work, |result| told(result, false))
}

/// The picture as a new file in the folder pasted pictures go to.
fn picture_file(document: &str, ground: [u8; 3]) -> Result<PathBuf, String> {
    use std::io::Write;
    let bytes = draw::png(document, ground).ok_or("Could not make the picture.")?;
    let folder = std::env::var_os("DAWSHA_PASTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dawsha-paste"));
    let failed = |error: std::io::Error| format!("Could not save the picture: {error}");
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let path = folder.join(format!("drawing-{}.png", crate::drawing::store::new_id()));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(failed)?;
    Ok(path)
}

pub(super) fn send(app: &mut App) -> Task<Msg> {
    let target = app.drawing.open.as_ref().and_then(|open| target(app, open));
    let (Some((index, _)), Some(document)) = (target, document(app)) else {
        return Task::none();
    };
    let session = app.panes[index].snapshot.session;
    let ground = ground(app);
    crate::work::perform(
        async move { picture_file(&document, ground) },
        move |path| Msg::Drawing(DrawingMsg::Sent(session, path)),
    )
}

/// Attaches the picture the way a pasted one is. Nothing presses Enter.
pub(super) fn sent(app: &mut App, session: SessionId, path: Result<PathBuf, String>) -> Task<Msg> {
    let path = match path {
        Ok(path) => path,
        Err(why) => {
            say(app, why);
            return Task::none();
        }
    };
    let Some(pane) = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended())
    else {
        say(app, "That session is not open any more.".to_string());
        return Task::none();
    };
    let words = format!(
        "The picture is in {}’s message box. Nothing is sent until you press Enter.",
        pane.name
    );
    say(app, words);
    if !app.chat.shown(session) {
        super::super::paste::image_saved(app, session, Ok(Some(path)));
        return Task::none();
    }
    app.chat.select(Some(session));
    let task = super::super::chat::attach_path(app, path);
    app.select_focused_chat();
    task
}
