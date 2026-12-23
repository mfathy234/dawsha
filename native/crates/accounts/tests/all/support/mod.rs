use dawsha_accounts::{
    account_id, AccountVault, AccountsService, AccountsServiceDeps, Cipher, CredentialStore,
    FileCredentialStore, HttpReply, HttpRequest, HttpSend, LoginPaths,
};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

/// A fresh folder under the system temp dir, named with the process id so parallel runs never collide.
pub fn root(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("dawsha-accounts-{}-{name}", unique()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("test temp folder should be available");
    path
}

/// Reversible and obviously not plaintext, so a test can tell the vault never writes a login in the clear.
#[derive(Clone)]
pub struct FakeCipher {
    pub available: bool,
}

impl Cipher for FakeCipher {
    fn available(&self) -> bool {
        self.available
    }
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = b"fake:".to_vec();
        out.extend(plaintext.iter().map(|byte| byte ^ 0x5a));
        Ok(out)
    }
    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let body = ciphertext
            .strip_prefix(b"fake:")
            .ok_or_else(|| "The saved login has an unsupported format.".to_string())?;
        Ok(body.iter().map(|byte| byte ^ 0x5a).collect())
    }
}

/// A scripted HTTP boundary: replies are handed out in order and every request is recorded.
#[derive(Clone, Default)]
pub struct FakeHttp {
    pub replies: Rc<RefCell<VecDeque<Option<HttpReply>>>>,
    pub requests: Rc<RefCell<Vec<HttpRequest>>>,
}

impl FakeHttp {
    pub fn reply(&self, status: u16, body: Value) {
        self.replies.borrow_mut().push_back(Some(HttpReply {
            status,
            body: Some(body),
        }));
    }
    pub fn sent(&self) -> usize {
        self.requests.borrow().len()
    }
}

impl HttpSend for FakeHttp {
    fn send(&self, request: &HttpRequest) -> Option<HttpReply> {
        self.requests.borrow_mut().push(request.clone());
        self.replies.borrow_mut().pop_front().flatten()
    }
}

/// A credential store that refuses any write whose text contains the marker, to exercise rollback.
pub struct FlakyStore {
    pub inner: FileCredentialStore,
    pub refuse: Rc<RefCell<Option<String>>>,
}

impl CredentialStore for FlakyStore {
    fn read(&self) -> Option<String> {
        self.inner.read()
    }
    fn write(&self, text: &str) -> Result<(), String> {
        if let Some(marker) = self.refuse.borrow().as_ref() {
            if text.contains(marker.as_str()) {
                return Err("The disk refused the login.".to_string());
            }
        }
        self.inner.write(text)
    }
    fn clear(&self) -> Result<(), String> {
        self.inner.clear()
    }
}

pub struct Harness {
    pub base: PathBuf,
    pub paths: LoginPaths,
    pub clock: Rc<Cell<i64>>,
    pub http: FakeHttp,
    pub refuse: Rc<RefCell<Option<String>>>,
}

impl Harness {
    pub fn new(name: &str) -> Self {
        let base = root(name);
        let paths = LoginPaths {
            config_json: base.join(".claude.json"),
            credentials: base.join(".credentials.json"),
        };
        Self {
            base,
            paths,
            clock: Rc::new(Cell::new(1_000_000_000)),
            http: FakeHttp::default(),
            refuse: Rc::new(RefCell::new(None)),
        }
    }

    pub fn vault_dir(&self) -> PathBuf {
        self.base.join("vault")
    }

    pub fn service(&self, available: bool, usage: bool) -> AccountsService<FakeCipher, FakeHttp> {
        let clock = Rc::clone(&self.clock);
        AccountsService::new(AccountsServiceDeps {
            vault: AccountVault::new(&self.vault_dir(), FakeCipher { available }),
            store: Box::new(FlakyStore {
                inner: FileCredentialStore::new(&self.paths.credentials),
                refuse: Rc::clone(&self.refuse),
            }),
            paths: self.paths.clone(),
            unsupported: None,
            usage: usage.then(|| self.http.clone()),
            api_base: Some("https://usage.test".to_string()),
            now: Box::new(move || clock.get()),
        })
    }

    pub fn sign_in(&self, email: &str, token: &str) {
        self.sign_in_with(
            email,
            token,
            json!({"projects": {"/x": {"allowedTools": []}}, "numStartups": 7}),
        );
    }

    pub fn sign_in_with(&self, email: &str, token: &str, rest: Value) {
        let mut config = rest.as_object().cloned().unwrap_or_default();
        config.insert("oauthAccount".into(), oauth(email));
        fs::write(&self.paths.config_json, Value::Object(config).to_string())
            .expect("config should be written");
        fs::write(&self.paths.credentials, creds(token, FAR_FUTURE))
            .expect("credentials should be written");
    }

    pub fn config(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(&self.paths.config_json).expect("config exists"))
            .expect("config parses")
    }

    pub fn live_credentials(&self) -> Option<String> {
        fs::read_to_string(&self.paths.credentials).ok()
    }

    pub fn live_email(&self) -> Option<String> {
        self.config()
            .pointer("/oauthAccount/emailAddress")
            .and_then(Value::as_str)
            .map(str::to_string)
    }
}

pub const FAR_FUTURE: i64 = 9_999_999_999_999;

pub fn oauth(email: &str) -> Value {
    json!({
        "emailAddress": email,
        "organizationUuid": format!("org-{email}"),
        "organizationName": format!("{}'s Org", email.split('@').next().unwrap_or("")),
        "subscriptionType": "max"
    })
}

pub fn creds(token: &str, expires_at: i64) -> String {
    json!({"claudeAiOauth": {"accessToken": format!("a-{token}"), "refreshToken": format!("r-{token}"), "expiresAt": expires_at}}).to_string()
}

pub fn id_for(email: &str) -> String {
    account_id(email, Some(&format!("org-{email}")))
}

/// Process id plus a counter: tests in this one program run side by side.
pub fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{next}", std::process::id())
}
