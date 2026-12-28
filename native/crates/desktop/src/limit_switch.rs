//! Which agent takes over when one reaches its usage limit: the person's order, its saved form and the rules that hold a
//! switch back. Nothing here starts, stops or types anything.

use dawsha_orchestrator::Agent;
use serde_json::{json, Value};

/// One agent and model the order can hold. A Codex model is found in the catalog by its family word.
pub struct Known {
    pub id: &'static str,
    pub kind: &'static str,
    pub model: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    /// The kind of work, as the dialog says it.
    pub does: &'static str,
    /// Whether it takes normal and hard tasks too, not only small ones.
    pub everything: bool,
}

const fn known(
    id: &'static str,
    kind: &'static str,
    model: &'static str,
    (name, short): (&'static str, &'static str),
    does: &'static str,
    everything: bool,
) -> Known {
    Known {
        id,
        kind,
        model,
        name,
        short,
        does,
        everything,
    }
}

pub static KNOWN: [Known; 4] = [
    known(
        "codex:luna",
        "codex",
        "luna",
        ("Codex Luna", "Luna"),
        "Small tasks",
        false,
    ),
    known(
        "claude:sonnet",
        "claude",
        "sonnet",
        ("Claude Sonnet", "Sonnet"),
        "Everything",
        true,
    ),
    known(
        "claude:haiku",
        "claude",
        "haiku",
        ("Claude Haiku", "Haiku"),
        "Small tasks",
        false,
    ),
    known(
        "codex:astra",
        "codex",
        "astra",
        ("Codex Astra", "Astra"),
        "Uses the most",
        true,
    ),
];

/// One place of the order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// The place in [`KNOWN`].
    pub known: usize,
    pub on: bool,
}

impl Item {
    pub fn about(self) -> &'static Known {
        &KNOWN[self.known]
    }
}

/// What happens to a helper's or an Orchestrator task at a limit. Sessions the person started always ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Switch,
    Ask,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitSwitch {
    pub how: How,
    pub order: Vec<Item>,
}

impl Default for LimitSwitch {
    fn default() -> Self {
        Self {
            how: How::Switch,
            order: (0..KNOWN.len())
                .map(|known| Item {
                    known,
                    on: KNOWN[known].model != "astra",
                })
                .collect(),
        }
    }
}

impl LimitSwitch {
    /// Anything damaged reads as "Ask me".
    pub fn parse(value: &Value) -> Self {
        let damaged = Self {
            how: How::Ask,
            ..Self::default()
        };
        let how = match value["how"].as_str() {
            Some("switch") => How::Switch,
            Some("ask") => How::Ask,
            _ => return damaged,
        };
        let Some(entries) = value["order"].as_array() else {
            return damaged;
        };
        let mut order: Vec<Item> = Vec::new();
        for entry in entries {
            let found = KNOWN.iter().position(|k| entry["id"] == k.id);
            let (Some(known), Some(on)) = (found, entry["on"].as_bool()) else {
                return damaged;
            };
            if order.iter().any(|item| item.known == known) {
                return damaged;
            }
            order.push(Item { known, on });
        }
        for known in 0..KNOWN.len() {
            if !order.iter().any(|item| item.known == known) {
                order.push(Item { known, on: false });
            }
        }
        Self { how, order }
    }

    pub fn to_json(&self) -> Value {
        let how = match self.how {
            How::Switch => "switch",
            How::Ask => "ask",
        };
        let order: Vec<Value> = self
            .order
            .iter()
            .map(|item| json!({ "id": item.about().id, "on": item.on }))
            .collect();
        json!({ "how": how, "order": order })
    }

    /// With the entry at `at` one place up or down.
    #[must_use]
    pub fn shifted(&self, at: usize, up: bool) -> Self {
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        let mut next = self.clone();
        if let Some(to) = to.filter(|to| *to < next.order.len() && at < next.order.len()) {
            next.order.swap(at, to);
        }
        next
    }

    #[must_use]
    pub fn switched(&self, at: usize, on: bool) -> Self {
        let mut next = self.clone();
        if let Some(item) = next.order.get_mut(at) {
            item.on = on;
        }
        next
    }

    /// The order with `ids` first, as given; the rest keep their places after them. Nothing is turned on or off.
    pub fn reordered(&self, ids: &[usize]) -> Self {
        let first = ids
            .iter()
            .filter_map(|id| self.order.iter().find(|item| item.known == *id));
        let rest = self.order.iter().filter(|item| !ids.contains(&item.known));
        Self {
            how: self.how,
            order: first.chain(rest).copied().collect(),
        }
    }
}

/// The places in [`KNOWN`] that a list of ids separated by commas names, each once.
pub fn ids_of(words: &str) -> Result<Vec<usize>, String> {
    let mut ids = Vec::new();
    for word in words.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        let at = KNOWN
            .iter()
            .position(|k| k.id == word)
            .ok_or("Use only the ids that limits_order gives.")?;
        if ids.contains(&at) {
            return Err("Name each agent once.".to_owned());
        }
        ids.push(at);
    }
    if ids.is_empty() {
        return Err("Name at least one agent.".to_owned());
    }
    Ok(ids)
}

/// Where `agent` stands in the order, when it is one of it.
fn place_of(order: &[Item], agent: &Agent) -> Option<usize> {
    let model = agent.model.as_deref()?.to_lowercase();
    order.iter().position(|item| {
        let known = item.about();
        known.kind == agent.kind && model.contains(known.model)
    })
}

/// The next one down that is on, has room and can do the work, then from the top. Never one of the limited agent's own
/// kind: its models share the limit.
pub fn choose(
    order: &[Item],
    small: bool,
    from: &Agent,
    room: impl Fn(&Known) -> bool,
) -> Option<&'static Known> {
    let start = place_of(order, from).map_or(0, |at| at + 1);
    (0..order.len())
        .map(|step| order[(start + step) % order.len()])
        .filter(|item| item.on)
        .map(Item::about)
        .find(|known| known.kind != from.kind && (small || known.everything) && room(known))
}

/// What a session shows when its limit is reached.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Facts {
    pub writing: bool,
    /// A permission question, or any other question that waits for the person.
    pub question: bool,
    /// The person has words in it that are not sent.
    pub drafted: bool,
}

/// Whether its work may move now. A question is the person's to answer first.
pub fn may_move(facts: Facts) -> bool {
    !facts.writing && !facts.question && !facts.drafted
}

/// "at 14:20", "tomorrow at 09:00", or with the day.
pub fn moment<Tz: chrono::TimeZone>(at: i64, now: i64, zone: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let local =
        |millis| chrono::DateTime::from_timestamp_millis(millis).map(|t| t.with_timezone(zone));
    let (Some(at), Some(now)) = (local(at), local(now)) else {
        return "later".to_owned();
    };
    let days = (at.date_naive() - now.date_naive()).num_days();
    match days {
        0 => at.format("at %H:%M").to_string(),
        1 => at.format("tomorrow at %H:%M").to_string(),
        _ => at.format("on %a %-d %b at %H:%M").to_string(),
    }
}

/// "and 6 changed files went along", as far as there are any.
pub fn went_along(files: u32) -> String {
    match files {
        0 => "Its notes and plan went along.".to_owned(),
        1 => "Its notes, plan and 1 changed file went along.".to_owned(),
        files => format!("Its notes, plan and {files} changed files went along."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(kind: &str, model: &str) -> Agent {
        Agent {
            kind: kind.to_owned(),
            model: Some(model.to_owned()),
        }
    }

    #[test]
    fn the_next_one_has_room_is_on_and_can_do_the_work() {
        let order = LimitSwitch::default().order;
        let pick = |small, from: &Agent, room: fn(&Known) -> bool| {
            choose(&order, small, from, room).map(|k| k.id)
        };
        let all: fn(&Known) -> bool = |_| true;
        let luna = agent("codex", "gpt-6-luna");
        assert_eq!(pick(true, &luna, all), Some("claude:sonnet"));
        assert_eq!(
            pick(true, &luna, |k| k.id != "claude:sonnet"),
            Some("claude:haiku")
        );
        // A normal task never goes to a small-tasks entry, nor to one that is off or of the limited kind.
        assert_eq!(pick(false, &luna, |k| k.id != "claude:sonnet"), None);
        assert_eq!(pick(false, &agent("claude", "sonnet"), all), None);
        assert_eq!(
            pick(true, &agent("claude", "haiku"), all),
            Some("codex:luna")
        );
        assert_eq!(pick(true, &luna, |_| false), None);
    }

    #[test]
    fn a_question_or_writing_holds_the_switch() {
        assert!(may_move(Facts::default()));
        for facts in [
            Facts {
                writing: true,
                ..Facts::default()
            },
            Facts {
                question: true,
                ..Facts::default()
            },
            Facts {
                drafted: true,
                ..Facts::default()
            },
        ] {
            assert!(!may_move(facts), "{facts:?}");
        }
    }

    #[test]
    fn damaged_settings_read_as_ask_me() {
        let kept = LimitSwitch::default();
        assert_eq!(LimitSwitch::parse(&kept.to_json()), kept);
        for bad in [
            json!(true),
            json!({ "how": "auto", "order": [] }),
            json!({ "how": "switch" }),
            json!({ "how": "switch", "order": [{ "id": "codex:other", "on": true }] }),
        ] {
            assert_eq!(LimitSwitch::parse(&bad).how, How::Ask, "{bad}");
        }
    }
}
