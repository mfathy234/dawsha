//! The dialogs over the screen: the connection form, discovery, the whole value, the save name
//! and every confirmation.

use super::{connection_form::connection_form, db};
use crate::app::db::{changes_to, Confirm, DbMsg, PaneTarget};
use crate::app::{App, Msg};
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, stack};
use iced::{Element, Length};

/// `screen` under the open dialog, if one is open.
pub(in crate::view) fn layer<'a>(
    look: &Look,
    app: &'a App,
    screen: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let state = &app.db;
    if let Some(confirm) = &state.confirm {
        let dialog = question(look, app, confirm);
        return ui::modal(look, screen, dialog, db(DbMsg::Answer(false)));
    }
    if state.save_dialog.is_some() {
        return ui::modal(look, screen, save_name(look, app), db(DbMsg::CloseSave));
    }
    if let Some((column, value)) = &state.inspect {
        let content = column![
            ui::t(look, Role::SectionTitle, column.clone()),
            iced::widget::container(ui::scroll(look, ui::t(look, Role::MonoSm, value.clone())))
                .height(Length::Shrink)
                .max_height(360.0),
            iced::widget::row![
                iced::widget::Space::new().width(Length::Fill),
                ui::btn(look, Kind::Default, "Close").on_press(db(DbMsg::CloseInspect)),
            ],
        ]
        .spacing(ui::tokens::SP3);
        let dialog = ui::dialog_card(look, 620.0, content);
        return ui::modal(look, screen, dialog, db(DbMsg::CloseInspect));
    }
    if state.discovery_open {
        let dialog = ui::dialog_card(look, 620.0, discovery(look, app));
        return ui::modal(look, screen, dialog, db(DbMsg::CloseDiscovery));
    }
    if state.connection_dialog_open {
        let width = (app.window.width - app.sidebar_width() - 32.0).min(720.0);
        // The same gap above and below when the form is taller than the window.
        let dialog =
            iced::widget::container(ui::dialog_card(look, width, connection_form(look, app)))
                .padding(iced::Padding::from([ui::tokens::SP4, 0.0]));
        return ui::modal(look, screen, dialog, db(DbMsg::CloseForm));
    }
    // Always the same shape, so scroll positions under it survive a dialog opening.
    stack![screen].into()
}

fn discovery<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let mut choices = column![].spacing(ui::tokens::SP1);
    for (index, candidate) in app.db.candidates.iter().enumerate() {
        let address = candidate.file.as_deref().map_or_else(
            || format!("{}:{}", candidate.host, candidate.port),
            |path| {
                let shown = path.to_string_lossy();
                shown.strip_prefix(r"\\?\").unwrap_or(&shown).to_owned()
            },
        );
        choices = choices.push(
            ui::list_row(look, candidate.name.clone())
                .light()
                .secondary(address)
                .on_press(db(DbMsg::PickCandidate(index))),
        );
    }
    column![
        ui::t(look, Role::DialogTitle, "Local databases"),
        ui::t(look, Role::Body, "Choose a local service to fill in connection details. Dawsha will not connect until you test or save it."),
        choices,
        ui::btn(look, Kind::Default, "Cancel").on_press(db(DbMsg::CloseDiscovery)),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

fn save_name<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let name = app
        .db
        .save_dialog
        .as_ref()
        .map_or("", |dialog| dialog.name.as_str());
    let connection = app.db.connection_text("name");
    let ready = !name.trim().is_empty();
    let field = ui::field(look, "", name)
        .label("Name")
        .help("It is saved for this connection only, on this computer.")
        .id(iced::widget::Id::new("db-save-name"))
        .on_input(|value| db(DbMsg::SaveName(value)))
        .on_submit(db(DbMsg::ConfirmSave));
    ui::dialog_frame(
        look,
        format!("Save this query on {connection}"),
        field.into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(db(DbMsg::CloseSave))
                .into(),
            ui::btn(look, Kind::Primary, "Save query")
                .on_press_maybe(ready.then_some(db(DbMsg::ConfirmSave)))
                .into(),
        ],
    )
}

/// What removing the shown connection would also drop; empty for another one.
fn unsaved(app: &App, id: &str) -> String {
    if app.db.selected == id {
        app.db.unsaved_words()
    } else {
        String::new()
    }
}

/// The short label that fits beside Cancel; the sentence above keeps the full list.
fn removal_label(app: &App, name: &str) -> String {
    let count: usize = app.db.docs.iter().map(|d| d.unsaved()).sum();
    let noun = if count == 1 { "change" } else { "changes" };
    format!("Remove {} and {count} {noun}", ui::fit_text(name, 22))
}

/// Title, sentence, the confirming button's label and whether it destroys something.
fn words(app: &App, confirm: &Confirm) -> (String, String, String, bool) {
    let connection = app.db.connection_text("name");
    let engine = app.db.engine();
    let of = |id: u64| app.db.docs.iter().find(|d| d.id == id);
    let lost =
        |id: u64| of(id).map_or_else(String::new, |d| changes_to(d.unsaved(), &d.table_name()));
    match confirm {
        Confirm::RemoveConnection { id, name } => {
            let what = unsaved(app, id);
            let sentence = format!("{name} and its saved password or connection string are removed from this computer. The database itself is not changed.");
            let (sentence, label) = if what.is_empty() {
                (sentence, format!("Remove {name}"))
            } else {
                (
                    format!("{sentence} The changes you have not saved are discarded: {what}."),
                    removal_label(app, name),
                )
            };
            (format!("Remove {name}?"), sentence, label, true)
        }
        Confirm::Write { .. } => (
            format!("Run this statement on {connection}?"),
            format!("It may change data or structure in {connection}, and it cannot be undone from here."),
            format!("Run on {connection}"),
            true,
        ),
        Confirm::AllowChanges { name, .. } => (
            format!("Allow changes on {name}?"),
            format!("Read only is turned off for this connection. You can then edit rows and run statements that change data in {name}. Every save still asks first. Agents still cannot change anything."),
            format!("Allow changes on {name}"),
            false,
        ),
        Confirm::DeleteSaved { name, .. } => (
            format!("Delete {name}?"),
            format!("This removes the saved query \"{name}\" from {connection}. The database itself is not changed."),
            format!("Delete {name}"),
            true,
        ),
        Confirm::ReplaceSaved { name, .. } => (
            format!("Replace {name}?"),
            format!("The saved query \"{name}\" on {connection} is replaced."),
            format!("Replace {name}"),
            true,
        ),
        Confirm::ClearHistory => (
            format!("Clear history of {connection}?"),
            format!("The statements you ran on {connection} are forgotten."),
            format!("Clear history of {connection}"),
            true,
        ),
        Confirm::DeleteRow { doc, row } => {
            let (name, key, table) = of(*doc).map_or_else(Default::default, |d| {
                let table = d.title(engine);
                d.edits.as_ref().map_or_else(Default::default, |e| {
                    (
                        e.label(d.rows(), *row),
                        e.key_text(d.rows(), *row),
                        table.clone(),
                    )
                })
            });
            let key = if key.is_empty() {
                key
            } else {
                format!(" ({key})")
            };
            (
                format!("Delete {name}?"),
                format!("{name}{key} will be removed from {table} when you save. Until then you can undo it."),
                format!("Delete {name}"),
                true,
            )
        }
        Confirm::Rerun { doc, .. } => {
            let what = lost(*doc);
            (
                format!("Run the query and discard {what}?"),
                "The changes you have not saved will be lost.".into(),
                format!("Discard {what}"),
                true,
            )
        }
        Confirm::Discard { doc } => {
            let what = lost(*doc);
            (
                format!("Discard {what}?"),
                "The rows go back to what is in the database.".into(),
                format!("Discard {what}"),
                true,
            )
        }
        Confirm::CloseDoc { doc } => {
            let what = lost(*doc);
            let title = of(*doc).map_or_else(String::new, |d| d.title(engine));
            (
                format!("Close {title} and discard {what}?"),
                "They have not been saved.".into(),
                format!("Discard {what}"),
                true,
            )
        }
        Confirm::Reload { doc } => {
            let what = lost(*doc);
            (
                format!("Reload and discard {what}?"),
                "They have not been saved.".into(),
                format!("Discard {what}"),
                true,
            )
        }
        Confirm::Switch { id, database } => {
            let name = app
                .db
                .connections
                .iter()
                .find(|c| c["id"] == id.as_str())
                .and_then(|c| c["name"].as_str())
                .unwrap_or("connection");
            let what = app.db.unsaved_words();
            (
                if database.is_empty() {
                    format!("Switch to {name} and discard {what}?")
                } else {
                    format!("Switch to {database} on {name} and discard {what}?")
                },
                if *id == app.db.selected {
                    "The tabs with changes close.".into()
                } else {
                    "The open tabs belong to this connection and close.".into()
                },
                format!("Discard {what}"),
                true,
            )
        }
        Confirm::Save { doc } => {
            let (count, table, redis) = of(*doc).map_or_else(Default::default, |d| {
                (d.pending(), d.table_name(), d.redis.is_some())
            });
            let noun = if count == 1 { "change" } else { "changes" };
            let target = if redis { "key" } else { "table" };
            (
                format!("Save {count} {noun} to {table}?"),
                format!("This writes to the {target} {table} in {connection}. It cannot be undone from here."),
                format!("Save to {table}"),
                false,
            )
        }
        Confirm::PaneSwitch { doc, to } => {
            let what = lost(*doc);
            let old = of(*doc).map_or_else(String::new, |d| d.table_name());
            let next = match to {
                PaneTarget::Table(table) => table.clone(),
                PaneTarget::Doc(id) => of(*id).map_or_else(String::new, |d| d.title(engine)),
                PaneTarget::Query | PaneTarget::NewQuery => "a query".to_owned(),
            };
            (
                format!("Switch to {next} and discard {what}?"),
                format!("The changes to {old} have not been saved."),
                format!("Discard {what}"),
                true,
            )
        }
        Confirm::ClosePane => {
            let what = app.db.unsaved_words();
            (
                format!("Close {connection} and discard {what}?"),
                "They have not been saved.".into(),
                format!("Discard {what}"),
                true,
            )
        }
        Confirm::Clipped { .. } => (
            "Export the clipped rows?".into(),
            "Some values were cut when they were loaded, so these INSERT statements would not copy the data exactly.".into(),
            "Export them anyway".into(),
            false,
        ),
    }
}

fn question<'a>(look: &Look, app: &'a App, confirm: &Confirm) -> Element<'a, Msg> {
    let (title, sentence, label, destroys) = words(app, confirm);
    let mut body = column![ui::t(look, Role::Body, sentence)].spacing(ui::tokens::SP2);
    if let Confirm::Write { sql, .. } = confirm {
        let text = ui::t(look, Role::MonoSm, ui::fit_text(sql, 1_000));
        body = body.push(ui::grid::well(
            look,
            iced::widget::container(ui::scroll(look, text))
                .height(Length::Shrink)
                .max_height(160.0),
        ));
    }
    if let Confirm::Save { doc } = confirm {
        let previews = app
            .db
            .docs
            .iter()
            .find(|d| d.id == *doc)
            .map(|d| &d.previews);
        let lines = previews
            .into_iter()
            .flatten()
            .fold(column![].spacing(2), |lines, (sql, ok)| {
                lines.push(ui::sql_highlight::preview(look, sql, !*ok))
            });
        body = body.push(ui::grid::well(
            look,
            iced::widget::container(ui::scroll(look, lines))
                .height(Length::Shrink)
                .max_height(160.0),
        ));
    }
    let kind = if destroys {
        Kind::Danger
    } else {
        Kind::Primary
    };
    let actions = vec![
        ui::btn(look, Kind::Default, "Cancel")
            .on_press(db(DbMsg::Answer(false)))
            .into(),
        ui::btn(look, kind, ui::fit_text(&label, 60))
            .on_press(db(DbMsg::Answer(true)))
            .into(),
    ];
    ui::dialog_frame(look, title, body.into(), actions)
}
