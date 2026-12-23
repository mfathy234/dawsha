//! The Encrypt & decrypt page: its fields, random material and the request it computes.

use super::{compute, saved, ToolPage, ToolResult, ToolsMsg, ToolsState};
use crate::app::{App, Msg};
use dawsha_devtools::{algorithm, generate_key, generate_rsa_pair, CipherKind, CipherRequest};
use iced::widget::text_editor;
use iced::Task;

/// The request the fields describe now.
pub(super) fn request(tools: &ToolsState) -> CipherRequest {
    let state = tools.for_page(ToolPage::Encrypt);
    CipherRequest {
        algorithm: state.operation.clone(),
        decrypt: tools.crypto_decrypt,
        input: compute::typed(&state.left),
        hex_output: tools.crypto_hex_output,
        base64_key: tools.crypto_key_b64,
        key: tools.crypto_key.clone(),
        passphrase: tools.crypto_passphrase.clone(),
        salt: tools.crypto_salt.clone(),
        iterations: tools.crypto_iterations.clone(),
        custom_iv: tools.crypto_iv_custom,
        iv: tools.crypto_iv.clone(),
        aad: tools.crypto_aad.clone(),
        combine: tools.crypto_combine,
        public_key: tools.crypto_public_key.text(),
        private_key: tools.crypto_private_key.text(),
    }
}

fn report(app: &mut App, error: String) {
    app.tools.for_page_mut(ToolPage::Encrypt).result = ToolResult::Encrypt(Err(error.into()));
    app.tools.crypto_output = text_editor::Content::new();
}

/// The typed key rewritten from one encoding to the other, when it can be read.
fn convert_key(key: &str, to_base64: bool) -> Option<String> {
    use dawsha_devtools::{decode_key, encode_key};
    decode_key(key, !to_base64).map(|bytes| encode_key(&bytes, to_base64))
}

/// Puts the output back as the input and flips the direction.
fn swap(app: &mut App) -> Task<Msg> {
    let done = match &app.tools.for_page(ToolPage::Encrypt).result {
        ToolResult::Encrypt(Ok(done)) if !done.output.is_empty() => done.clone(),
        _ => {
            app.status = "Nothing to swap yet. Fix the message under the output first.".into();
            return Task::none();
        }
    };
    let fernet = app.tools.for_page(ToolPage::Encrypt).operation == "fernet";
    if !app.tools.crypto_decrypt && !fernet {
        if let Some(iv) = done.iv {
            app.tools.crypto_iv = iv;
            app.tools.crypto_iv_custom = true;
        }
    }
    app.tools.crypto_decrypt = !app.tools.crypto_decrypt;
    app.tools.for_page_mut(ToolPage::Encrypt).left = text_editor::Content::with_text(&done.output);
    compute::recompute(app)
}

fn pick_algorithm(app: &mut App, id: &str) {
    let chosen = algorithm(id);
    let iterations = &mut app.tools.crypto_iterations;
    if chosen.kind == CipherKind::Scrypt && iterations == "100000" {
        *iterations = "16384".into();
    } else if chosen.kind == CipherKind::Pbkdf2 && iterations == "16384" {
        *iterations = "100000".into();
    }
    app.tools.for_page_mut(ToolPage::Encrypt).operation = chosen.id.into();
    app.tools.crypto_picker_open = false;
}

/// Applies a change of algorithm.
pub(super) fn choose(app: &mut App, id: &str) -> Task<Msg> {
    saved::supersede(app);
    pick_algorithm(app, id);
    app.tools.crypto_loaded = None;
    compute::recompute(app)
}

fn set_field(app: &mut App, field: &str, value: String) {
    let tools = &mut app.tools;
    match field {
        "key" => tools.crypto_key = value,
        "passphrase" => tools.crypto_passphrase = value,
        "iv" => tools.crypto_iv = value,
        "aad" => tools.crypto_aad = value,
        "salt" => tools.crypto_salt = value,
        "iterations" => tools.crypto_iterations = value,
        "combine" => tools.crypto_combine = value == "true",
        "hex" => tools.crypto_hex_output = value == "true",
        "ivmode" => tools.crypto_iv_custom = value == "custom",
        "keyformat" => {
            let base64 = value == "base64";
            if base64 != tools.crypto_key_b64 {
                if let Some(converted) = convert_key(&tools.crypto_key, base64) {
                    tools.crypto_key = converted;
                }
                tools.crypto_key_b64 = base64;
            }
            return;
        }
        _ => return,
    }
    if matches!(field, "key" | "passphrase" | "salt" | "iterations") {
        tools.crypto_loaded = None;
    }
}

/// Applies encryption page messages and returns tasks for its workers.
pub(super) fn update(app: &mut App, message: ToolsMsg) -> Task<Msg> {
    match message {
        ToolsMsg::CryptoMode(decrypt) => {
            saved::supersede(app);
            app.tools.crypto_decrypt = decrypt;
            return compute::recompute(app);
        }
        ToolsMsg::CryptoPicker(open) => {
            app.tools.crypto_picker_open = open;
            app.tools.crypto_saved_open = false;
        }
        ToolsMsg::CryptoField("name", value) => {
            app.tools.crypto_key_name = value;
            app.tools.crypto_name_error = None;
        }
        ToolsMsg::CryptoField(field, value) => {
            saved::supersede(app);
            set_field(app, field, value);
            return compute::recompute(app);
        }
        ToolsMsg::CryptoKeyEdit(field, action) => {
            let edited = action.is_edit();
            match field {
                "public" => app.tools.crypto_public_key.perform(action),
                "private" => app.tools.crypto_private_key.perform(action),
                _ => return Task::none(),
            }
            if edited {
                saved::supersede(app);
                app.tools.crypto_loaded = None;
                return compute::recompute(app);
            }
        }
        ToolsMsg::CryptoOutput(action) if !action.is_edit() => {
            app.tools.crypto_output.perform(action);
        }
        ToolsMsg::SwapOutput => return swap(app),
        ToolsMsg::CopyOutput => {
            let text = match &app.tools.for_page(ToolPage::Encrypt).result {
                ToolResult::Encrypt(Ok(done)) => done.output.clone(),
                _ => String::new(),
            };
            if text.is_empty() {
                app.status = "Nothing to copy yet.".into();
                return Task::none();
            }
            app.status = "Copied the output".into();
            return crate::app::clips::copied(app, text);
        }
        ToolsMsg::NewSalt => match generate_key(128) {
            Ok(salt) => return update(app, ToolsMsg::CryptoField("salt", salt)),
            Err(error) => report(app, error),
        },
        ToolsMsg::GenerateKey => {
            let generation = app.tools.next_generation(ToolPage::Encrypt);
            let chosen = algorithm(&app.tools.for_page(ToolPage::Encrypt).operation);
            let bits = chosen.key_bytes_needed().max(32) * 8;
            return crate::work::perform(async move { generate_key(bits) }, move |result| {
                Msg::Tools(ToolsMsg::KeyGenerated(generation, result))
            });
        }
        ToolsMsg::KeyGenerated(generation, result) => {
            if app.tools.for_page(ToolPage::Encrypt).generation != generation {
                return Task::none();
            }
            match result {
                Ok(hex) => {
                    let fernet = app.tools.for_page(ToolPage::Encrypt).operation == "fernet";
                    let base64 = fernet || app.tools.crypto_key_b64;
                    app.tools.crypto_key = if base64 {
                        convert_key(&hex, true).unwrap_or(hex)
                    } else {
                        hex
                    };
                    app.tools.crypto_loaded = None;
                    return compute::recompute(app);
                }
                Err(error) => report(app, error),
            }
        }
        ToolsMsg::GenerateRsa => {
            let generation = app.tools.next_generation(ToolPage::Encrypt);
            return crate::work::perform(async { generate_rsa_pair() }, move |result| {
                Msg::Tools(ToolsMsg::RsaGenerated(generation, result))
            });
        }
        ToolsMsg::RsaGenerated(generation, result) => {
            if app.tools.for_page(ToolPage::Encrypt).generation != generation {
                return Task::none();
            }
            match result {
                Ok(pair) => {
                    app.tools.crypto_public_key = text_editor::Content::with_text(&pair.public_key);
                    app.tools.crypto_private_key =
                        text_editor::Content::with_text(&pair.private_key);
                    app.tools.crypto_loaded = None;
                    app.status = "Generated a 2048-bit key pair".into();
                    return compute::recompute(app);
                }
                Err(error) => report(app, error),
            }
        }
        message => return saved::update(app, message),
    }
    Task::none()
}

/// Returns whether `message` belongs to the encryption page.
pub(super) fn handles(message: &ToolsMsg) -> bool {
    matches!(
        message,
        ToolsMsg::CryptoMode(_)
            | ToolsMsg::CryptoPicker(_)
            | ToolsMsg::CryptoField(_, _)
            | ToolsMsg::CryptoKeyEdit(_, _)
            | ToolsMsg::CryptoOutput(_)
            | ToolsMsg::SwapOutput
            | ToolsMsg::CopyOutput
            | ToolsMsg::NewSalt
            | ToolsMsg::SavedMenu(_)
            | ToolsMsg::NameKey(_)
            | ToolsMsg::SaveKey
            | ToolsMsg::PickKey(_)
            | ToolsMsg::AskDeleteKey(_)
            | ToolsMsg::ConfirmDeleteKey(_)
            | ToolsMsg::RefreshKeys
            | ToolsMsg::KeysLoaded(_, _)
            | ToolsMsg::KeyActionDone(_, _)
            | ToolsMsg::GenerateKey
            | ToolsMsg::KeyGenerated(_, _)
            | ToolsMsg::GenerateRsa
            | ToolsMsg::RsaGenerated(_, _)
    )
}
