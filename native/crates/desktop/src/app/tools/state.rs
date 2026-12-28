//! Shared Tools state and page ownership.

use super::{ConverterResult, ToolPage, ToolPageState, ToolResult};
use iced::widget::text_editor;

/// State retained while the user moves between developer tools.
#[derive(Clone)]
pub struct ToolsState {
    /// Selected tool page.
    pub page: ToolPage,
    /// The Clean up tab.
    pub cleanup: super::cleanup::CleanupPage,
    /// JWT verification secret or public key, kept only in memory.
    pub jwt_key: text_editor::Content,
    /// Latest missing-token message from a request or response action.
    pub jwt_source_error: Option<String>,
    /// Latest JWT signature verdict.
    pub jwt_verdict: Option<Result<bool, String>>,
    /// Request number for signature verification.
    pub(super) jwt_verify_generation: u64,
    /// Independent editor and result state for all six tool pages.
    pub pages: [ToolPageState; 6],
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
    /// Whether the grouped algorithm menu is open.
    pub crypto_picker_open: bool,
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
    /// Symmetric key text, kept only in memory.
    pub crypto_key: String,
    /// Passphrase for the passphrase algorithms, kept only in memory.
    pub crypto_passphrase: String,
    /// Whether the key is typed as Base64 instead of hex.
    pub crypto_key_b64: bool,
    /// Whether the IV is typed instead of random.
    pub crypto_iv_custom: bool,
    /// Name of the saved key the fields were loaded from.
    pub crypto_loaded: Option<String>,
    /// Whether the saved-keys menu is open.
    pub crypto_saved_open: bool,
    /// Whether the "Save key" dialog is open.
    pub crypto_naming: bool,
    /// What is wrong with the name typed in the "Save key" dialog.
    pub crypto_name_error: Option<String>,
    /// The result text, shown in a box that ignores edits.
    pub crypto_output: text_editor::Content,
    /// The converter's result text, shown in a box that ignores edits.
    pub converter_output: text_editor::Content,
    /// A sentence replacing the JSON status line until the next comparison.
    pub json_status: Option<String>,
    /// The running computation of each page; replacing it cancels the old one.
    pub(super) pending: [Option<iced::task::Handle>; 6],
    /// Name for saving or selecting a key.
    pub crypto_key_name: String,
    /// Saved tool keys available from the local DPAPI store.
    pub crypto_saved_keys: Vec<(String, String)>,
    /// Request number for the latest saved-key listing.
    pub(super) crypto_keys_generation: u64,
    /// Key awaiting explicit deletion confirmation.
    pub crypto_delete_pending: Option<String>,
    /// RSA public PEM value.
    pub crypto_public_key: text_editor::Content,
    /// RSA private PEM value.
    pub crypto_private_key: text_editor::Content,
}

impl ToolsState {
    /// Returns the workspace belonging to `page`.
    pub fn for_page(&self, page: ToolPage) -> &ToolPageState {
        &self.pages[page.index()]
    }

    /// Returns the mutable workspace belonging to `page`.
    pub fn for_page_mut(&mut self, page: ToolPage) -> &mut ToolPageState {
        &mut self.pages[page.index()]
    }

    /// Starts a computation owned by one page and returns its answer ticket.
    pub fn next_generation(&mut self, page: ToolPage) -> u64 {
        let state = self.for_page_mut(page);
        state.generation = state.generation.wrapping_add(1);
        state.generation
    }

    /// Stores an answer only when it still belongs to the latest page request.
    pub fn accept_result(&mut self, page: ToolPage, generation: u64, result: ToolResult) -> bool {
        let state = self.for_page_mut(page);
        if state.generation != generation || !result.belongs_to(page) {
            return false;
        }
        match (&result, page) {
            (ToolResult::Encrypt(answer), _) => {
                let text = answer.as_ref().map_or("", |done| done.output.as_str());
                self.crypto_output = text_editor::Content::with_text(text);
            }
            (ToolResult::Converter(answer), _) => {
                let text = match &answer.encoding {
                    Some(Ok(text)) => text.as_str(),
                    _ => "",
                };
                self.converter_output = text_editor::Content::with_text(text);
            }
            _ => {}
        }
        self.for_page_mut(page).result = result;
        true
    }
}

impl std::fmt::Debug for ToolsState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ToolsState")
            .field("page", &self.page)
            .field("pages", &"[tool workspaces redacted]")
            .field("crypto_options", &"[redacted]")
            .finish()
    }
}

impl ToolPage {
    pub(super) fn index(self) -> usize {
        match self {
            Self::Jwt => 0,
            Self::Json => 1,
            Self::Encrypt => 2,
            Self::Regex => 3,
            Self::Diff => 4,
            // Clean up keeps its own state and never asks for a page of these.
            Self::Converter | Self::Cleanup => 5,
        }
    }
}

/// Random hex for a starting key or salt; empty when the system gives no random bytes.
fn random_hex(bits: usize) -> String {
    dawsha_devtools::generate_key(bits).unwrap_or_default()
}

/// The sample Dawsha 1 starts with.
const SAMPLE: &str = "Order 10482 paid by Maya Chen · 84.00";

impl Default for ToolsState {
    fn default() -> Self {
        let mut state = Self {
            page: ToolPage::Jwt,
            cleanup: Default::default(),
            jwt_key: text_editor::Content::new(),
            jwt_source_error: None,
            jwt_verdict: None,
            jwt_verify_generation: 0,
            pages: [
                ToolPageState::new(
                    "",
                    ToolResult::Jwt(Err("Paste a token to decode it.".into())),
                ),
                ToolPageState::new(
                    "format",
                    ToolResult::Json(Err("Paste JSON to format or compare.".into())),
                ),
                ToolPageState::new("aes-256-gcm", ToolResult::Encrypt(Ok(Default::default()))),
                ToolPageState::new("", ToolResult::Regex(Err(String::new()))),
                ToolPageState::new(
                    "",
                    ToolResult::Diff(Err("Paste text on both sides to compare it.".into())),
                ),
                ToolPageState::new("", ToolResult::Converter(ConverterResult::default())),
            ],
            regex_ranges: Vec::new(),
            diff_rows: Vec::new(),
            regex_flags: "g".into(),
            regex_replacement: String::new(),
            crypto_decrypt: false,
            crypto_picker_open: false,
            crypto_iv: String::new(),
            crypto_aad: String::new(),
            crypto_salt: random_hex(128),
            crypto_iterations: "100000".into(),
            crypto_combine: true,
            crypto_hex_output: false,
            crypto_key_name: String::new(),
            crypto_saved_keys: Vec::new(),
            crypto_keys_generation: 0,
            crypto_delete_pending: None,
            crypto_public_key: text_editor::Content::new(),
            crypto_private_key: text_editor::Content::new(),
            crypto_key: random_hex(256),
            crypto_passphrase: String::new(),
            crypto_key_b64: false,
            crypto_iv_custom: false,
            crypto_loaded: None,
            crypto_saved_open: false,
            crypto_naming: false,
            crypto_name_error: None,
            crypto_output: text_editor::Content::new(),
            converter_output: text_editor::Content::new(),
            json_status: None,
            pending: Default::default(),
        };
        state.pages[2].left = text_editor::Content::with_text(SAMPLE);
        state
    }
}
