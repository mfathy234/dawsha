use dawsha_accounts::{
    Account, AccountsReport, HttpReply, HttpRequest, HttpSend, LimitEntry, LimitWindow,
};
use dawsha_desktop::accounts_view::AccountsView;
use dawsha_desktop::services::{load_accounts, load_usage, AccountsLocations, UsageLocations};
use dawsha_desktop::usage_view::UsageView;
use dawsha_usage::agent::{Agent, PerAgent};
use dawsha_usage::report::UsageReport;
use dawsha_usage::report::{AgentAmount, AgentUsage, UsageBucket};
use dawsha_usage::scan::Homes;
use dawsha_usage::window::UsageRange;
use std::path::{Path, PathBuf};

struct NoNetwork;

impl HttpSend for NoNetwork {
    fn send(&self, _request: &HttpRequest) -> Option<HttpReply> {
        None
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-desktop-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp folder");
    dir
}

fn usage_at(dir: &Path) -> UsageLocations {
    UsageLocations {
        homes: Homes {
            claude: dir.join("claude"),
            codex: dir.join("codex"),
            agy: dir.join("agy"),
        },
        history: dir.join("usage-history.json"),
    }
}

fn account(id: &str, email: &str, label: &str, limits: Option<LimitEntry>) -> Account {
    Account {
        id: id.into(),
        email: email.into(),
        organization_name: None,
        organization_id: Some("org-secret-id".into()),
        plan: None,
        label: label.into(),
        color: "teal".into(),
        enabled: true,
        added_at: 0,
        last_used_at: None,
        limits,
        needs_login: false,
    }
}

fn report(accounts: Vec<Account>, active: Option<&str>) -> AccountsReport {
    AccountsReport {
        available: true,
        reason: None,
        accounts,
        active_id: active.map(str::to_string),
        live: None,
        active_since: 0,
        pending_add: None,
    }
}

#[test]
fn a_fresh_folder_has_no_accounts_and_no_usage() {
    let dir = scratch("empty-accounts");
    let loc = AccountsLocations {
        login: dawsha_accounts::login_paths(&dir.join("home"), Some(&dir.join("claude")), None),
        user_data: dir.join("data"),
        api_base: None,
        codex_auth: None,
        agy_accounts: None,
    };
    let view = load_accounts(&loc, NoNetwork, 1_000).expect("a fresh folder reads");
    assert!(view.rows.is_empty());
    assert!(view.live_email.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn usage_reads_an_empty_folder_as_no_usage() {
    let dir = scratch("empty-usage");
    let view = load_usage(Some(&usage_at(&dir)), 1_700_000_000_000, &[]).expect("reads");
    assert_eq!(view.today.tiles.len(), 4);
    assert_eq!(view.week.tiles[0].value, "–");
    assert!(view.week.empty.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_locations_are_reported_not_guessed() {
    assert!(load_usage(None, 0, &[]).is_err());
}

#[test]
fn accounts_view_names_marks_and_bars_each_account_without_its_organization() {
    let limits = LimitEntry {
        at: 0,
        windows: vec![
            LimitWindow {
                key: "five_hour".into(),
                label: "5 hour".into(),
                percent: 42.0,
                resets_at: Some(2_000_000_000 + 135 * 60_000),
            },
            LimitWindow {
                key: "seven_day".into(),
                label: "7 day".into(),
                percent: 120.0,
                resets_at: None,
            },
        ],
    };
    let accounts = vec![
        account("a", "one@example.com", "  Work  ", Some(limits)),
        account("b", "two@example.com", "", None),
    ];
    let view = AccountsView::build(&report(accounts, Some("b")), 2_000_000_000);
    assert_eq!(view.rows[0].name, "Work");
    assert!(!view.rows[0].active);
    assert_eq!(view.rows[1].name, "two@example.com");
    assert!(view.rows[1].active);
    assert!(view.live_saved);
    assert_eq!(view.rows[0].limits[0].label, "5-hour");
    assert_eq!(view.rows[0].limits[0].reset, "Resets in 2h 15m");
    assert_eq!(view.rows[0].limits[1].label, "Weekly");
    assert_eq!(view.rows[0].limits[1].percent, 100.0);
    assert_eq!(view.rows[0].limits[1].reset, "Reset time not reported");
    let shown = format!("{view:?}");
    assert!(!shown.contains("org-secret-id"));
}

#[test]
fn accounts_can_be_unavailable_with_a_reason() {
    let mut unavailable = report(vec![], None);
    unavailable.available = false;
    unavailable.reason = Some("No keyring here.".into());
    let view = AccountsView::build(&unavailable, 0);
    assert!(!view.available);
    assert_eq!(view.reason.as_deref(), Some("No keyring here."));
}

fn empty_report(range: UsageRange) -> UsageReport {
    UsageReport {
        range,
        generated_at: 0,
        start: 0,
        end: 0,
        hourly: range == UsageRange::Today,
        buckets: vec![],
        by_project: vec![],
        by_agent: vec![],
        limits: vec![],
        has_cost: false,
        has_tokens: false,
        sources: vec![],
    }
}

#[test]
fn usage_view_of_an_empty_week_says_so() {
    let view = UsageView::build(
        &empty_report(UsageRange::Today),
        &empty_report(UsageRange::Days7),
    );
    assert_eq!(
        view.week.empty.as_deref(),
        Some("No usage found in this range.")
    );
    assert_eq!(
        view.week.no_projects.as_deref(),
        Some("No projects used in this range.")
    );
    assert!(view
        .notes
        .iter()
        .any(|note| note.contains("means not reported")));
}

fn amount(tokens: f64, cost: Option<f64>) -> AgentAmount {
    AgentAmount {
        tokens,
        cost_usd: cost,
    }
}

#[test]
fn usage_view_totals_the_week_and_names_the_busiest_day() {
    let mut week = empty_report(UsageRange::Days7);
    week.has_tokens = true;
    week.has_cost = true;
    week.buckets = vec![
        UsageBucket {
            key: "2026-12-19".into(),
            per_agent: PerAgent {
                claude: amount(800.0, Some(1.0)),
                codex: amount(0.0, None),
                agy: amount(0.0, None),
            },
        },
        UsageBucket {
            key: "2026-12-20".into(),
            per_agent: PerAgent {
                claude: amount(1_000.0, Some(2.25)),
                codex: amount(500.0, None),
                agy: amount(0.0, None),
            },
        },
    ];
    week.by_agent = vec![AgentUsage {
        agent: Agent::Claude,
        sessions: 3,
        tokens: 1_800.0,
        cache_read: 1_200.0,
        cost_usd: Some(3.25),
    }];
    let view = UsageView::build(&empty_report(UsageRange::Today), &week);
    let tiles = &view.week.tiles;
    assert_eq!(tiles[0].value, "$3.25");
    assert_eq!(tiles[1].value, "1.8K");
    assert_eq!(tiles[1].note.as_deref(), Some("1.2K cache reads"));
    assert_eq!(tiles[2].value, "3");
    assert_eq!(tiles[2].note.as_deref(), Some("3 Claude"));
    assert_eq!(tiles[3].label, "Busiest day");
    assert_eq!(tiles[3].value, "Sun 20");
    assert_eq!(tiles[3].note.as_deref(), Some("1.5K tokens"));
    assert_eq!(view.week.agents[0].name, "Claude Code");
    assert_eq!(view.week.agents[0].cost, "$3.25");
}

#[test]
fn an_hourly_range_names_the_busiest_hour() {
    let mut today = empty_report(UsageRange::Today);
    today.has_tokens = true;
    today.buckets = vec![UsageBucket {
        key: "2026-12-20T14".into(),
        per_agent: PerAgent {
            claude: amount(20_000.0, None),
            codex: amount(0.0, None),
            agy: amount(0.0, None),
        },
    }];
    let view = UsageView::build(&today, &empty_report(UsageRange::Days7));
    assert_eq!(view.today.tiles[3].label, "Busiest hour");
    assert_eq!(view.today.tiles[3].value, "14:00");
    assert_eq!(view.today.tiles[0].value, "–");
}

#[test]
fn usage_projects_are_named_after_their_folders() {
    let projects = dawsha_desktop::services::usage_projects(&[
        "C:\\Work\\dawsha".to_string(),
        "C:\\Work\\مشروع\\".to_string(),
        "  ".to_string(),
    ]);
    let names: Vec<_> = projects.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["dawsha", "مشروع"]);
}
