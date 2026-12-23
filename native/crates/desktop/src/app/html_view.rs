//! The preview of untrusted HTML, in Files and in an HTTP response: one locked-down native view that exists only while
//! its place is on the screen, and hides while anything would be drawn over it.

use super::files::preview::{previewing, Content};
use super::http::{HttpMsg, HttpPage, ResponseSection};
use super::{App, Layout, Msg};
use crate::files_ui::FilesMode;
use dawsha_browser::{BrowserEvent, Operation, PreviewPage};
use iced::{window, Rectangle, Task};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The first view's number; the browser counts from one, so the two never meet.
pub const FIRST_ID: u64 = 1 << 63;
const MAX_ASSET_BYTES: u64 = 32 * 1024 * 1024;
/// Smaller than this and the page is not worth showing.
const MIN_PAGE: f32 = 8.0;
const NO_WEBVIEW: &str = "The preview needs WebView2, so the source is shown.";

/// What a view shows. A new source means a new view.
#[derive(Debug, Clone)]
pub enum Source {
    File {
        root: String,
        path: String,
        run: u64,
    },
    Response(Arc<str>),
}

/// What should be shown now, borrowed so that asking after every message copies nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum Wanted<'a> {
    File {
        root: &'a str,
        path: &'a str,
        run: u64,
    },
    Response(&'a str),
}

#[derive(Debug)]
struct Shown {
    id: u64,
    source: Source,
    made: bool,
    placed: Option<(Rectangle, bool)>,
}

impl Shown {
    fn shows(&self, wanted: &Wanted<'_>) -> bool {
        let held = match &self.source {
            Source::File { root, path, run } => Wanted::File {
                root,
                path,
                run: *run,
            },
            Source::Response(text) => Wanted::Response(text),
        };
        held == *wanted
    }
}

#[derive(Debug, Default)]
pub struct HtmlView {
    stage: Option<Rectangle>,
    shown: Option<Shown>,
    count: u64,
}

#[derive(Debug, Clone)]
pub enum HtmlMsg {
    /// The layout gave the preview this room.
    Stage(Rectangle),
    Created(u64, Result<(), String>),
    CommandDone(u64, Result<(), String>),
    /// Pretty, Raw or Preview was chosen for the response.
    Response {
        raw: bool,
        preview: bool,
    },
}

fn wrap(message: HtmlMsg) -> Msg {
    Msg::Html(message)
}

/// The page whose place is on the screen, whether or not a menu covers it.
pub fn wanted(app: &App) -> Option<Wanted<'_>> {
    if app.show_settings || app.recording_replay.is_some() {
        return None;
    }
    match app.layout {
        Layout::Files => {
            let files = &app.files;
            let profiling = files.mode == FilesMode::Profiler && files.profiler.stage.is_some();
            if files.mode == FilesMode::SourceControl || profiling {
                return None;
            }
            let (root, path) = (files.folder.as_deref()?, files.active_path()?);
            let page = files.previews.pages.get(path)?;
            (previewing(files, path) && matches!(page.content, Content::Html)).then_some(
                Wanted::File {
                    root,
                    path,
                    run: page.run,
                },
            )
        }
        Layout::Http => {
            let http = &app.http;
            let body = match http.response_tab {
                ResponseSection::Body | ResponseSection::Request => true,
                ResponseSection::Diff => http.diff.view.is_none(),
                _ => false,
            };
            if !body || !http.response_preview || http.sending || http.page != HttpPage::Collections
            {
                return None;
            }
            let response = http.response.as_ref()?;
            let html = response["contentType"].as_str()?.contains("html");
            let text = response["bodyText"].as_str()?;
            (html && response["error"].is_null()).then_some(Wanted::Response(text))
        }
        Layout::Panel => {
            let session = super::http::session::shown(app)?;
            let call = super::http::quick::previewed(app, session)?;
            call["response"]["bodyText"].as_str().map(Wanted::Response)
        }
        _ => None,
    }
}

/// Follows the state every message leaves behind: makes, places, hides and destroys the view.
pub(super) fn sync(app: &mut App) -> Task<Msg> {
    let Some(main) = app.main_window else {
        return Task::none();
    };
    let wanted = wanted(app);
    let kept = match (&app.html.shown, &wanted) {
        (Some(shown), Some(wanted)) => shown.shows(wanted),
        (None, None) => true,
        _ => false,
    };
    if !kept {
        let close = match app.html.shown.take() {
            Some(old) if old.made => run(main, old.id, vec![Operation::Close]),
            _ => Task::none(),
        };
        return Task::batch([close, open(app, main)]);
    }
    place(app, main)
}

fn open(app: &mut App, main: window::Id) -> Task<Msg> {
    let (source, page) = match wanted(app) {
        Some(Wanted::File { root, path, run }) => {
            let Some(page) = app.files.previews.pages.get(path) else {
                return Task::none();
            };
            let html = page.source.clone();
            let (folder, name) = (root.to_string(), path.to_string());
            let files = Arc::new(move |asked: &str| asset(&folder, &name, asked));
            let source = Source::File {
                root: root.to_string(),
                path: path.to_string(),
                run,
            };
            let page = PreviewPage {
                html,
                files: Some(files),
            };
            (source, page)
        }
        Some(Wanted::Response(text)) => {
            let html: Arc<str> = text.into();
            let page = PreviewPage {
                html: html.clone(),
                files: None,
            };
            (Source::Response(html), page)
        }
        None => return Task::none(),
    };
    app.html.count += 1;
    let id = FIRST_ID + app.html.count;
    app.html.shown = Some(Shown {
        id,
        source,
        made: false,
        placed: None,
    });
    let profile = dawsha_browser::preview_directory(&dawsha_supervisor::paths::data_dir());
    window::run(main, move |window| {
        dawsha_browser::create_preview(id, &Handle(window), &profile, page)
    })
    .map(move |result| wrap(HtmlMsg::Created(id, result)))
}

fn place(app: &mut App, main: window::Id) -> Task<Msg> {
    let in_front = crate::view::preview_in_front(app);
    let stage = app
        .html
        .stage
        .map(|stage| crate::view::beside_pip(app, stage));
    let (Some(shown), Some(stage)) = (app.html.shown.as_mut().filter(|shown| shown.made), stage)
    else {
        return Task::none();
    };
    let visible = in_front && stage.width > MIN_PAGE && stage.height > MIN_PAGE;
    if shown.placed == Some((stage, visible)) {
        return Task::none();
    }
    shown.placed = Some((stage, visible));
    let mut operations = Vec::new();
    if visible {
        operations.push(Operation::Bounds {
            x: stage.x,
            y: stage.y,
            width: stage.width,
            height: stage.height,
        });
    }
    operations.push(Operation::Visible(visible));
    run(main, shown.id, operations)
}

fn run(main: window::Id, id: u64, operations: Vec<Operation>) -> Task<Msg> {
    window::run(main, move |_| {
        operations
            .into_iter()
            .try_for_each(|operation| dawsha_browser::operate(id, operation))
    })
    .map(move |result| wrap(HtmlMsg::CommandDone(id, result)))
}

/// Lends iced's window handle to the web view builder for one callback.
struct Handle<'a>(&'a dyn window::Window);

impl window::raw_window_handle::HasWindowHandle for Handle<'_> {
    fn window_handle(
        &self,
    ) -> Result<window::raw_window_handle::WindowHandle<'_>, window::raw_window_handle::HandleError>
    {
        self.0.window_handle()
    }
}

pub(super) fn update(app: &mut App, message: HtmlMsg) -> Task<Msg> {
    let current = app.html.shown.as_ref().map(|shown| shown.id);
    match message {
        HtmlMsg::Stage(stage) => app.html.stage = Some(stage),
        HtmlMsg::Created(id, result) => {
            if Some(id) != current {
                // Closed while it was being made.
                return match (app.main_window, result) {
                    (Some(main), Ok(())) => run(main, id, vec![Operation::Close]),
                    _ => Task::none(),
                };
            }
            match result {
                Ok(()) => {
                    if let Some(shown) = &mut app.html.shown {
                        shown.made = true;
                    }
                }
                Err(error) => show_source(app, error),
            }
        }
        HtmlMsg::CommandDone(id, Err(error)) if Some(id) == current => show_source(app, error),
        HtmlMsg::CommandDone(..) => {}
        HtmlMsg::Response { raw, preview } => {
            app.http.response_preview = preview;
            if !preview && raw != app.http.response_raw {
                return super::update(app, Msg::Http(HttpMsg::ToggleResponseRaw));
            }
        }
    }
    Task::none()
}

/// A preview that could not be made leaves the source in its place and says why.
fn show_source(app: &mut App, error: String) {
    let words = if error == dawsha_browser::NO_WEBVIEW {
        NO_WEBVIEW.to_string()
    } else {
        error
    };
    match app.html.shown.as_ref().map(|shown| &shown.source) {
        Some(Source::File { path, .. }) => {
            app.files.previews.choice.insert(path.clone(), false);
            app.files.notice = Some(words);
        }
        Some(Source::Response(_)) if app.layout == Layout::Panel => {
            app.http.quick.preview = None;
            app.http.quick.say(&words, false);
        }
        Some(Source::Response(_)) => {
            app.http.response_preview = false;
            app.http.notice = Some(words);
        }
        None => {}
    }
}

/// What the view itself reports: a clicked web link, or that it took the keyboard.
pub(super) fn event(app: &mut App, id: u64, event: BrowserEvent) -> Task<Msg> {
    if app.html.shown.as_ref().map(|shown| shown.id) != Some(id) {
        return Task::none();
    }
    match (event, app.main_window) {
        (BrowserEvent::ExternalLink(url), _) => Task::done(Msg::OpenExternal(url)),
        // Keys stay with the window, so Esc and the shortcuts work after a click in the page.
        (BrowserEvent::Focused, Some(main)) => run(main, id, vec![Operation::FocusWindow]),
        _ => Task::none(),
    }
}

/// The content type of a file a page may load from its folder: pictures, styles, fonts and media.
fn content_type(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        _ => return None,
    })
}

/// A file at `asked` below the page's folder, read only when its real place is still there, inside the project and on
/// this PC.
pub fn asset(root: &str, page: &str, asked: &str) -> Option<(&'static str, Vec<u8>)> {
    let local = |path: PathBuf| dawsha_core::local_path::is_local(&path).then_some(path);
    let real = |path: PathBuf| local(std::fs::canonicalize(local(path)?).ok()?);
    let asked = Path::new(asked);
    let inside = asked
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    if !inside {
        return None;
    }
    let root = real(PathBuf::from(root))?;
    let folder = real(root.join(page))?.parent()?.to_path_buf();
    let target = real(folder.join(asked))?;
    if !folder.starts_with(&root) || !target.starts_with(&folder) {
        return None;
    }
    let kind = content_type(&target)?;
    let info = std::fs::metadata(&target).ok()?;
    if !info.is_file() || info.len() > MAX_ASSET_BYTES {
        return None;
    }
    Some((kind, std::fs::read(target).ok()?))
}
