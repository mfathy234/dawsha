//! State and local computation for the Tools workspace.

use crate::app::{App, Msg};
use dawsha_devtools::{
    decode_encoding, decode_jwt, describe_cron, digest, encode_encoding, evaluate_regex,
    generate_key, generate_rsa_pair, parse_timestamp, text_diff, DiffOptions, Encoding, HashKind,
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
            app.tools.result = compute(&app.tools);
        }
        ToolsMsg::Operation(operation) => {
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
                    return Task::batch([recompute(app), iced::clipboard::write(key)]);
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
                    return iced::clipboard::write(app.tools.result.clone());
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
                pretty(&jwt.header),
                pretty(&jwt.payload),
                jwt.signature
            )
        }),
        ToolPage::Json => json_tools(&left, &right, &state.operation),
        ToolPage::Encrypt => crypto_tools(&left, &right, &state.operation, state.crypto_decrypt),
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
        ToolPage::Converter => converter_tools(&left, &state.operation),
    };
    result.unwrap_or_else(|error| error)
}

fn json_tools(left: &str, right: &str, operation: &str) -> Result<String, String> {
    if left.trim().is_empty() {
        return Ok("Paste JSON to format or compare.".into());
    }
    let value: serde_json::Value =
        serde_json::from_str(left).map_err(|error| format!("Invalid JSON: {error}"))?;
    match operation {
        "minify" => serde_json::to_string(&value).map_err(|error| error.to_string()),
        "compare" => {
            let other: serde_json::Value = serde_json::from_str(right)
                .map_err(|error| format!("Modified JSON is invalid: {error}"))?;
            Ok(if value == other {
                "The two documents are the same."
            } else {
                "The JSON values differ."
            }
            .into())
        }
        _ => serde_json::to_string_pretty(&value).map_err(|error| error.to_string()),
    }
}

fn crypto_tools(input: &str, key: &str, operation: &str, decrypt: bool) -> Result<String, String> {
    if input.is_empty() {
        return Ok("Enter text to process.".into());
    }
    match operation {
        "aes-256-gcm" | "aes-128-gcm" | "chacha20-poly1305" | "pbkdf2-gcm" => {
            let mut request = dawsha_devtools::CryptoRequest::new(operation, input);
            request.decrypt = decrypt;
            if operation == "pbkdf2-gcm" {
                request.passphrase = key.into();
            } else {
                request.key = key.into();
            }
            dawsha_devtools::encrypt(&request).map(|result| result.output)
        }
        "rsa-oaep" => Err("RSA requires public and private key inputs.".into()),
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

fn converter_tools(input: &str, operation: &str) -> Result<String, String> {
    match operation {
        "timestamp" => parse_timestamp(input, chrono::Utc::now().timestamp_millis()).map(|time| format!(
            "ISO 8601  {}\nUTC        {}\nLocal      {}\nRelative   {}\nUnix sec   {}\nUnix ms    {}",
            time.iso, time.utc, time.local, time.relative, time.seconds, time.ms
        )),
        "cron" => describe_cron(input, chrono::Utc::now().timestamp_millis(), 5).map(|cron| {
            format!("{}\nUpcoming UTC runs\n{}", cron.description, cron.runs_ms.iter().map(|ms| ms.to_string()).collect::<Vec<_>>().join("\n"))
        }),
        _ => crypto_tools(input, "", operation, false),
    }
}

fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "Could not format JSON.".into())
}
