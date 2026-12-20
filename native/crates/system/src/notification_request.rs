//! Permission-request notifications: Allow and Deny links, one-use capabilities and prompt lifetimes.

use serde_json::Value;

/// URL scheme of the Allow and Deny links a Windows toast carries.
pub const ACTION_SCHEME: &str = "dawsha-action";
const MAX_REQUESTS: usize = 200;
const EXPIRES_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_ACTIVATION: usize = 1024;
const MAX_PANE_ID: usize = 200;
const MAX_PROMPT_ID: usize = 100;
const MAX_TEXT: usize = 300;

/// The prompt a permission notification answers: the tab and the prompt instance on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationPermission {
    pub tab_id: String,
    pub prompt_id: String,
}

/// A permission prompt answer that is still allowed to be sent to the pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationAnswer {
    pub tab_id: String,
    pub prompt_id: String,
    pub allow: bool,
}

/// A decoded Allow or Deny link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationActivation {
    pub pane_id: String,
    pub request_id: String,
    pub allow: bool,
}

/// A toast button: its label and the protocol link it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationAction {
    pub content: String,
    pub arguments: String,
}

/// The Allow and Deny buttons for one pending request, in that order.
pub fn notification_actions(pane_id: &str, request_id: &str) -> Vec<NotificationAction> {
    [true, false]
        .into_iter()
        .map(|allow| {
            let verb = if allow { "allow" } else { "deny" };
            NotificationAction {
                content: if allow { "Allow" } else { "Deny" }.into(),
                arguments: format!(
                    "{ACTION_SCHEME}:{verb}?pane={}&request={request_id}",
                    encode_uri_component(pane_id)
                ),
            }
        })
        .collect()
}

/// The first command line argument that uses the action scheme, if the app was started from a toast.
pub fn find_activation_argument(argv: &[String]) -> Option<&str> {
    let prefix = format!("{ACTION_SCHEME}:");
    argv.iter()
        .map(String::as_str)
        .find(|value| value.starts_with(&prefix))
}

/// Strictly parses an untrusted activation link. The request token is checked separately against the pending table.
pub fn parse_notification_activation(value: &str) -> Option<NotificationActivation> {
    if value.len() > MAX_ACTIVATION {
        return None;
    }
    let rest = strip_scheme(value)?;
    if rest.starts_with("//") {
        return None;
    }
    let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    if !fragment.is_empty() {
        return None;
    }
    let (path, query) = rest.split_once('?')?;
    let allow = match path {
        "allow" => true,
        "deny" => false,
        _ => return None,
    };
    let pairs: Vec<(String, String)> = query.split('&').map(decode_pair).collect();
    if pairs.len() != 2 {
        return None;
    }
    let pane_id = pairs.iter().find(|(k, _)| k == "pane")?.1.clone();
    let request_id = pairs.iter().find(|(k, _)| k == "request")?.1.clone();
    let pane_ok = !pane_id.is_empty()
        && pane_id.chars().count() <= MAX_PANE_ID
        && !pane_id.chars().any(char::is_control);
    if !pane_ok || !is_request_token(&request_id) {
        return None;
    }
    Some(NotificationActivation {
        pane_id,
        request_id,
        allow,
    })
}

fn strip_scheme(value: &str) -> Option<&str> {
    let prefix_len = ACTION_SCHEME.len() + 1;
    let head = value.get(..prefix_len)?;
    head.eq_ignore_ascii_case(&format!("{ACTION_SCHEME}:"))
        .then(|| value.get(prefix_len..))
        .flatten()
}

fn is_request_token(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn decode_pair(pair: &str) -> (String, String) {
    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
    (percent_decode(key), percent_decode(value))
}

/// Form decoding as URLSearchParams does it: `+` is a space, bad escapes are kept as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'+' {
            out.push(b' ');
        } else if let Some(decoded) = (byte == b'%').then(|| escape_at(bytes, index)).flatten() {
            out.push(decoded);
            index += 2;
        } else {
            out.push(byte);
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn escape_at(bytes: &[u8], index: usize) -> Option<u8> {
    let hex = bytes.get(index + 1..index + 3)?;
    if !hex.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let text = std::str::from_utf8(hex).ok()?;
    u8::from_str_radix(text, 16).ok()
}

/// Percent-encodes like JavaScript's encodeURIComponent.
pub fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// A replaced tab, a changed screen or a finished prompt can only be opened, never answered.
pub fn can_answer_notification(
    answer: &NotificationAnswer,
    tab_id: Option<&str>,
    prompt_id: Option<&str>,
) -> bool {
    tab_id == Some(answer.tab_id.as_str()) && prompt_id == Some(answer.prompt_id.as_str())
}

#[derive(Clone, Debug)]
struct PendingRequest {
    pane_id: String,
    permission: NotificationPermission,
    at: i64,
}

/// Capabilities live only in this process: a notification left over after a restart cannot approve anything.
#[derive(Debug, Default)]
pub struct NotificationRequests {
    requests: Vec<(String, PendingRequest)>,
}

impl NotificationRequests {
    /// Creates an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a request, dropping earlier requests for the same pane and expired ones, and capping the table.
    pub fn add(
        &mut self,
        pane_id: &str,
        request_id: &str,
        permission: NotificationPermission,
        at: i64,
    ) {
        self.requests
            .retain(|(_, request)| request.pane_id != pane_id && at - request.at < EXPIRES_MS);
        let pending = PendingRequest {
            pane_id: pane_id.to_owned(),
            permission,
            at,
        };
        match self.requests.iter_mut().find(|(id, _)| id == request_id) {
            Some(slot) => slot.1 = pending,
            None => self.requests.push((request_id.to_owned(), pending)),
        }
        if self.requests.len() > MAX_REQUESTS {
            self.requests.remove(0);
        }
    }

    /// Consumes a request and returns its answer when the pane matches and the request has not expired.
    pub fn take(
        &mut self,
        activation: &NotificationActivation,
        at: i64,
    ) -> Option<NotificationAnswer> {
        let index = self.requests.iter().position(|(id, request)| {
            id == &activation.request_id && request.pane_id == activation.pane_id
        })?;
        let (_, request) = self.requests.remove(index);
        if at - request.at >= EXPIRES_MS {
            return None;
        }
        Some(NotificationAnswer {
            tab_id: request.permission.tab_id,
            prompt_id: request.permission.prompt_id,
            allow: activation.allow,
        })
    }

    /// Number of requests still waiting for an answer.
    pub fn len(&self) -> usize {
        self.requests.len()
    }

    /// True when no request is waiting for an answer.
    pub fn is_empty(&self) -> bool {
        self.requests.is_empty()
    }
}

/// Gives each uninterrupted permission prompt its own identity, so an identical later prompt is a new one.
#[derive(Debug)]
pub struct PermissionPromptTracker {
    instance: String,
    prompt: Option<String>,
    generation: u64,
}

impl PermissionPromptTracker {
    /// Creates a tracker whose ids start with the given instance name.
    pub fn new(instance: &str) -> Self {
        Self {
            instance: instance.to_owned(),
            prompt: None,
            generation: 0,
        }
    }

    /// Returns the prompt id for the visible tail, or None when no prompt is detected. `detected` comes from the caller's prompt detector.
    pub fn observe(&mut self, detected: bool, tail: &str) -> Option<String> {
        if !detected {
            self.invalidate();
            return None;
        }
        if self.prompt.as_deref() != Some(tail) {
            self.prompt = Some(tail.to_owned());
            self.generation += 1;
        }
        Some(format!("{}:{}", self.instance, self.generation))
    }

    /// Forgets the current prompt, so the next one gets a new id.
    pub fn invalidate(&mut self) {
        self.prompt = None;
        self.generation += 1;
    }
}

/// A notification request from the window, with its untrusted fields already reduced to safe values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanNotifyRequest {
    pub pane_id: String,
    pub title: String,
    pub body: String,
    pub attribution: Option<String>,
    pub sound: bool,
    pub flash: bool,
    pub permission: Option<NotificationPermission>,
}

/// Reduces an untrusted notify request to known string fields of a sane length, masking secrets in visible text.
pub fn clean_notify_request(raw: &Value, mask: impl Fn(&str) -> String) -> CleanNotifyRequest {
    let text = |key: &str| -> String {
        raw.get(key)
            .and_then(Value::as_str)
            .map(|s| cut_chars(s, MAX_TEXT))
            .unwrap_or_default()
    };
    let attribution = Some(mask(&text("attribution"))).filter(|s| !s.is_empty());
    CleanNotifyRequest {
        pane_id: text("paneId"),
        title: mask(&text("title")),
        body: mask(&text("body")),
        attribution,
        sound: raw.get("sound").and_then(Value::as_bool) == Some(true),
        flash: raw.get("flash").and_then(Value::as_bool) != Some(false),
        permission: clean_permission(raw.get("permission")),
    }
}

fn clean_permission(value: Option<&Value>) -> Option<NotificationPermission> {
    let value = value?;
    let tab_id = value.get("tabId").and_then(Value::as_str)?;
    let prompt_id = value.get("promptId").and_then(Value::as_str)?;
    let valid_tab = !tab_id.is_empty() && tab_id.chars().count() <= MAX_PANE_ID;
    (valid_tab && is_prompt_id(prompt_id)).then(|| NotificationPermission {
        tab_id: tab_id.to_owned(),
        prompt_id: prompt_id.to_owned(),
    })
}

/// Matches `^[a-z0-9-]+:\d+$` without case sensitivity, up to 100 characters.
fn is_prompt_id(value: &str) -> bool {
    let Some((instance, generation)) = value.split_once(':') else {
        return false;
    };
    !instance.is_empty()
        && instance
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !generation.is_empty()
        && generation.bytes().all(|b| b.is_ascii_digit())
        && value.len() <= MAX_PROMPT_ID
}

fn cut_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// A window that is not focused gets its taskbar button flashed unless the request turned flashing off.
pub fn should_flash(window_focused: bool, flash_requested: bool) -> bool {
    !window_focused && flash_requested
}
