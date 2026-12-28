//! What the charges of the session logs add up to: by day, by project, by session and by release.
use crate::agent::{project_key_for, Agent, PerAgent, Project};
use crate::charge::{Charge, Work};
use crate::parse::UsageFile;
use crate::price::family;
use crate::report::UsageReport;
use crate::time::{day_key, hour_key};
use crate::window::RangeWindow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Money and tokens added together. Tokens with no price are counted apart and add no money.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Amount {
    pub usd: f64,
    /// Everything but cache reads.
    pub tokens: f64,
    pub cache_read: f64,
    /// Of all the tokens, cache reads too, those whose model has no price.
    pub unpriced: f64,
    priced: bool,
}

impl Amount {
    pub fn add(&mut self, charge: &Charge) {
        let tokens = &charge.tokens;
        self.tokens += tokens.counted();
        self.cache_read += tokens.cache_read;
        match charge.usd() {
            Some(usd) => {
                self.usd += usd;
                self.priced = true;
            }
            None => self.unpriced += tokens.counted() + tokens.cache_read,
        }
    }

    /// The money; None when nothing in it had a price.
    pub fn cost(&self) -> Option<f64> {
        self.priced.then_some(self.usd)
    }
}

/// One hour or day of a range.
#[derive(Debug, Clone, PartialEq)]
pub struct Bucket {
    pub key: String,
    pub agents: PerAgent<Amount>,
    pub projects: BTreeMap<Option<String>, Amount>,
}

/// What a range came to.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeCost {
    pub hourly: bool,
    pub buckets: Vec<Bucket>,
    pub total: Amount,
    pub agents: PerAgent<Amount>,
    pub projects: BTreeMap<Option<String>, Amount>,
    /// The models in the range that have no price.
    pub unpriced_models: BTreeSet<String>,
}

fn unpriced_name(charge: &Charge, agent: Agent) -> String {
    if charge.model.is_empty() {
        agent.label().to_string()
    } else {
        charge.model.clone()
    }
}

pub fn range_cost(files: &[UsageFile], projects: &[Project], window: &RangeWindow) -> RangeCost {
    let mut cost = RangeCost {
        hourly: window.hourly,
        buckets: window
            .keys
            .iter()
            .map(|key| Bucket {
                key: key.clone(),
                agents: PerAgent::default(),
                projects: BTreeMap::new(),
            })
            .collect(),
        total: Amount::default(),
        agents: PerAgent::default(),
        projects: BTreeMap::new(),
        unpriced_models: BTreeSet::new(),
    };
    let places: HashMap<&str, usize> = window
        .keys
        .iter()
        .enumerate()
        .map(|(at, key)| (key.as_str(), at))
        .collect();
    for file in files {
        let project = project_key_for(file.cwd.as_deref(), projects);
        for charge in file.charges.iter() {
            if charge.at < window.start || charge.at > window.end {
                continue;
            }
            let key = if window.hourly {
                hour_key(charge.at)
            } else {
                day_key(charge.at)
            };
            let Some(bucket) = places.get(key.as_str()).map(|at| &mut cost.buckets[*at]) else {
                continue;
            };
            bucket.agents.get_mut(file.agent).add(charge);
            bucket
                .projects
                .entry(project.clone())
                .or_default()
                .add(charge);
            cost.total.add(charge);
            cost.agents.get_mut(file.agent).add(charge);
            cost.projects
                .entry(project.clone())
                .or_default()
                .add(charge);
            if charge.usd().is_none() {
                cost.unpriced_models
                    .insert(unpriced_name(charge, file.agent));
            }
        }
    }
    cost
}

/// Puts the API price of the charges into a report, in place of the cost Claude Code reported for some sessions.
pub fn price_report(report: &mut UsageReport, cost: &RangeCost) {
    for (bucket, priced) in report.buckets.iter_mut().zip(&cost.buckets) {
        for agent in Agent::ALL {
            bucket.per_agent.get_mut(agent).cost_usd = priced.agents.get(agent).cost();
        }
    }
    for row in &mut report.by_agent {
        row.cost_usd = cost.agents.get(row.agent).cost();
    }
    for row in &mut report.by_project {
        row.cost_usd = cost.projects.get(&row.project_id).and_then(Amount::cost);
    }
    report.has_cost = cost.total.cost().is_some();
}

/// The main thread of a session, or its helpers of one model.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub label: String,
    pub amount: Amount,
}

/// One session with its helpers.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionUse {
    pub agent: Agent,
    pub id: Option<String>,
    pub cwd: Option<String>,
    pub project: Option<String>,
    pub total: Amount,
    pub helpers: usize,
    /// The main chat first, then the helpers, the dearest first.
    pub parts: Vec<Part>,
}

/// The short name of a model: the family a person knows it by.
pub fn model_name(model: &str) -> &'static str {
    let id = family(model);
    [
        ("opus", "Opus"),
        ("sonnet", "Sonnet"),
        ("haiku", "Haiku"),
        ("fable", "Fable"),
        ("astra", "Astra"),
        ("terra", "Terra"),
        ("luna", "Luna"),
        ("sol", "Sol"),
    ]
    .into_iter()
    .find(|(word, _)| id.split('-').any(|part| part == *word))
    .map_or("Other", |(_, name)| name)
}

#[derive(Default)]
struct Gathered {
    cwd: Option<String>,
    main: Amount,
    total: Amount,
    /// Helpers by the name of the model each spent most on.
    helpers: BTreeMap<&'static str, (usize, Amount)>,
}

fn main_model(charges: &[&Charge]) -> &'static str {
    let mut by_name: BTreeMap<&'static str, f64> = BTreeMap::new();
    for charge in charges {
        *by_name.entry(model_name(&charge.model)).or_insert(0.0) += charge.tokens.counted();
    }
    by_name
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or("Other", |(name, _)| name)
}

fn gather(into: &mut Gathered, file: &UsageFile, charges: &[&Charge]) {
    let mut own = Amount::default();
    for charge in charges {
        own.add(charge);
        into.total.add(charge);
    }
    if file.helper {
        let (count, amount) = into.helpers.entry(main_model(charges)).or_default();
        *count += 1;
        for charge in charges {
            amount.add(charge);
        }
    } else {
        into.cwd = file.cwd.clone();
        for charge in charges {
            into.main.add(charge);
        }
    }
    into.cwd = into.cwd.take().or_else(|| file.cwd.clone());
}

fn session_use(
    agent: Agent,
    id: Option<String>,
    found: Gathered,
    projects: &[Project],
) -> SessionUse {
    let helpers = found.helpers.values().map(|(count, _)| count).sum();
    let mut parts: Vec<Part> = found
        .helpers
        .into_iter()
        .map(|(name, (count, amount))| Part {
            label: match (name, count) {
                ("Other", 1) => "1 helper".to_string(),
                ("Other", _) => format!("{count} helpers"),
                (name, 1) => format!("{name} helper"),
                (name, _) => format!("{count} {name} helpers"),
            },
            amount,
        })
        .collect();
    parts.sort_by(|a, b| b.amount.usd.total_cmp(&a.amount.usd));
    parts.insert(
        0,
        Part {
            label: "Main chat".to_string(),
            amount: found.main,
        },
    );
    SessionUse {
        agent,
        id,
        project: project_key_for(found.cwd.as_deref(), projects),
        cwd: found.cwd,
        total: found.total,
        helpers,
        parts,
    }
}

/// The sessions that used anything between `from` and `to`, the dearest first.
pub fn sessions(files: &[UsageFile], projects: &[Project], from: i64, to: i64) -> Vec<SessionUse> {
    let mut found: BTreeMap<(&str, Option<String>, usize), (Agent, Gathered)> = BTreeMap::new();
    for (at, file) in files.iter().enumerate() {
        let charges: Vec<&Charge> = file
            .charges
            .iter()
            .filter(|charge| charge.at >= from && charge.at <= to)
            .collect();
        if charges.is_empty() {
            continue;
        }
        let alone = if file.session_id.is_some() { 0 } else { at + 1 };
        let key = (file.agent.id(), file.session_id.clone(), alone);
        let (_, gathered) = found
            .entry(key)
            .or_insert_with(|| (file.agent, Gathered::default()));
        gather(gathered, file, &charges);
    }
    let mut all: Vec<SessionUse> = found
        .into_iter()
        .map(|((_, id, _), (agent, gathered))| session_use(agent, id, gathered, projects))
        .collect();
    all.sort_by(|a, b| {
        b.total
            .usd
            .total_cmp(&a.total.usd)
            .then_with(|| b.total.tokens.total_cmp(&a.total.tokens))
    });
    all
}

/// A version tag of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub at: i64,
    pub words: String,
}

/// What one release of a project cost. `main`, `claude` (Claude's helpers) and `codex` add up to `total`.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// The version, or `Next`.
    pub name: String,
    pub words: String,
    /// The version before it.
    pub since: Option<String>,
    pub main: Amount,
    pub claude: Amount,
    pub codex: Amount,
    pub total: Amount,
    /// In the order of [`Work::ALL`].
    pub work: [Amount; 3],
}

/// The next release and up to `shown` released ones of a project. `tags` are newest first; `head` says what the next one
/// holds.
pub fn releases(
    files: &[UsageFile],
    projects: &[Project],
    project: &str,
    tags: &[Tag],
    head: &str,
    shown: usize,
) -> Vec<Release> {
    let blank = |name: &str, words: &str, since: Option<&Tag>| Release {
        name: name.to_string(),
        words: words.to_string(),
        since: since.map(|tag| tag.name.clone()),
        main: Amount::default(),
        claude: Amount::default(),
        codex: Amount::default(),
        total: Amount::default(),
        work: [Amount::default(); 3],
    };
    // Each release's time: after `from`, up to and including `to`.
    let mut spans = vec![(tags.first().map_or(i64::MIN, |tag| tag.at), i64::MAX)];
    let mut rows = vec![blank("Next", head, tags.first())];
    for (at, tag) in tags.iter().take(shown).enumerate() {
        let before = tags.get(at + 1);
        spans.push((before.map_or(i64::MIN, |tag| tag.at), tag.at));
        rows.push(blank(&tag.name, &tag.words, before));
    }
    let ours = files
        .iter()
        .filter(|file| project_key_for(file.cwd.as_deref(), projects).as_deref() == Some(project));
    for file in ours {
        for charge in file.charges.iter() {
            let Some(at) = spans
                .iter()
                .position(|(from, to)| charge.at > *from && charge.at <= *to)
            else {
                continue;
            };
            let row = &mut rows[at];
            row.total.add(charge);
            match file.agent {
                Agent::Claude if !file.helper => row.main.add(charge),
                Agent::Claude => row.claude.add(charge),
                Agent::Codex | Agent::Agy => row.codex.add(charge),
            }
            let kind = Work::ALL.iter().position(|work| *work == charge.work);
            row.work[kind.unwrap_or(2)].add(charge);
        }
    }
    rows
}
