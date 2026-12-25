//! The night's hours in the morning report: who worked in each hour.

use dawsha_orchestrator::Run;

const HOUR: i64 = 3_600_000;
/// A night is drawn in at most this many hours.
const MOST_HOURS: i64 = 12;

/// One agent's share of an hour, from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub agent: String,
    pub part: f32,
}

/// One hour of the night.
#[derive(Debug, Clone, PartialEq)]
pub struct Hour {
    pub starts: i64,
    pub shares: Vec<Share>,
}

/// The hours from the first stretch of work to the last. Stretches that overlap share the hour.
pub fn hours(run: &Run) -> Vec<Hour> {
    let stretches: Vec<_> = run
        .worked
        .iter()
        .filter(|w| w.to > w.from && !w.waited)
        .collect();
    let Some(first) = stretches.iter().map(|w| w.from).min() else {
        return Vec::new();
    };
    let last = stretches.iter().map(|w| w.to).max().unwrap_or(first);
    let start = first - first.rem_euclid(HOUR);
    let count = ((last - start + HOUR - 1) / HOUR).clamp(1, MOST_HOURS);
    (0..count)
        .map(|at| {
            let from = start + at * HOUR;
            let mut shares: Vec<Share> = Vec::new();
            for stretch in &stretches {
                let overlap = stretch.to.min(from + HOUR) - stretch.from.max(from);
                if overlap <= 0 {
                    continue;
                }
                let part = overlap as f32 / HOUR as f32;
                match shares.iter_mut().find(|s| s.agent == stretch.agent) {
                    Some(share) => share.part += part,
                    None => shares.push(Share {
                        agent: stretch.agent.clone(),
                        part,
                    }),
                }
            }
            let total: f32 = shares.iter().map(|s| s.part).sum();
            if total > 1.0 {
                for share in &mut shares {
                    share.part /= total;
                }
            }
            Hour {
                starts: from,
                shares,
            }
        })
        .collect()
}

/// The agents that worked, in the order they first did.
pub fn agents(run: &Run) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for stretch in run.worked.iter().filter(|w| !w.waited) {
        if !found.contains(&stretch.agent) {
            found.push(stretch.agent.clone());
        }
    }
    found
}
