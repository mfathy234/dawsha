//! What the vendors charge per million tokens on their public API. A model is priced only when its exact id is here: a
//! model that is not is shown with its tokens and no price.
//!
//! Sources, read on [`CHECKED`]: platform.claude.com/docs/en/about-claude/pricing and
//! developers.openai.com/api/docs/pricing.

/// The day the prices below were read from the vendors' pricing pages.
pub const CHECKED: &str = "2026-12-28";
/// What one web search costs on the Claude API.
const SEARCH_USD: f64 = 0.01;
/// Claude's price multiplier for a request kept in the US.
const US_FACTOR: f64 = 1.1;
/// Claude's fast mode doubles the input, output and cache prices of the models that offer it.
const FAST_FACTOR: f64 = 2.0;

/// The tokens of one request or of many, split the way they are billed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tokens {
    /// Input that was neither read from nor written to a cache.
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    /// Written to the short cache: 5 minutes on Claude, 30 minutes on OpenAI.
    pub write_short: f64,
    /// Written to the 1 hour cache.
    pub write_long: f64,
}

impl Tokens {
    pub fn add(&mut self, other: &Tokens) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.write_short += other.write_short;
        self.write_long += other.write_long;
    }

    pub fn largest(self, other: Tokens) -> Tokens {
        Tokens {
            input: self.input.max(other.input),
            output: self.output.max(other.output),
            cache_read: self.cache_read.max(other.cache_read),
            write_short: self.write_short.max(other.write_short),
            write_long: self.write_long.max(other.write_long),
        }
    }

    /// The tokens a report counts: everything but cache reads.
    pub fn counted(&self) -> f64 {
        self.input + self.output + self.write_short + self.write_long
    }

    /// The length of the prompt that was sent.
    pub fn prompt(&self) -> f64 {
        self.input + self.cache_read + self.write_short + self.write_long
    }

    pub fn is_empty(&self) -> bool {
        self.counted() + self.cache_read <= 0.0
    }
}

/// How a request was billed, as far as its log says.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tier {
    pub fast: bool,
    pub us: bool,
    /// The prompt was over the model's long-prompt threshold.
    pub long: bool,
}

/// The list prices of one model, in dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Card {
    pub id: &'static str,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub write_short: f64,
    pub write_long: f64,
    /// The prompt length over which prices change, and the factors on input and cache, and on output.
    over: Option<(f64, f64, f64)>,
    fast: bool,
    us: bool,
}

/// A Claude model: the 5 minute cache write is 1.25 and the 1 hour write 2 times the input price.
const fn claude(id: &'static str, input: f64, output: f64, cache_read: f64) -> Card {
    Card {
        id,
        input,
        output,
        cache_read,
        write_short: input * 1.25,
        write_long: input * 2.0,
        over: None,
        fast: false,
        us: true,
    }
}

const fn older(card: Card) -> Card {
    Card { us: false, ..card }
}

const fn faster(card: Card) -> Card {
    Card { fast: true, ..card }
}

/// An OpenAI model. Logs do not say how long a cache write is kept, so the short (30 minute) price stands.
const fn openai(id: &'static str, input: f64, output: f64, cache_read: f64, write: f64) -> Card {
    Card {
        id,
        input,
        output,
        cache_read,
        write_short: write,
        write_long: write,
        over: None,
        fast: false,
        us: false,
    }
}

const fn long_priced(card: Card) -> Card {
    Card {
        over: Some((272_000.0, 2.0, 1.5)),
        ..card
    }
}

const CARDS: &[Card] = &[
    faster(claude("claude-fable-5-2", 8.0, 40.0, 0.2)),
    claude("claude-fable-5-1", 10.0, 50.0, 0.25),
    claude("claude-fable-5", 10.0, 50.0, 1.0),
    faster(claude("claude-opus-5-6", 4.0, 20.0, 0.2)),
    faster(claude("claude-opus-5-5", 4.0, 20.0, 0.2)),
    faster(claude("claude-opus-5", 5.0, 25.0, 0.5)),
    claude("claude-opus-4-8", 5.0, 25.0, 0.5),
    claude("claude-opus-4-7", 5.0, 25.0, 0.5),
    claude("claude-opus-4-6", 5.0, 25.0, 0.5),
    older(claude("claude-opus-4-5", 5.0, 25.0, 0.5)),
    older(claude("claude-opus-4-1", 15.0, 75.0, 1.5)),
    older(claude("claude-opus-4", 15.0, 75.0, 1.5)),
    claude("claude-sonnet-5-6", 2.0, 10.0, 0.1),
    claude("claude-sonnet-5-5", 2.0, 10.0, 0.1),
    claude("claude-sonnet-5", 2.0, 10.0, 0.2),
    claude("claude-sonnet-4-6", 3.0, 15.0, 0.3),
    older(claude("claude-sonnet-4-5", 3.0, 15.0, 0.3)),
    older(claude("claude-sonnet-4", 3.0, 15.0, 0.3)),
    Card {
        over: Some((100_000.0, 5.0, 5.0)),
        ..claude("claude-haiku-5-5", 0.1, 0.5, 0.01)
    },
    older(claude("claude-haiku-4-5", 1.0, 5.0, 0.1)),
    long_priced(openai("gpt-6.3-astra", 8.0, 40.0, 0.4, 10.0)),
    long_priced(openai("gpt-6.2-astra", 8.0, 40.0, 0.4, 10.0)),
    long_priced(openai("gpt-6-astra", 10.0, 50.0, 1.0, 12.5)),
    long_priced(openai("gpt-6.2-sol", 2.0, 10.0, 0.1, 2.5)),
    long_priced(openai("gpt-6.1-sol", 2.0, 10.0, 0.1, 2.5)),
    long_priced(openai("gpt-6-sol", 2.0, 10.0, 0.2, 2.5)),
    long_priced(openai("gpt-6.1-terra", 1.0, 5.0, 0.05, 1.25)),
    long_priced(openai("gpt-6-luna", 0.1, 0.5, 0.01, 0.125)),
    long_priced(openai("gpt-5.6-sol", 5.0, 30.0, 0.5, 6.25)),
    long_priced(openai("gpt-5.6-terra", 2.0, 12.0, 0.2, 2.5)),
    long_priced(openai("gpt-5.6-luna", 0.2, 1.2, 0.02, 0.25)),
    long_priced(openai("gpt-5.5", 5.0, 30.0, 0.5, 5.0)),
    long_priced(openai("gpt-5.4", 2.5, 15.0, 0.25, 2.5)),
    openai("gpt-5.4-mini", 0.75, 4.5, 0.075, 0.75),
    openai("gpt-5.4-nano", 0.2, 1.25, 0.02, 0.2),
    openai("gpt-5.3-codex", 1.75, 14.0, 0.175, 1.75),
    openai("gpt-5.2", 1.75, 14.0, 0.175, 1.75),
    openai("gpt-5.1", 1.25, 10.0, 0.125, 1.25),
];

/// A model id without the release date some logs end it with (`-20251001` or `-2026-03-05`).
pub fn family(model: &str) -> &str {
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = model.rsplitn(4, '-').collect();
    match parts.as_slice() {
        [last, rest @ ..] if last.len() == 8 && digits(last) && !rest.is_empty() => {
            &model[..model.len() - 9]
        }
        [day, month, year, _]
            if (day.len(), month.len(), year.len()) == (2, 2, 4)
                && digits(day)
                && digits(month)
                && digits(year) =>
        {
            &model[..model.len() - 11]
        }
        _ => model,
    }
}

/// The prices of a model; None when it has none here.
pub fn card(model: &str) -> Option<&'static Card> {
    let id = family(model);
    CARDS.iter().find(|card| card.id == id)
}

/// The prompt length over which a model's prices change.
pub fn long_after(model: &str) -> Option<f64> {
    card(model).and_then(|card| card.over).map(|over| over.0)
}

/// What these tokens and web searches would cost on the API; None when the model, or the way it was asked, has no price.
pub fn price(model: &str, tier: Tier, tokens: &Tokens, searches: f64) -> Option<f64> {
    let card = card(model)?;
    if tier.fast && !card.fast {
        return None;
    }
    let (into, out) = match card.over {
        Some((_, into, out)) if tier.long => (into, out),
        _ => (1.0, 1.0),
    };
    let input = tokens.input * card.input
        + tokens.cache_read * card.cache_read
        + tokens.write_short * card.write_short
        + tokens.write_long * card.write_long;
    let mut factor = 1.0;
    if tier.fast {
        factor *= FAST_FACTOR;
    }
    if tier.us && card.us {
        factor *= US_FACTOR;
    }
    let millions = (input * into + tokens.output * card.output * out) / 1_000_000.0;
    Some(millions * factor + searches * SEARCH_USD)
}
