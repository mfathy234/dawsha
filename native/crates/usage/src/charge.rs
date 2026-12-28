//! One billed amount read from a session log, and the rule that a message written to two logs counts once.
use crate::parse::{add_hour, UsageFile};
use crate::price::{price, Tier, Tokens};
use crate::state::{Reader, Writer};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// What a request was mostly doing, from the tools its reply called. The larger one wins within a message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Work {
    /// Reading, planning, answering and reviewing.
    #[default]
    Planning,
    /// Running commands: trying it and fixing.
    Trying,
    /// Changing files.
    Building,
}

impl Work {
    pub const ALL: [Work; 3] = [Work::Building, Work::Trying, Work::Planning];

    pub fn label(self) -> &'static str {
        match self {
            Work::Building => "Building",
            Work::Trying => "Trying it and fixing",
            Work::Planning => "Planning and review",
        }
    }

    /// The work a tool of either agent stands for.
    pub fn of_tool(name: &str) -> Work {
        match name {
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "apply_patch" => Work::Building,
            "Bash" | "PowerShell" | "shell" | "shell_command" | "exec_command" | "exec" => {
                Work::Trying
            }
            _ => Work::Planning,
        }
    }

    fn code(self) -> u32 {
        match self {
            Work::Planning => 0,
            Work::Trying => 1,
            Work::Building => 2,
        }
    }

    fn from_code(code: u32) -> Option<Work> {
        match code {
            0 => Some(Work::Planning),
            1 => Some(Work::Trying),
            2 => Some(Work::Building),
            _ => None,
        }
    }
}

/// One message (Claude), or one hour of one model (Codex, Antigravity).
#[derive(Debug, Clone, PartialEq)]
pub struct Charge {
    /// The hash of the message id; 0 when the log gives none that another log could repeat.
    pub id: u64,
    pub at: i64,
    /// Empty when the log names no model.
    pub model: String,
    pub tier: Tier,
    pub tokens: Tokens,
    pub searches: f64,
    pub work: Work,
}

impl Charge {
    /// The API price; None when the model has none.
    pub fn usd(&self) -> Option<f64> {
        price(&self.model, self.tier, &self.tokens, self.searches)
    }

    pub(crate) fn save(&self, to: &mut Writer) {
        to.u64(self.id);
        to.i64(self.at);
        to.text(&self.model);
        let tier = u32::from(self.tier.fast)
            | u32::from(self.tier.us) << 1
            | u32::from(self.tier.long) << 2;
        to.u32(tier);
        to.u32(self.work.code());
        let t = &self.tokens;
        for value in [
            t.input,
            t.output,
            t.cache_read,
            t.write_short,
            t.write_long,
            self.searches,
        ] {
            to.f64(value);
        }
    }

    pub(crate) fn load(from: &mut Reader<'_>) -> Option<Charge> {
        let id = from.u64()?;
        let at = from.i64()?;
        let model = from.text()?;
        let tier = from.u32()?;
        let work = Work::from_code(from.u32()?)?;
        let tokens = Tokens {
            input: from.f64()?,
            output: from.f64()?,
            cache_read: from.f64()?,
            write_short: from.f64()?,
            write_long: from.f64()?,
        };
        Some(Charge {
            id,
            at,
            model,
            tier: Tier {
                fast: tier & 1 != 0,
                us: tier & 2 != 0,
                long: tier & 4 != 0,
            },
            tokens,
            searches: from.f64()?,
            work,
        })
    }
}

/// The hours a report counts, made again from charges.
fn hours_of(charges: &[Charge]) -> BTreeMap<String, crate::parse::HourUsage> {
    let mut hours = BTreeMap::new();
    for charge in charges {
        add_hour(
            &mut hours,
            charge.at,
            charge.tokens.counted(),
            charge.tokens.cache_read,
        );
    }
    hours
}

/// Drops from each file the messages an earlier one already holds: a helper starts with copies of its session's
/// messages, and a forked session with copies of the one it came from. Sessions are read before helpers.
pub fn count_once(files: &mut [UsageFile]) {
    files.sort_by_key(|file| {
        (
            file.helper,
            file.charges.first().map_or(i64::MAX, |charge| charge.at),
        )
    });
    let mut seen: HashSet<u64> = HashSet::new();
    for file in files {
        let repeats = |charge: &Charge| charge.id != 0 && seen.contains(&charge.id);
        if file.charges.iter().any(repeats) {
            let kept: Vec<Charge> = file
                .charges
                .iter()
                .filter(|charge| !repeats(charge))
                .cloned()
                .collect();
            file.hours = hours_of(&kept);
            file.charges = Arc::new(kept);
        }
        seen.extend(file.charges.iter().map(|charge| charge.id));
    }
}
