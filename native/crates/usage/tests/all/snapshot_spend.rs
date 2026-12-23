use chrono::{Local, TimeZone};
use dawsha_usage::agent::Project;
use dawsha_usage::history::{SessionCost, UsageHistory};
use dawsha_usage::spend::{spend_period_key, spend_totals, SpendLimit, SpendPeriod};
use std::collections::BTreeMap;

fn at(day: u32, hour: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 10, day, hour, 0, 0)
        .earliest()
        .unwrap()
        .timestamp_millis()
}

fn now() -> i64 {
    at(9, 15)
}

fn projects() -> Vec<Project> {
    vec![
        Project {
            id: "web".into(),
            name: "acme-web".into(),
            folder: "C:/work/acme-web".into(),
        },
        Project {
            id: "api".into(),
            name: "billing-api".into(),
            folder: "C:/work/billing-api".into(),
        },
    ]
}

fn history(costs: Vec<(&str, i64, f64, &str)>) -> UsageHistory {
    UsageHistory {
        limits: Vec::new(),
        costs: costs
            .into_iter()
            .map(|(id, when, usd, cwd)| {
                (
                    id.to_string(),
                    SessionCost {
                        at: when,
                        usd,
                        cwd: Some(cwd.to_string()),
                    },
                )
            })
            .collect(),
    }
}

#[test]
fn spend_counts_costs_in_the_current_day_or_week_of_each_limited_project() {
    let projects = projects();
    let mut limits = BTreeMap::new();
    limits.insert(
        "web".to_string(),
        SpendLimit {
            amount_usd: 5.0,
            period: SpendPeriod::Day,
        },
    );
    limits.insert(
        "api".to_string(),
        SpendLimit {
            amount_usd: 50.0,
            period: SpendPeriod::Week,
        },
    );
    let saved = history(vec![
        ("a", at(9, 9), 1.0, "C:/work/acme-web/src"),
        ("b", at(9, 10), 2.0, "c:\\work\\ACME-web"),
        ("c", at(8, 10), 9.0, "C:/work/acme-web"),
        ("d", at(7, 10), 4.0, "C:/work/billing-api"),
        ("e", at(9, 12), 3.0, "C:/work/billing-api"),
        ("f", at(9, 20), 100.0, "C:/work/acme-web"),
        ("g", at(9, 9), 8.0, "C:/elsewhere"),
    ]);
    let totals = spend_totals(&projects, &limits, &saved.costs, now());
    assert_eq!(totals["web"], 3.0);
    assert_eq!(totals["api"], 7.0);
    assert_eq!(spend_period_key(at(9, 9), SpendPeriod::Week), "2026-10-05");
    assert_eq!(spend_period_key(at(9, 9), SpendPeriod::Day), "2026-10-09");
}
