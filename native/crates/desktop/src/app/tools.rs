//! State and local computation for the Tools workspace.

mod crypto;
mod format;

use crate::app::{App, Msg};
use dawsha_devtools::{
    decode_jwt, evaluate_regex, generate_key, generate_rsa_pair, text_diff, DiffOptions,
};
use iced::widget::text_editor;
use iced::Task;

/// The page shown in the Tools workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolPage {
    /// JWT decoder.
    #[default]
    Jwt,
    /// JSON formatter and comparison.
    Json,
    /// Text encodings, hashes and key generation.
    Encrypt,
    /// Pattern matching and capture groups.
    Regex,
    /// Side by side text comparison.
    Diff,
    /// Encodings, timestamps and cron schedules.
    Converter,
}

/// State retained while the user moves between developer tools.
#[derive(Debug, Clone)]
pub struct ToolsState {
    /// Selected tool page.
    pub page: ToolPage,
    /// Primary editable input.
    pub left: text_editor::Content,
    /// Secondary editable input, used by compare tools and keyed hashes.
    pub right: text_editor::Content,
    /// Last rendered result or readable validation error.
    pub result: String,
    /// Selected operation within the current page.
    pub operation: String,
    /// Byte ranges of regex matches in the test text, used by the highlighted preview.
    pub regex_ranges: Vec<(usize, usize)>,
    /// Side-by-side line comparison for the Text diff page.
    pub diff_rows: Vec<dawsha_editor::SideRow>,
    /// Selected JavaScript-style regex flags.
    pub regex_flags: String,
    /// Regex replacement preview text.
    pub regex_replacement: String,
    /// Whether the crypto page is in decrypt mode.
    pub crypto_decrypt: bool,
    /// Custom hexadecimal IV for AES modes.
    pub crypto_iv: String,
    /// Additional authenticated data for GCM modes.
    pub crypto_aad: String,
    /// Hex salt used for passphrase derivation.
    pub crypto_salt: String,
    /// PBKDF2 iteration count or scrypt cost.
    pub crypto_iterations: String,
    /// Whether ciphertext includes its IV prefix.
    pub crypto_combine: bool,
    /// Whether ciphertext is displayed as hexadecimal.
    pub crypto_hex_output: bool,
    /// Name for saving or selecting a key.
    pub crypto_key_name: String,
    /// Saved tool keys available from the local DPAPI store.
    pub crypto_saved_keys: Vec<(String, String)>,
    /// Key awaiting explicit deletion confirmation.
    pub crypto_delete_pending: Option<String>,
    /// RSA public PEM value.
    pub crypto_public_key: String,
    /// RSA private PEM value.
    pub crypto_private_key: String,
    generation: u64,
}

impl Default for ToolsState {
    fn default() -> Self {
        Self {
            page: ToolPage::Jwt,
            left: text_editor::Content::new(),
            right: text_editor::Content::new(),
            result: "Paste a token to decode it.".into(),
            operation: "base64".into(),
            regex_ranges: Vec::new(),
            diff_rows: Vec::new(),
            regex_flags: "g".into(),
            regex_replacement: String::new(),
            crypto_decrypt: false,
            crypto_iv: String::new(),
            crypto_aad: String::new(),
            crypto_salt: "000102030405060708090a0b0c0d0e0f".into(),
            crypto_iterations: "100000".into(),
            crypto_combine: true,
            crypto_hex_output: false,
            crypto_key_name: String::new(),
            crypto_saved_keys: Vec::new(),
            crypto_delete_pending: None,
            crypto_public_key: String::new(),
            crypto_private_key: String::new(),
            generation: 0,
        }
    }
}

/// User actions accepted by the Tools workspace.
#[derive(Debug, Clone)]
pub enum ToolsMsg {
    /// Switch to one of the six tool pages.
    Select(ToolPage),
    /// Change the selected local operation.
    Operation(String),
    /// Toggle one supported regex flag.
    RegexFlag(char),
    /// Load a built-in regex preset.
    RegexPreset(String),
    /// Edit the regex replacement preview.
    RegexReplacement(String),
    /// Switch the crypto page between encrypt and decrypt.
    CryptoMode(bool),
    /// Edit a crypto control value.
    CryptoField(&'static str, String),
    /// Save the current key to the Windows secret store.
    SaveKey,
    /// Refresh saved keys from the Windows secret store.
    RefreshKeys,
    /// Load a saved key into the current editor.
    PickKey(String),
    /// Ask before deleting a saved key.
    AskDeleteKey(String),
    /// Confirm or cancel a pending saved-key deletion.
    ConfirmDeleteKey(bool),
    /// Edit the primary text input.
    Left(text_editor::Action),
    /// Edit the secondary text input.
    Right(text_editor::Action),
    /// Generate random key material.
    GenerateKey,
    /// Generate an RSA pair and copy the pair to the clipboard.
    GenerateRsa,
    /// A background computation completed.
    Computed(
        u64,
        String,
        Vec<(usize, usize)>,
        Vec<dawsha_editor::SideRow>,
    ),
}

/// Applies a Tools action and starts a fresh local computation when needed.
pub fn update(app: &mut App, message: ToolsMsg) -> Task<Msg> {
    match message {
        ToolsMsg::Select(page) => {
            app.tools.page = page;
            if page == ToolPage::Encrypt {
                let store = crate::secrets::WindowsSecretStore::new(
                    dawsha_supervisor::paths::data_dir().join("secrets"),
                );
                if let Ok(keys) = store.list_tool_keys() {
                    app.tools.crypto_saved_keys = keys;
                }
            }
            app.tools.result = compute(&app.tools);
        }
        ToolsMsg::Operation(operation) => {
            if operation == "scrypt-gcm" && app.tools.crypto_iterations == "100000" {
                app.tools.crypto_iterations = "16384".into();
            } else if operation == "pbkdf2-gcm" && app.tools.crypto_iterations == "16384" {
                app.tools.crypto_iterations = "100000".into();
            }
            app.tools.operation = operation;
            app.tools.result = compute(&app.tools);
        }
        ToolsMsg::RegexFlag(flag) => {
            if app.tools.regex_flags.contains(flag) {
                app.tools.regex_flags.retain(|current| current != flag);
            } else if "gimsu".contains(flag) {
                app.tools.regex_flags.push(flag);
            }
            app.tools.result = compute(&app.tools);
            return recompute(app);
        }
        ToolsMsg::RegexPreset(id) => {
            if let Some(preset) = dawsha_devtools::regex_presets()
                .iter()
                .find(|preset| preset.id == id)
            {
                app.tools.left = text_editor::Content::with_text(preset.pattern);
                app.tools.right = text_editor::Content::with_text(preset.sample);
                app.tools.regex_flags = preset.flags.into();
            }
            return recompute(app);
        }
        ToolsMsg::RegexReplacement(value) => {
            app.tools.regex_replacement = value;
            return recompute(app);
        }
        ToolsMsg::CryptoMode(decrypt) => {
            app.tools.crypto_decrypt = decrypt;
            return recompute(app);
        }
        ToolsMsg::CryptoField(field, value) => {
            match field {
                "iv" => app.tools.crypto_iv = value,
                "aad" => app.tools.crypto_aad = value,
                "salt" => app.tools.crypto_salt = value,
                "iterations" => app.tools.crypto_iterations = value,
                "name" => app.tools.crypto_key_name = value,
                "public" => app.tools.crypto_public_key = value,
                "private" => app.tools.crypto_private_key = value,
                "combine" => app.tools.crypto_combine = value == "true",
                "hex" => app.tools.crypto_hex_output = value == "true",
                _ => {}
            }
            return recompute(app);
        }
        message @ (ToolsMsg::SaveKey
        | ToolsMsg::RefreshKeys
        | ToolsMsg::PickKey(_)
        | ToolsMsg::AskDeleteKey(_)
        | ToolsMsg::ConfirmDeleteKey(_)) => return crypto::saved_key_action(app, message),
        ToolsMsg::Left(action) => {
            app.tools.left.perform(action);
            return recompute(app);
        }
        ToolsMsg::Right(action) => {
            app.tools.right.perform(action);
            return recompute(app);
        }
        ToolsMsg::GenerateKey => {
            match generate_key(256) {
                Ok(key) => {
                    app.tools.right = text_editor::Content::with_text(&key);
                    return Task::batch([recompute(app), super::clips::copied(app, key)]);
                }
                Err(error) => app.tools.result = error,
            }
            return recompute(app);
        }
        ToolsMsg::GenerateRsa => {
            return Task::perform(async { generate_rsa_pair() }, |result| {
                let text = result.map_or_else(
                    |error| error,
                    |pair| {
                        format!(
                            "Public key\n{}\nPrivate key\n{}",
                            pair.public_key, pair.private_key
                        )
                    },
                );
                Msg::Tools(ToolsMsg::Computed(0, text, Vec::new(), Vec::new()))
            });
        }
        ToolsMsg::Computed(generation, result, ranges, diff_rows) => {
            if generation == app.tools.generation || generation == 0 {
                app.tools.result = result;
                app.tools.regex_ranges = ranges;
                app.tools.diff_rows = diff_rows;
                if generation == 0 {
                    let result = app.tools.result.clone();
                    return super::clips::copied(app, result);
                }
            }
        }
    }
    Task::none()
}

fn recompute(app: &mut App) -> Task<Msg> {
    app.tools.generation = app.tools.generation.wrapping_add(1);
    let generation = app.tools.generation;
    let state = app.tools.clone();
    Task::perform(
        async move {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            let result = compute(&state);
            let ranges = if state.page == ToolPage::Regex {
                evaluate_regex(
                    &state.left.text(),
                    &state.regex_flags,
                    &state.right.text(),
                    None,
                )
                .map(|evaluation| {
                    evaluation
                        .matches
                        .into_iter()
                        .map(|item| (item.start, item.end))
                        .collect()
                })
                .unwrap_or_default()
            } else {
                Vec::new()
            };
            let diff_rows = if state.page == ToolPage::Diff {
                dawsha_editor::side_by_side(&state.left.text(), &state.right.text())
            } else {
                Vec::new()
            };
            (result, ranges, diff_rows)
        },
        move |(result, ranges, diff_rows)| {
            Msg::Tools(ToolsMsg::Computed(generation, result, ranges, diff_rows))
        },
    )
}

fn compute(state: &ToolsState) -> String {
    let left = state.left.text();
    let right = state.right.text();
    let result = match state.page {
        ToolPage::Jwt => decode_jwt(&left, chrono::Utc::now().timestamp_millis()).map(|jwt| {
            format!(
                "Header\n{}\n\nPayload\n{}\n\nSignature\n{}",
                format::pretty(&jwt.header),
                format::pretty(&jwt.payload),
                jwt.signature
            )
        }),
        ToolPage::Json => format::json_tools(&left, &right, &state.operation),
        ToolPage::Encrypt => crypto::crypto_tools(state, &left, &right),
        ToolPage::Regex => evaluate_regex(
            &left,
            &state.regex_flags,
            &right,
            (!state.regex_replacement.is_empty()).then_some(state.regex_replacement.as_str()),
        )
        .map(|found| {
            let details = found
                .matches
                .iter()
                .map(|item| {
                    format!(
                        "{}–{}  {:?}\n  groups: {:?}",
                        item.start, item.end, item.matched, item.groups
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!(
                "{} match(es){}\n{}{}",
                found.matches.len(),
                if found.truncated { "+" } else { "" },
                details,
                found.replaced.map_or_else(String::new, |replaced| format!(
                    "\n\nReplace preview\n{replaced}"
                ))
            )
        }),
        ToolPage::Diff => {
            if left.is_empty() && right.is_empty() {
                return "Paste text on both sides to compare it.".into();
            }
            let diff = text_diff(&left, &right, DiffOptions::default());
            Ok(format!(
                "+{} added, -{} removed, {} unchanged\n\n{}",
                diff.added,
                diff.removed,
                diff.unchanged,
                diff.lines
                    .iter()
                    .map(|line| {
                        let (mark, number) = match line.kind {
                            dawsha_devtools::DiffType::Same => (" ", line.left_number),
                            dawsha_devtools::DiffType::Delete => ("-", line.left_number),
                            dawsha_devtools::DiffType::Add => ("+", line.right_number),
                        };
                        format!(
                            "{mark} {:>4} {}",
                            number.map_or(String::new(), |n| n.to_string()),
                            line.line
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            ))
        }
        ToolPage::Converter => format::converter_tools(state, &left, &state.operation),
    };
    result.unwrap_or_else(|error| error)
}
