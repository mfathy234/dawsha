use dawsha_accounts::service::{LIMITS_FETCH_MIN_MS, LIMITS_FETCH_MS};
use dawsha_accounts::{
    AccountVault, AccountsService, AccountsServiceDeps, Cipher, FileCredentialStore, HttpMethod,
    HttpReply, HttpRequest, HttpSend, LoginPaths,
};
use dawsha_desktop::accounts_worker::{AccountsJob, AccountsWorker, Reply};
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::panel::{Panel, PanelTab, LIMITS_REFRESH};
use dawsha_desktop::services::{AccountOp, AccountsLocations, Clock, Locations};
use dawsha_desktop::settings::Settings;
use serde_json::json;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const START_MS: i64 = 1_000_000_000_000;
const FAR_FUTURE_MS: i64 = 9_999_999_999_999;
const WAIT: Duration = Duration::from_secs(10);

#[derive(Clone)]
struct FakeCipher;

impl Cipher for FakeCipher {
    fn available(&self) -> bool {
        true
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

#[derive(Clone, Default)]
struct Scripted {
    replies: Arc<Mutex<VecDeque<HttpReply>>>,
    requests: Arc<Mutex<Vec<HttpRequest>>>,
}

impl Scripted {
    fn reply_usage(&self) {
        let body = json!({"five_hour": {"utilization": 42.0, "resets_at": "2026-12-20T00:00:00Z"}, "seven_day": {"utilization": 10.0}});
        self.replies.lock().expect("replies").push_back(HttpReply {
            status: 200,
            body: Some(body),
        });
    }

    fn sent(&self) -> usize {
        self.requests.lock().expect("requests").len()
    }
}

impl HttpSend for Scripted {
    fn send(&self, request: &HttpRequest) -> Option<HttpReply> {
        self.requests.lock().ok()?.push(request.clone());
        self.replies.lock().ok()?.pop_front()
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-desktop-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp folder");
    dir
}

fn locations_at(base: &Path) -> AccountsLocations {
    AccountsLocations {
        login: LoginPaths {
            config_json: base.join(".claude.json"),
            credentials: base.join(".credentials.json"),
        },
        user_data: base.join("data"),
        api_base: Some("https://usage.test".to_string()),
        codex_auth: None,
        agy_accounts: None,
    }
}

fn sign_in(loc: &AccountsLocations, email: &str) {
    let config = json!({"oauthAccount": {"emailAddress": email, "organizationUuid": "org-1", "organizationName": "Acme", "subscriptionType": "max"}});
    let credentials = json!({"claudeAiOauth": {"accessToken": "a-work", "refreshToken": "r-work", "expiresAt": FAR_FUTURE_MS}});
    fs::write(&loc.login.config_json, config.to_string()).expect("config");
    fs::write(&loc.login.credentials, credentials.to_string()).expect("credentials");
}

fn open(
    loc: &AccountsLocations,
    clock: Clock,
    http: Scripted,
) -> AccountsService<FakeCipher, Scripted> {
    AccountsService::new(AccountsServiceDeps {
        vault: AccountVault::new(&loc.user_data.join("accounts"), FakeCipher),
        store: Box::new(FileCredentialStore::new(&loc.login.credentials)),
        paths: loc.login.clone(),
        unsupported: None,
        usage: Some(http),
        api_base: loc.api_base.clone(),
        now: Box::new(move || clock()),
    })
}

struct Harness {
    worker: AccountsWorker,
    http: Scripted,
    now: Arc<AtomicI64>,
    loc: AccountsLocations,
}

fn harness(name: &str) -> Harness {
    let base = scratch(name);
    let loc = locations_at(&base);
    sign_in(&loc, "work@acme.com");
    let http = Scripted::default();
    let now = Arc::new(AtomicI64::new(START_MS));
    let clock_now = Arc::clone(&now);
    let clock: Clock = Arc::new(move || clock_now.load(Ordering::SeqCst));
    let worker_http = http.clone();
    let worker = AccountsWorker::spawn(Arc::clone(&clock), Some(loc.clone()), move |loc, clock| {
        open(loc, clock, worker_http.clone())
    });
    Harness {
        worker,
        http,
        now,
        loc,
    }
}

fn wait_for(worker: &mut AccountsWorker, count: usize) -> Vec<Reply> {
    let deadline = Instant::now() + WAIT;
    let mut replies = Vec::new();
    while replies.len() < count && Instant::now() < deadline {
        replies.extend(worker.poll().into_iter().map(|(_, reply)| reply));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(
        replies.len(),
        count,
        "the worker answered every job in time"
    );
    replies
}

fn one_reply(
    worker: &mut AccountsWorker,
    locations: Option<AccountsLocations>,
    job: AccountsJob,
) -> Reply {
    worker
        .submit(locations, job)
        .expect("the worker is running");
    wait_for(worker, 1).remove(0)
}

fn bearer_sent(http: &Scripted) -> Vec<String> {
    http.requests
        .lock()
        .expect("requests")
        .iter()
        .filter(|request| request.method == HttpMethod::Get)
        .filter_map(|request| {
            request
                .headers
                .iter()
                .find(|(name, _)| name == "Authorization")
                .map(|(_, value)| value.clone())
        })
        .collect()
}

#[test]
fn jobs_run_in_order_and_each_answer_comes_back_in_that_order() {
    let mut h = harness("order");
    let saved = one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Change(AccountOp::Save),
    )
    .expect("save succeeds");
    assert_eq!(saved.view.rows.len(), 1);

    h.http.reply_usage();
    let refreshed = one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: true },
    )
    .expect("refresh succeeds");
    assert_eq!(refreshed.view.rows.len(), 1);
    assert!(!refreshed.view.rows[0].limits.is_empty());
    assert_eq!(bearer_sent(&h.http), vec!["Bearer a-work".to_string()]);
}

#[test]
fn limits_are_fetched_on_schedule_and_the_throttle_is_kept() {
    let mut h = harness("schedule");
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Change(AccountOp::Save),
    )
    .expect("save succeeds");

    h.http.reply_usage();
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: true },
    )
    .expect("opening the tab");
    assert_eq!(h.http.sent(), 1, "opening the tab fetches the limits");

    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: false },
    )
    .expect("the first tick");
    assert_eq!(
        h.http.sent(),
        1,
        "a refresh inside the throttle sends nothing"
    );

    h.now.fetch_add(LIMITS_FETCH_MIN_MS, Ordering::SeqCst);
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: false },
    )
    .expect("a tick a minute later");
    assert_eq!(
        h.http.sent(),
        1,
        "the tick waits for the five-minute interval"
    );

    h.http.reply_usage();
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: true },
    )
    .expect("opening the tab again after two minutes");
    assert_eq!(
        h.http.sent(),
        2,
        "opening the tab fetches again once a minute has passed"
    );
}

#[test]
fn a_non_forced_refresh_waits_for_the_full_limits_interval() {
    let mut h = harness("interval");
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Change(AccountOp::Save),
    )
    .expect("save succeeds");

    h.http.reply_usage();
    h.http.reply_usage();
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: false },
    )
    .expect("first refresh");
    assert_eq!(h.http.sent(), 1);

    h.now.fetch_add(LIMITS_FETCH_MIN_MS, Ordering::SeqCst);
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: false },
    )
    .expect("refresh after a minute");
    assert_eq!(
        h.http.sent(),
        1,
        "the 60 s tick does not fetch before five minutes"
    );

    h.now.fetch_add(LIMITS_FETCH_MS, Ordering::SeqCst);
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Refresh { force: false },
    )
    .expect("refresh after five minutes");
    assert_eq!(h.http.sent(), 2, "a due limit is fetched again");
}

#[test]
fn a_missing_home_folder_answers_with_a_plain_sentence_and_reads_nothing() {
    let mut h = harness("no-home");
    let reply = one_reply(&mut h.worker, None, AccountsJob::Refresh { force: true });
    let error = reply.expect_err("no home folder");
    assert!(error.contains("home folder"), "{error}");
    assert_eq!(h.http.sent(), 0);
}

#[test]
fn busy_is_true_until_the_answer_is_polled() {
    let mut h = harness("busy");
    assert!(!h.worker.busy());
    h.worker
        .submit(Some(h.loc.clone()), AccountsJob::Change(AccountOp::Save))
        .expect("running");
    assert!(h.worker.busy());
    let replies = wait_for(&mut h.worker, 1);
    assert_eq!(replies.len(), 1);
    assert!(!h.worker.busy());
}

#[test]
fn worker_finishes_an_add_while_the_accounts_panel_is_closed() {
    let mut h = harness("poll-add-closed");
    one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Change(AccountOp::BeginAdd(None)),
    )
    .expect("begin add");
    sign_in(&h.loc, "new@acme.com");

    let deadline = Instant::now() + WAIT;
    let mut finished = None;
    while Instant::now() < deadline {
        if let Some((_, reply)) = h.worker.poll().into_iter().next() {
            finished = Some(reply);
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    let result = finished.expect("the worker polls an add without another window request");
    assert_eq!(result.expect("poll succeeds").view.rows.len(), 2);
    assert!(!h.worker.busy());
}

#[test]
fn worker_guard_corrects_a_stale_oauth_account_written_after_switch() {
    let mut h = harness("guard-worker");
    let saved_work = one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Change(AccountOp::Save),
    )
    .expect("save work account");
    let work_id = saved_work
        .view
        .rows
        .iter()
        .find(|account| account.email == "work@acme.com")
        .expect("work account")
        .id
        .clone();
    sign_in(&h.loc, "personal@acme.com");
    let _personal = one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Change(AccountOp::Save),
    )
    .expect("save personal account");
    let _switched = one_reply(
        &mut h.worker,
        Some(h.loc.clone()),
        AccountsJob::Change(AccountOp::Switch(work_id)),
    )
    .expect("switch to work account");

    let mut config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&h.loc.login.config_json).expect("read config"))
            .expect("parse config");
    config["oauthAccount"]["emailAddress"] = json!("personal@acme.com");
    fs::write(&h.loc.login.config_json, config.to_string()).expect("write late session value");

    let deadline = Instant::now() + WAIT;
    let mut corrected = false;
    while Instant::now() < deadline {
        let current: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(&h.loc.login.config_json).expect("read guarded config"),
        )
        .expect("parse guarded config");
        if current["oauthAccount"]["emailAddress"] == "work@acme.com" {
            corrected = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(corrected, "the worker polls the fresh-switch guard");
}

#[test]
fn the_limits_are_due_only_on_the_accounts_tab_and_once_a_minute() {
    let mut panel = Panel::default();
    let now = Instant::now();
    assert!(!panel.limits_due(now), "a closed panel fetches nothing");
    panel.open = true;
    assert!(panel.limits_due(now), "the first look at the tab fetches");
    panel.accounts.refreshed_at = Some(now);
    assert!(!panel.limits_due(now + LIMITS_REFRESH - Duration::from_secs(1)));
    assert!(panel.limits_due(now + LIMITS_REFRESH));
    panel.accounts.busy = true;
    assert!(
        !panel.limits_due(now + LIMITS_REFRESH),
        "a running job waits its turn"
    );
    panel.accounts.busy = false;
    panel.tab = PanelTab::Usage;
    assert!(
        !panel.limits_due(now + LIMITS_REFRESH),
        "other tabs fetch nothing"
    );
}

#[test]
fn opening_the_accounts_tab_with_no_home_folder_stays_quiet() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.locations = Locations::default();
    let _ = update(&mut app, Msg::TogglePanel);
    assert!(app.panel.accounts.refreshed_at.is_some());
    assert!(app.panel.accounts.busy);
    assert!(app.panel.accounts.error.is_none());
}
