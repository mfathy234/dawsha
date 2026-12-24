//! Runs the import from Dawsha 1: look, copy, then put in place on the window's own thread so no
//! settings save can come in between.

use super::{App, Msg};
use crate::data_import::{bringable, stamp, Codec, Dialog, ImportMsg};
use crate::old_app::Tidied;
use dawsha_migrate::{apply, resume, scan, stage, undo, undo_list, Resumed, Staged};
use iced::Task;
use std::path::{Path, PathBuf};

fn native(app: &App) -> Option<PathBuf> {
    app.settings_file
        .as_deref()?
        .parent()
        .map(Path::to_path_buf)
}

fn message(result: ImportMsg) -> Msg {
    Msg::DataImport(Box::new(result))
}

fn look(app: &mut App) -> Task<Msg> {
    let Some(native) = native(app) else {
        app.data_import = Some(Dialog::Failed(
            "There is no data folder to import into.".into(),
        ));
        return Task::none();
    };
    let source = app
        .released_folder
        .clone()
        .unwrap_or_else(dawsha_recordings::paths::user_data_dir);
    app.data_import = Some(Dialog::Looking);
    crate::work::perform(
        async move { scan(&source).map(|found| (Box::new(found), undo_list(&native).is_some())) },
        |result| message(ImportMsg::Looked(result)),
    )
}

/// Reads the settings file again, so what the window holds is what is on disk.
fn reload(app: &mut App) {
    let Some(path) = app.settings_file.clone() else {
        return;
    };
    let (settings, warnings) = super::load_settings_from(&path);
    if super::settings_are_locked(&warnings) {
        app.settings_file = None;
    }
    app.settings = settings;
    if let Some(warning) = warnings.first() {
        app.status = warning.clone();
    }
    crate::settings_more::share_agy_path(&app.settings.more.agy_path);
    super::status::apply_motion(app);
    super::agent_ui::sync_hub(app);
    crate::ui::fonts::set_choice(crate::ui::fonts::FontChoice {
        ui: app.settings.ui_font.clone(),
        code: app.settings.code_font.clone(),
        arabic: app.settings.arabic_font.clone(),
    });
}

fn put_in_place(app: &mut App, staged: &Staged) {
    let Some(native) = native(app) else {
        return;
    };
    if !super::prefs::save_now(app) {
        app.data_import = Some(Dialog::Failed(app.status.clone()));
        return;
    }
    let result = apply(&native, staged, &Codec, &stamp());
    reload(app);
    app.data_import = Some(match result {
        Ok(outcome) => Dialog::Done {
            outcome,
            running: staged.running,
        },
        Err(error) => Dialog::Failed(error),
    });
}

/// The list was not wanted: a first start goes on to the start guide.
fn start_guide(app: &mut App) -> Task<Msg> {
    if super::start_flow::first_run(&app.settings, &[]) {
        return super::update(app, Msg::StartUi(super::start_flow::StartMsg::FirstRun));
    }
    Task::none()
}

fn busy(app: &App) -> bool {
    matches!(app.data_import, Some(Dialog::Copying | Dialog::Removing(_)))
}

pub(super) fn update(app: &mut App, msg: ImportMsg) -> Task<Msg> {
    match msg {
        ImportMsg::Open if !busy(app) => return look(app),
        ImportMsg::Greet => {
            app.import_greets = true;
            return look(app);
        }
        ImportMsg::Looked(result) if app.data_import == Some(Dialog::Looking) => {
            let imported = native(app).is_some_and(|native| native.join("backups").exists());
            let nothing = !matches!(&result, Ok((scan, false)) if !scan.is_empty());
            if app.import_greets && (nothing || imported) {
                app.import_greets = false;
                app.data_import = None;
                return start_guide(app);
            }
            app.data_import = Some(match result {
                Ok((scan, can_undo)) => Dialog::Found {
                    ticked: bringable(&scan),
                    scan,
                    can_undo,
                },
                Err(error) => Dialog::Failed(error),
            });
        }
        ImportMsg::Tick(kind, on) => {
            if let Some(Dialog::Found { ticked, .. }) = app.data_import.as_mut() {
                ticked.retain(|k| *k != kind);
                if on {
                    ticked.push(kind);
                    ticked.sort();
                }
            }
        }
        ImportMsg::Start => {
            let (Some(native), Some(Dialog::Found { scan, ticked, .. })) =
                (native(app), app.data_import.clone())
            else {
                return Task::none();
            };
            if ticked.is_empty() {
                return Task::none();
            }
            app.import_greets = false;
            app.data_import = Some(Dialog::Copying);
            return crate::work::perform(
                async move { stage(&scan, &ticked, &native).map(Box::new) },
                |result| message(ImportMsg::Copied(result)),
            );
        }
        ImportMsg::Copied(result) if app.data_import == Some(Dialog::Copying) => match result {
            Ok(staged) => put_in_place(app, &staged),
            Err(error) => app.data_import = Some(Dialog::Failed(error)),
        },
        ImportMsg::AskUndo => {
            if let Some(list) = native(app).and_then(|native| undo_list(&native)) {
                app.data_import = Some(Dialog::AskUndo(list));
            }
        }
        ImportMsg::Undo => {
            let (Some(native), Some(Dialog::AskUndo(_))) = (native(app), app.data_import.as_ref())
            else {
                return Task::none();
            };
            // The latest changes go into the file first, so the copy kept beside the backup has them.
            if !super::prefs::save_now(app) {
                app.data_import = Some(Dialog::Failed(app.status.clone()));
                return Task::none();
            }
            let result = undo(&native);
            reload(app);
            app.data_import = Some(match result {
                Ok(undone) => Dialog::Undone(undone),
                Err(error) => Dialog::Failed(error),
            });
        }
        ImportMsg::AskRemove if !busy(app) => {
            if let Some(name) = app.old_app.clone() {
                app.data_import = Some(Dialog::AskRemove(name));
            }
        }
        ImportMsg::Remove => {
            let (name, closing) = match app.data_import.clone() {
                Some(Dialog::AskRemove(name)) => (name, false),
                Some(Dialog::AskClose(name)) => (name, true),
                _ => return Task::none(),
            };
            app.data_import = Some(Dialog::Removing(name.clone()));
            return crate::work::perform(
                async move { crate::old_app::remove(&name, closing) },
                |result| message(ImportMsg::Removed(result)),
            );
        }
        ImportMsg::Removed(result) => {
            let Some(Dialog::Removing(name)) = app.data_import.clone() else {
                return Task::none();
            };
            app.data_import = Some(match result {
                Ok(note) => {
                    app.old_app = None;
                    Dialog::Removed { name, note }
                }
                Err(why) => Dialog::NotRemoved(why),
            });
        }
        ImportMsg::Tidy => {
            return crate::work::perform(async { crate::old_app::tidy() }, |result| {
                message(ImportMsg::Tidied(result))
            })
        }
        ImportMsg::Tidied(result) => {
            match result {
                Ok(Some(Tidied::Removed { name, note })) => {
                    app.old_app = None;
                    app.status = note.unwrap_or_else(|| {
                    format!("{name} was removed. Its data is kept, and its shortcuts open this app.")
                });
                }
                // A question never covers the list of what can be brought over.
                Ok(Some(Tidied::Open(name))) if app.data_import.is_none() => {
                    app.data_import = Some(Dialog::AskClose(name));
                }
                Ok(_) => {}
                Err(why) => app.status = why,
            }
        }
        ImportMsg::KeepBoth => {
            if matches!(app.data_import, Some(Dialog::AskClose(_))) {
                app.data_import = None;
                if let Err(why) = crate::old_app::keep_both() {
                    app.status = why;
                }
            }
        }
        // A second copy must not start while one is writing the staging folder, and a removal is waited for.
        ImportMsg::Close if !busy(app) => {
            app.data_import = None;
            if std::mem::take(&mut app.import_greets) {
                return start_guide(app);
            }
        }
        ImportMsg::Open
        | ImportMsg::AskRemove
        | ImportMsg::Close
        | ImportMsg::Looked(_)
        | ImportMsg::Copied(_) => {}
    }
    Task::none()
}

/// Finishes or takes back an import that was stopped, before the settings are read.
pub fn resume_data_import(native: &Path) -> Option<String> {
    match resume(native) {
        Ok(None) => None,
        Ok(Some(Resumed::Finished(changed))) => Some(if changed.is_empty() {
            "The import from Dawsha that stopped is now finished.".into()
        } else {
            changed.join(" ")
        }),
        Ok(Some(Resumed::TakenBack(why))) => Some(why),
        Err(why) => Some(why),
    }
}
