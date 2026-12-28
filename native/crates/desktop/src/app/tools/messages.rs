//! User actions and completion messages for the Tools workspace.

use super::{KeyActionOutcome, ToolPage, ToolResult};
use iced::widget::text_editor;

/// User actions accepted by the Tools workspace.
#[derive(Clone)]
pub enum ToolsMsg {
    /// The Clean up tab.
    Cleanup(super::cleanup::CleanupMsg),
    /// Switch to one of the tool pages.
    Select(ToolPage),
    /// Edit the in-memory JWT verification key.
    JwtKeyEdit(text_editor::Action),
    /// Verify the current JWT signature on a worker.
    VerifyJwt,
    /// Fill the token from the selected HTTP request.
    JwtFromRequest,
    /// Fill the token from the latest HTTP response.
    JwtFromResponse,
    /// A token-fill request completed for the active JWT input generation.
    JwtTokenLoaded(u64, Result<String, String>),
    /// Clear the token and verification key.
    JwtClear,
    /// A JWT signature verification result.
    JwtVerified(u64, Result<bool, String>),
    /// Change the selected local operation.
    Operation(String),
    /// Format or minify both JSON editors on a worker.
    JsonRewrite(bool),
    /// Load the latest HTTP response into JSON Original.
    JsonLastResponse,
    /// Both JSON rewrite results, scoped to the request generation.
    JsonRewritten(u64, Result<String, String>, Result<String, String>),
    /// Toggle one supported regex flag.
    RegexFlag(char),
    /// Edit the single-line regex pattern.
    RegexPattern(String),
    /// Load a built-in regex preset.
    RegexPreset(String),
    /// Clear regex pattern, sample text, and replacement.
    RegexClear,
    /// Swap the two text diff inputs.
    DiffSwap,
    /// Clear both text diff inputs.
    DiffClear,
    /// Copy the current unified text diff.
    DiffCopy,
    /// Set the text diff whitespace option.
    DiffIgnoreWhitespace(bool),
    /// Set the text diff case option.
    DiffIgnoreCase(bool),
    /// Edit one converter's timestamp input.
    ConverterTimestamp(String),
    /// Edit one converter's cron expression.
    ConverterCron(String),
    /// Edit the converter encoding input.
    ConverterEncoding(text_editor::Action),
    /// Change the selected encoding format.
    ConverterMode(dawsha_devtools::Encoding),
    /// Switch between encoding and decoding.
    ConverterDirection(bool),
    /// Fill the timestamp field with the current time.
    ConverterNow,
    /// Reuse the current encoding result as the next input.
    ConverterUseResult,
    /// Copy the current encoding result.
    ConverterCopyResult,
    /// Edit the regex replacement preview.
    RegexReplacement(String),
    /// Switch the crypto page between encrypt and decrypt.
    CryptoMode(bool),
    /// Open or close the grouped algorithm menu.
    CryptoPicker(bool),
    /// Edit a crypto control value.
    CryptoField(&'static str, String),
    /// Edit a multiline RSA PEM key without placing it in the message debug output.
    CryptoKeyEdit(&'static str, text_editor::Action),
    /// Save the current key to the Windows secret store.
    SaveKey,
    /// Refresh saved keys from the Windows secret store.
    RefreshKeys,
    /// Saved-key listing completed for a request number.
    KeysLoaded(u64, Result<Vec<(String, String)>, String>),
    /// Saved-key operation completed for its request number.
    KeyActionDone(u64, Result<KeyActionOutcome, String>),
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
    /// Generate a new random salt.
    NewSalt,
    /// Select or scroll in the read-only output box.
    CryptoOutput(text_editor::Action),
    /// Copy the encryption result after an explicit request.
    CopyOutput,
    /// Put the result back as the input and flip the direction.
    SwapOutput,
    /// Open or close the saved-keys menu.
    SavedMenu(bool),
    /// Open or close the dialog that names a key to save.
    NameKey(bool),
    /// Select or scroll in the converter's read-only result box.
    ConverterOutput(text_editor::Action),
    /// Copy one converted value after an explicit request.
    CopyValue(&'static str, String),
    /// Generated random key material returned from a worker.
    KeyGenerated(u64, Result<String, String>),
    /// Generate an RSA public and private key pair.
    GenerateRsa,
    /// Generated RSA key pair returned from a worker.
    RsaGenerated(u64, Result<dawsha_devtools::RsaKeyPair, String>),
    /// A background computation completed.
    Computed(
        ToolPage,
        u64,
        Box<ToolResult>,
        Vec<(usize, usize)>,
        Vec<dawsha_editor::SideRow>,
    ),
    /// Copy the current regex pattern and flags to the clipboard after an explicit request.
    RegexCopyPattern,
}

impl std::fmt::Debug for ToolsMsg {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Cleanup(_) => "Cleanup",
            Self::Select(_) => "Select",
            Self::JwtKeyEdit(_) => "JwtKeyEdit",
            Self::VerifyJwt => "VerifyJwt",
            Self::JwtFromRequest => "JwtFromRequest",
            Self::JwtFromResponse => "JwtFromResponse",
            Self::JwtTokenLoaded(_, _) => "JwtTokenLoaded",
            Self::JwtClear => "JwtClear",
            Self::JwtVerified(_, _) => "JwtVerified",
            Self::Operation(_) => "Operation",
            Self::JsonRewrite(_) => "JsonRewrite",
            Self::JsonLastResponse => "JsonLastResponse",
            Self::JsonRewritten(_, _, _) => "JsonRewritten",
            Self::RegexFlag(_) => "RegexFlag",
            Self::RegexPattern(_) => "RegexPattern",
            Self::RegexPreset(_) => "RegexPreset",
            Self::RegexClear => "RegexClear",
            Self::DiffSwap => "DiffSwap",
            Self::DiffClear => "DiffClear",
            Self::DiffCopy => "DiffCopy",
            Self::DiffIgnoreWhitespace(_) => "DiffIgnoreWhitespace",
            Self::DiffIgnoreCase(_) => "DiffIgnoreCase",
            Self::ConverterTimestamp(_) => "ConverterTimestamp",
            Self::ConverterCron(_) => "ConverterCron",
            Self::ConverterEncoding(_) => "ConverterEncoding",
            Self::ConverterMode(_) => "ConverterMode",
            Self::ConverterDirection(_) => "ConverterDirection",
            Self::ConverterNow => "ConverterNow",
            Self::ConverterUseResult => "ConverterUseResult",
            Self::ConverterCopyResult => "ConverterCopyResult",
            Self::RegexReplacement(_) => "RegexReplacement",
            Self::CryptoMode(_) => "CryptoMode",
            Self::CryptoPicker(_) => "CryptoPicker",
            Self::CryptoField(_, _) => "CryptoField",
            Self::CryptoKeyEdit(_, _) => "CryptoKeyEdit",
            Self::SaveKey => "SaveKey",
            Self::RefreshKeys => "RefreshKeys",
            Self::KeysLoaded(_, _) => "KeysLoaded",
            Self::KeyActionDone(_, _) => "KeyActionDone",
            Self::PickKey(_) => "PickKey",
            Self::AskDeleteKey(_) => "AskDeleteKey",
            Self::ConfirmDeleteKey(_) => "ConfirmDeleteKey",
            Self::Left(_) => "Left",
            Self::Right(_) => "Right",
            Self::GenerateKey => "GenerateKey",
            Self::NewSalt => "NewSalt",
            Self::CryptoOutput(_) => "CryptoOutput",
            Self::CopyOutput => "CopyOutput",
            Self::SwapOutput => "SwapOutput",
            Self::SavedMenu(_) => "SavedMenu",
            Self::NameKey(_) => "NameKey",
            Self::ConverterOutput(_) => "ConverterOutput",
            Self::CopyValue(_, _) => "CopyValue",
            Self::KeyGenerated(_, _) => "KeyGenerated",
            Self::GenerateRsa => "GenerateRsa",
            Self::RsaGenerated(_, _) => "RsaGenerated",
            Self::Computed(_, _, _, _, _) => "Computed",
            Self::RegexCopyPattern => "RegexCopyPattern",
        };
        formatter.write_str(name)
    }
}
