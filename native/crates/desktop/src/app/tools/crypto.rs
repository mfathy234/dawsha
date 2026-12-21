//! Encryption requests and DPAPI-backed saved keys for the Tools workspace.

use super::{ToolsMsg, ToolsState};
use crate::app::{App, Msg};
use dawsha_devtools::{
    decode_encoding, digest, encode_encoding, Encoding, HashKind, SecretStore as _,
};
use iced::widget::text_editor;
use iced::Task;

/// Handles saved-key actions through the shared Windows secret store.
pub(super) fn saved_key_action(app: &mut App, message: ToolsMsg) -> Task<Msg> {
    match message {
        ToolsMsg::SaveKey => return save_key(app),
        ToolsMsg::RefreshKeys => {
            let store = store();
            match store.list_tool_keys() {
                Ok(keys) => app.tools.crypto_saved_keys = keys,
                Err(error) => app.tools.result = error,
            }
        }
        ToolsMsg::PickKey(name) => {
            let secret_store = store();
            match secret_store.load_tool_key(&name) {
                Ok(Some((algorithm, bytes))) => {
                    app.tools.crypto_key_name = name;
                    app.tools.operation = algorithm;
                    let saved = serde_json::from_slice::<serde_json::Value>(&bytes).ok();
                    let key = saved
                        .as_ref()
                        .and_then(|value| value.get("key"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    app.tools.right = text_editor::Content::with_text(key);
                    if let Some(value) = saved {
                        app.tools.crypto_public_key = field(&value, "publicKey", "");
                        app.tools.crypto_private_key = field(&value, "privateKey", "");
                        app.tools.crypto_iv = field(&value, "iv", "");
                        app.tools.crypto_aad = field(&value, "aad", "");
                        app.tools.crypto_salt =
                            field(&value, "salt", "000102030405060708090a0b0c0d0e0f");
                        app.tools.crypto_iterations = field(&value, "iterations", "100000");
                        app.tools.crypto_combine = value
                            .get("combine")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(true);
                        app.tools.crypto_hex_output = value
                            .get("hexOutput")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                    }
                    return super::recompute(app);
                }
                Ok(None) => app.tools.result = "That saved key is no longer available.".into(),
                Err(error) => app.tools.result = error,
            }
        }
        ToolsMsg::AskDeleteKey(name) => app.tools.crypto_delete_pending = Some(name),
        ToolsMsg::ConfirmDeleteKey(confirmed) => {
            if confirmed {
                if let Some(name) = app.tools.crypto_delete_pending.take() {
                    let mut secret_store = store();
                    match secret_store
                        .delete(&name)
                        .and_then(|()| secret_store.list_tool_keys())
                    {
                        Ok(keys) => {
                            app.tools.crypto_saved_keys = keys;
                            app.tools.result = format!("Saved key {name} was deleted.");
                        }
                        Err(error) => app.tools.result = error,
                    }
                }
            } else {
                app.tools.crypto_delete_pending = None;
            }
        }
        _ => {}
    }
    Task::none()
}

fn save_key(app: &mut App) -> Task<Msg> {
    let name = app.tools.crypto_key_name.trim().to_owned();
    if name.is_empty() {
        app.tools.result = "Give the key a name.".into();
        return Task::none();
    }
    if name.chars().count() > 44 {
        app.tools.result = "Use 44 characters or fewer.".into();
        return Task::none();
    }
    if app.tools.crypto_saved_keys.len() >= 200 {
        app.tools.result = "Delete a saved key before adding another.".into();
        return Task::none();
    }
    if app
        .tools
        .crypto_saved_keys
        .iter()
        .any(|(saved, _)| saved.eq_ignore_ascii_case(&name))
    {
        app.tools.result = "Use a unique name.".into();
        return Task::none();
    }
    let data = serde_json::json!({
        "key": app.tools.right.text(), "passphrase": app.tools.right.text(),
        "publicKey": app.tools.crypto_public_key, "privateKey": app.tools.crypto_private_key,
        "iv": app.tools.crypto_iv, "aad": app.tools.crypto_aad, "salt": app.tools.crypto_salt,
        "iterations": app.tools.crypto_iterations, "combine": app.tools.crypto_combine,
        "hexOutput": app.tools.crypto_hex_output
    });
    let bytes = match serde_json::to_vec(&data) {
        Ok(bytes) => bytes,
        Err(_) => {
            app.tools.result = "The key could not be prepared for secure storage.".into();
            return Task::none();
        }
    };
    let mut secret_store = store();
    match secret_store
        .save(&name, &app.tools.operation, &bytes)
        .and_then(|()| secret_store.list_tool_keys())
    {
        Ok(keys) => {
            app.tools.crypto_saved_keys = keys;
            app.tools.result = "The key was saved securely on this computer.".into();
        }
        Err(error) => app.tools.result = error,
    }
    Task::none()
}

fn store() -> crate::secrets::WindowsSecretStore {
    crate::secrets::WindowsSecretStore::new(dawsha_supervisor::paths::data_dir().join("secrets"))
}

fn field(value: &serde_json::Value, name: &str, fallback: &str) -> String {
    value
        .get(name)
        .and_then(serde_json::Value::as_str)
        .unwrap_or(fallback)
        .into()
}

/// Runs one local encryption, digest, or encoding request for the Tools page.
pub(super) fn crypto_tools(state: &ToolsState, input: &str, key: &str) -> Result<String, String> {
    let operation = &state.operation;
    let decrypt = state.crypto_decrypt;
    if input.is_empty() {
        return Ok("Enter text to process.".into());
    }
    match operation.as_str() {
        "aes-256-gcm" | "aes-192-gcm" | "aes-128-gcm" | "aes-256-cbc" | "aes-256-ctr"
        | "chacha20-poly1305" | "pbkdf2-gcm" | "scrypt-gcm" | "fernet" => {
            let mut request = dawsha_devtools::CryptoRequest::new(operation, input);
            request.decrypt = decrypt;
            request.iv_mode = !state.crypto_iv.trim().is_empty();
            request.iv = state.crypto_iv.clone();
            request.aad = state.crypto_aad.clone();
            request.salt = state.crypto_salt.clone();
            if operation == "scrypt-gcm" {
                request.cost = state.crypto_iterations.parse().unwrap_or(0);
            } else if operation == "pbkdf2-gcm" {
                request.iterations = state.crypto_iterations.parse().unwrap_or(0);
            }
            request.combine = state.crypto_combine;
            request.hex_output = state.crypto_hex_output;
            if operation == "pbkdf2-gcm" || operation == "scrypt-gcm" {
                request.passphrase = key.into();
            } else {
                request.key = key.into();
            }
            request.public_key = state.crypto_public_key.clone();
            request.private_key = state.crypto_private_key.clone();
            dawsha_devtools::encrypt(&request).map(|result| {
                result.iv.map_or(result.output.clone(), |iv| {
                    format!("{}\nIV {iv}", result.output)
                })
            })
        }
        "rsa-oaep" => {
            let mut request = dawsha_devtools::CryptoRequest::new("rsa-oaep", input);
            request.decrypt = decrypt;
            request.hex_output = state.crypto_hex_output;
            request.public_key = state.crypto_public_key.clone();
            request.private_key = state.crypto_private_key.clone();
            dawsha_devtools::encrypt(&request).map(|result| result.output)
        }
        "sha1" => digest(HashKind::Sha1, input, None),
        "sha256" => digest(HashKind::Sha256, input, None),
        "sha512" => digest(HashKind::Sha512, input, None),
        "md5" => digest(HashKind::Md5, input, None),
        "hmac256" => digest(HashKind::HmacSha256, input, Some(key)),
        "hmac512" => digest(HashKind::HmacSha512, input, Some(key)),
        "decode64" => decode_encoding(Encoding::Base64, input),
        "decode_url" => decode_encoding(Encoding::Url, input),
        "decode_hex" => decode_encoding(Encoding::Hex, input),
        "decode64url" => decode_encoding(Encoding::Base64Url, input),
        "url" => encode_encoding(Encoding::Url, input),
        "hex" => encode_encoding(Encoding::Hex, input),
        "base64url" => encode_encoding(Encoding::Base64Url, input),
        _ => encode_encoding(Encoding::Base64, input),
    }
}
