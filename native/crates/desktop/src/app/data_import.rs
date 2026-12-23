//! Runs the import from the released app: look, copy, then put in place on the window's own thread so no
//! settings save can come in between.

use super::{App, Msg};
use crate::data_import::{bringable, stamp, Codec, Dialog, ImportMsg};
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
    app.settings = settings;
    if let Some(warning) = warnings.first() {
        app.status = warning.clone();
    }
    crate::settings_more::share_agy_path(&app.settings.more.agy_path);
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

pub(super) fn update(app: &mut App, msg: ImportMsg) -> Task<Msg> {
    match msg {
        ImportMsg::Open => return look(app),
        ImportMsg::Looked(result) if app.data_import == Some(Dialog::Looking) => {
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
        // A second copy must not start while one is writing the staging folder.
        ImportMsg::Close if app.data_import != Some(Dialog::Copying) => app.data_import = None,
        ImportMsg::Close | ImportMsg::Looked(_) | ImportMsg::Copied(_) => {}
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
