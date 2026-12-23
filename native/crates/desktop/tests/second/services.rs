use dawsha_accounts::{Account, AccountsReport, LimitEntry, LimitWindow};
use dawsha_desktop::accounts_view::AccountsView;
use dawsha_desktop::usage_view::UsageView;
use dawsha_usage::agent::{Agent, PerAgent};
use dawsha_usage::report::UsageReport;
use dawsha_usage::report::{AgentAmount, AgentUsage, UsageBucket};
use dawsha_usage::window::UsageRange;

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
