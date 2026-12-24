//! Saved keys of the Encrypt & decrypt page, kept in the Windows secret store.

use super::{compute, KeyActionOutcome, ToolPage, ToolResult, ToolsMsg};
use crate::app::{App, Msg};
use dawsha_devtools::{algorithm, CipherKind, SecretStore as _};
use iced::widget::text_editor;
use iced::Task;

const MAX_KEYS: usize = 200;
const MAX_NAME: usize = 44;

fn store() -> crate::secrets::WindowsSecretStore {
    crate::secrets::WindowsSecretStore::new(dawsha_supervisor::paths::data_dir().join("secrets"))
}

/// Makes every answer still on its way obsolete.
pub(super) fn supersede(app: &mut App) {
    app.tools.crypto_keys_generation = app.tools.crypto_keys_generation.wrapping_add(1);
}

/// Loads saved tool keys on a worker and ignores obsolete listing answers.
pub(super) fn refresh_keys(app: &mut App) -> Task<Msg> {
    supersede(app);
    let generation = app.tools.crypto_keys_generation;
    crate::work::perform(async { store().list_tool_keys() }, move |result| {
        Msg::Tools(ToolsMsg::KeysLoaded(generation, result))
    })
}

fn start<F>(app: &mut App, action: F) -> Task<Msg>
where
    F: std::future::Future<Output = Result<KeyActionOutcome, String>> + Send + 'static,
{
    supersede(app);
    let generation = app.tools.crypto_keys_generation;
    crate::work::perform(action, move |result| {
        Msg::Tools(ToolsMsg::KeyActionDone(generation, result))
    })
}

fn report(app: &mut App, error: String) {
    app.tools.for_page_mut(ToolPage::Encrypt).result = ToolResult::Encrypt(Err(error.into()));
    app.tools.crypto_output = text_editor::Content::new();
}

/// Whether the fields hold something this algorithm can use again.
fn key_problem(app: &App) -> Option<String> {
    let tools = &app.tools;
    let chosen = algorithm(&tools.for_page(ToolPage::Encrypt).operation);
    if chosen.kind.passphrase() {
        return tools
            .crypto_passphrase
            .is_empty()
            .then(|| "Enter a passphrase.".into());
    }
    if chosen.kind == CipherKind::Rsa {
        let empty = tools.crypto_public_key.text().trim().is_empty()
            && tools.crypto_private_key.text().trim().is_empty();
        return empty.then(|| "Paste or generate a key pair.".into());
    }
    let info =
        dawsha_devtools::key_info(chosen, false, &tools.crypto_key, tools.crypto_key_b64, "");
    if tools.crypto_key.trim().is_empty() {
        return Some("Enter a key, or choose Generate key.".into());
    }
    info.error
}

fn name_problem(app: &App, name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("Give the key a name.")
    } else if name.chars().count() > MAX_NAME {
        Some("Use 44 characters or fewer.")
    } else if app
        .tools
        .crypto_saved_keys
        .iter()
        .any(|(saved, _)| saved.eq_ignore_ascii_case(name))
    {
        Some("Use a unique name.")
    } else {
        None
    }
}

/// Opens or closes the dialog that asks for the new key's name.
fn name_key(app: &mut App, open: bool) {
    app.tools.crypto_saved_open = false;
    if !open {
        app.tools.crypto_naming = false;
        return;
    }
    let problem = if app.tools.crypto_saved_keys.len() >= MAX_KEYS {
        Some("Delete a saved key before adding another.".into())
    } else {
        key_problem(app)
    };
    match problem {
        Some(problem) => app.status = problem,
        None => {
            app.tools.crypto_key_name.clear();
            app.tools.crypto_name_error = None;
            app.tools.crypto_naming = true;
        }
    }
}

fn save_key(app: &mut App) -> Task<Msg> {
    let name = app.tools.crypto_key_name.trim().to_owned();
    if let Some(problem) = name_problem(app, &name) {
        app.tools.crypto_name_error = Some(problem.into());
        return Task::none();
    }
    let tools = &app.tools;
    let data = serde_json::json!({
        "keyFormat": if tools.crypto_key_b64 { "base64" } else { "hex" },
        "key": tools.crypto_key,
        "passphrase": tools.crypto_passphrase,
        "salt": tools.crypto_salt,
        "iterations": tools.crypto_iterations,
        "publicKey": tools.crypto_public_key.text(),
        "privateKey": tools.crypto_private_key.text(),
    });
    let Ok(bytes) = serde_json::to_vec(&data) else {
        report(
            app,
            "The key could not be prepared for secure storage.".into(),
        );
        return Task::none();
    };
    let operation = tools.for_page(ToolPage::Encrypt).operation.clone();
    app.tools.crypto_naming = false;
    start(app, async move {
        let mut secrets = store();
        let held = secrets.list_tool_keys()?;
        if held
            .iter()
            .any(|(saved, _)| saved.eq_ignore_ascii_case(&name))
        {
            return Err("Use a unique name.".into());
        }
        if held.len() >= MAX_KEYS {
            return Err("Delete a saved key before adding another.".into());
        }
        secrets.save(&name, &operation, &bytes)?;
        secrets.list_tool_keys().map(KeyActionOutcome::Saved)
    })
}

fn load(app: &mut App, name: String) -> Task<Msg> {
    app.tools.crypto_saved_open = false;
    start(app, async move {
        let unreadable =
            || format!("Couldn't open {name}. It can only be read on the computer that saved it.");
        let (algorithm, bytes) = store()
            .load_tool_key(&name)
            .map_err(|_| unreadable())?
            .ok_or_else(unreadable)?;
        let value = serde_json::from_slice(&bytes).map_err(|_| unreadable())?;
        Ok(KeyActionOutcome::Loaded {
            name,
            algorithm,
            value,
        })
    })
}

fn delete(app: &mut App, name: String) -> Task<Msg> {
    start(app, async move {
        let mut secrets = store();
        secrets.delete(&name)?;
        let keys = secrets.list_tool_keys()?;
        Ok(KeyActionOutcome::Deleted { name, keys })
    })
}

fn field(value: &serde_json::Value, name: &str) -> String {
    value
        .get(name)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .into()
}

/// Puts a saved key into the fields.
fn fill(app: &mut App, value: &serde_json::Value) {
    let tools = &mut app.tools;
    tools.crypto_key_b64 = field(value, "keyFormat") == "base64";
    tools.crypto_key = field(value, "key");
    tools.crypto_passphrase = field(value, "passphrase");
    for (slot, name) in [
        (&mut tools.crypto_salt, "salt"),
        (&mut tools.crypto_iterations, "iterations"),
    ] {
        let saved = field(value, name);
        if !saved.is_empty() {
            *slot = saved;
        }
    }
    tools.crypto_public_key = text_editor::Content::with_text(&field(value, "publicKey"));
    tools.crypto_private_key = text_editor::Content::with_text(&field(value, "privateKey"));
}

fn done(app: &mut App, result: Result<KeyActionOutcome, String>) -> Task<Msg> {
    match result {
        Ok(KeyActionOutcome::Saved(keys)) => {
            let name = app.tools.crypto_key_name.trim().to_owned();
            app.status = format!("Saved {name}");
            app.tools.crypto_saved_keys = keys;
            app.tools.crypto_loaded = Some(name);
        }
        Ok(KeyActionOutcome::Loaded {
            name,
            algorithm: id,
            value,
        }) => {
            app.status = format!("Loaded {name}");
            app.tools.for_page_mut(ToolPage::Encrypt).operation = algorithm(&id).id.into();
            fill(app, &value);
            app.tools.crypto_loaded = Some(name);
            return compute::recompute(app);
        }
        Ok(KeyActionOutcome::Deleted { name, keys }) => {
            app.status = format!("Deleted {name}");
            app.tools.crypto_saved_keys = keys;
            if app.tools.crypto_loaded.as_deref() == Some(name.as_str()) {
                app.tools.crypto_loaded = None;
            }
        }
        Err(error) => report(app, error),
    }
    Task::none()
}

/// Applies a saved-key message.
pub(super) fn update(app: &mut App, message: ToolsMsg) -> Task<Msg> {
    match message {
        ToolsMsg::SavedMenu(open) => {
            app.tools.crypto_saved_open = open;
            app.tools.crypto_picker_open = false;
        }
        ToolsMsg::NameKey(open) => name_key(app, open),
        ToolsMsg::SaveKey => return save_key(app),
        ToolsMsg::PickKey(name) => return load(app, name),
        ToolsMsg::AskDeleteKey(name) => {
            app.tools.crypto_saved_open = false;
            app.tools.crypto_delete_pending = Some(name);
        }
        ToolsMsg::ConfirmDeleteKey(confirmed) => {
            let pending = app.tools.crypto_delete_pending.take();
            if let (true, Some(name)) = (confirmed, pending) {
                return delete(app, name);
            }
        }
        ToolsMsg::RefreshKeys => return refresh_keys(app),
        ToolsMsg::KeysLoaded(generation, result) => {
            if generation == app.tools.crypto_keys_generation {
                match result {
                    Ok(keys) => app.tools.crypto_saved_keys = keys,
                    Err(error) => report(app, error),
                }
            }
        }
        ToolsMsg::KeyActionDone(generation, result)
            if generation == app.tools.crypto_keys_generation =>
        {
            return done(app, result);
        }
        _ => {}
    }
    Task::none()
}
