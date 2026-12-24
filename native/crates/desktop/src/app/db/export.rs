//! Copies or saves the rows a grid shows.

use super::{worker, Confirm, DbMsg};
use crate::app::{App, Msg};
use dawsha_db::{
    export::{clipping_note, export_file_name, format_rows, ExportFormat, ExportSource},
    types::Engine,
};
use iced::Task;
use std::path::{Path, PathBuf};

struct Shown {
    doc: u64,
    source: ExportSource,
    note: String,
    name: String,
}

fn shown(app: &App) -> Option<Shown> {
    let doc = app.db.active_doc()?;
    let result = doc.result.as_deref()?;
    let (columns, rows) = doc.shown()?;
    let engine = match app.db.engine() {
        "postgres" => Engine::Postgres,
        "mysql" => Engine::Mysql,
        "sqlserver" => Engine::SqlServer,
        "mongodb" => Engine::MongoDb,
        _ => Engine::Sqlite,
    };
    let (schema, table) = match &doc.kind {
        super::DocKind::Table { schema, table } => (schema.clone(), Some(table.clone())),
        super::DocKind::Query { .. } => (String::new(), None),
    };
    let note = clipping_note(&rows, result.truncated, rows.len());
    Some(Shown {
        doc: doc.id,
        name: table.clone().unwrap_or_else(|| doc.title(app.db.engine())),
        source: ExportSource {
            engine,
            schema,
            table,
            columns,
            rows,
        },
        note,
    })
}

fn note_of(app: &mut App, doc: u64, message: String) {
    if let Some(doc) = app.db.doc_mut(doc) {
        doc.note = (!message.is_empty()).then_some(message);
    }
}

fn label(format: ExportFormat) -> &'static str {
    super::COPY_FORMATS
        .iter()
        .find(|(f, _)| *f == format)
        .map_or("rows", |(_, name)| *name)
}

/// Copies (`save` false) or saves the shown rows; clipped INSERT statements are asked about.
pub(super) fn export(app: &mut App, format: ExportFormat, save: bool, agreed: bool) -> Task<Msg> {
    app.db.menu = None;
    let Some(shown) = shown(app) else {
        return Task::none();
    };
    if format == ExportFormat::Sql && !shown.note.is_empty() && !agreed {
        app.db.confirm = Some(Confirm::Clipped { save });
        return Task::none();
    }
    let text = format_rows(format, &shown.source);
    if text.len() > dawsha_db::export::MAX_EXPORT_CHARS {
        note_of(app, shown.doc, "The export is too large.".into());
        return Task::none();
    }
    let truncated = if shown.note.is_empty() {
        String::new()
    } else {
        format!(" Truncated: {}.", shown.note)
    };
    let count = shown.source.rows.len();
    let doc = shown.doc;
    if !save {
        note_of(
            app,
            doc,
            format!("Copied {count} rows as {}.{truncated}", label(format)),
        );
        return iced::clipboard::write(text);
    }
    let roots = export_roots(app);
    let file_name = export_file_name(&shown.name, format);
    let title = format!("Export {}", label(format));
    crate::work::perform(
        async move {
            let Some(target) = rfd::AsyncFileDialog::new()
                .set_title(title)
                .set_file_name(file_name)
                .save_file()
                .await
            else {
                return Ok(String::new());
            };
            write_export(target.path(), &roots, &text)
                .map(|path| format!("Saved {count} rows to {path}.{truncated}"))
        },
        move |result| Msg::Databases(DbMsg::Exported(doc, result)),
    )
}

/// Puts the export's outcome on its document.
pub(super) fn exported(app: &mut App, doc: u64, result: Result<String, String>) {
    note_of(app, doc, result.unwrap_or_else(|error| error));
}

fn export_roots(app: &App) -> Vec<PathBuf> {
    let (_, mut roots) = worker::paths();
    if let Some(project) = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| PathBuf::from(&launch.cwd))
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| app.settings.folder.as_deref().map(PathBuf::from))
    {
        roots.push(project);
    }
    roots
}

fn write_export(path: &Path, roots: &[PathBuf], text: &str) -> Result<String, String> {
    let outside = || "The export file must be inside an allowed folder.".to_owned();
    let parent = path
        .parent()
        .ok_or_else(outside)?
        .canonicalize()
        .map_err(|_| "The export folder could not be opened.".to_owned())?;
    let allowed: Vec<_> = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    if !allowed.iter().any(|root| parent.starts_with(root)) {
        return Err(outside());
    }
    let target = if path.exists() {
        let canonical = path
            .canonicalize()
            .map_err(|_| "The export target could not be opened.".to_owned())?;
        if !allowed.iter().any(|root| canonical.starts_with(root)) {
            return Err(outside());
        }
        canonical
    } else {
        parent.join(path.file_name().ok_or_else(outside)?)
    };
    std::fs::write(target, text).map_err(|_| "The export file could not be saved.".to_owned())?;
    Ok(path.display().to_string())
}
