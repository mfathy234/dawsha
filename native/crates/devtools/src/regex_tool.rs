//! Regex evaluation with bounded output, match groups, and JavaScript-style flags.

use rquickjs::{Context, Exception, Runtime};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TIME_LIMIT: Duration = Duration::from_millis(500);
const MEMORY_LIMIT: usize = 48 * 1024 * 1024;
const REGEX_SCRIPT: &str = r#"(() => {
  const pattern = globalThis.__dawshaPattern;
  const flags = globalThis.__dawshaFlags;
  const input = globalThis.__dawshaInput;
  const replacement = globalThis.__dawshaReplacement;
  const replaceEnabled = globalThis.__dawshaReplaceEnabled;
  const regex = new RegExp(pattern, flags);
  const matches = [];
  let truncated = false;

  if (pattern !== '') {
    if (!regex.global) {
      const match = regex.exec(input);
      if (match) matches.push(matchValue(match, 0));
    } else {
      while (matches.length < 500) {
        const match = regex.exec(input);
        if (match === null) break;
        matches.push(matchValue(match, matches.length));
        if (match[0].length === 0) {
          if (regex.lastIndex >= input.length) break;
          const point = input.codePointAt(regex.lastIndex) ?? 0;
          regex.lastIndex += (regex.unicode || regex.unicodeSets) && point > 0xffff ? 2 : 1;
        }
      }
      if (matches.length === 500 && regex.lastIndex <= input.length) {
        truncated = regex.exec(input) !== null;
      }
    }
  }

  function matchValue(match, index) {
    const named = Object.fromEntries(
      Object.entries(match.groups ?? {}).map(([name, value]) => [name, value ?? null])
    );
    return {
      index,
      start: match.index,
      end: match.index + match[0].length,
      matched: match[0],
      groups: match.slice(1).map(value => value ?? null),
      named_groups: named
    };
  }

  return JSON.stringify({
    matches,
    truncated,
    replaced: replaceEnabled ? (pattern === '' ? input : input.replace(new RegExp(pattern, flags), replacement)) : null
  });
})()"#;

/// A named regex preset shown by the Dawsha 1 Regex tester.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegexPreset {
    /// Stable preset identifier.
    pub id: &'static str,
    /// Button label.
    pub label: &'static str,
    /// Regular expression pattern.
    pub pattern: &'static str,
    /// Initial JavaScript-compatible flags.
    pub flags: &'static str,
    /// Example text loaded with the preset.
    pub sample: &'static str,
}

/// Returns the six presets offered by Dawsha 1's Regex tester.
pub fn regex_presets() -> &'static [RegexPreset] {
    &[
        RegexPreset { id: "email", label: "Email", pattern: r"(?<user>[a-zA-Z0-9._%+-]+)@(?<domain>[a-zA-Z0-9.-]+\.[a-zA-Z]{2,})", flags: "g", sample: "Contact support@dawsha.dev or alice.chen+dev@example.co.uk for access." },
        RegexPreset { id: "uuid", label: "UUID", pattern: r"\b[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\b", flags: "gi", sample: "Request 550e8400-e29b-41d4-a716-446655440000 matched session 123e4567-e89b-12d3-a456-426614174000." },
        RegexPreset { id: "url", label: "URL", pattern: r"https?:\/\/(?<host>[^\s/:?#]+)(?::(?<port>\d+))?(?<path>\/[^\s?#]*)?(?:\?(?<query>[^\s#]*))?", flags: "g", sample: "Fetch https://api.example.com:8443/v2/users?active=true or http://localhost:3000/health" },
        RegexPreset { id: "ipv4", label: "IPv4", pattern: r"\b(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(?:\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}\b", flags: "g", sample: "Allowed: 192.168.1.10, 10.0.0.1, 127.0.0.1. Invalid: 999.10.0.1." },
        RegexPreset { id: "semver", label: "Semver", pattern: r"v?(?<major>0|[1-9]\d*)\.(?<minor>0|[1-9]\d*)\.(?<patch>0|[1-9]\d*)(?:-(?<prerelease>[0-9A-Za-z.-]+))?", flags: "g", sample: "Upgraded from 1.16.3 to v1.16.4-rc.1 (next: 2.0.0)." },
        RegexPreset { id: "iso-date", label: "ISO Date", pattern: r"(?<year>\d{4})-(?<month>0[1-9]|1[0-2])-(?<day>0[1-9]|[12]\d|3[01])(?:T(?<time>\d{2}:\d{2}:\d{2}(?:\.\d+)?)(?:Z|[+-]\d{2}:\d{2})?)?", flags: "g", sample: "Deploy window: 2026-12-17T16:43:05Z until 2026-12-18." },
    ]
}

/// One match and its JavaScript-compatible UTF-16 offsets into the input string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexMatch {
    /// Zero-based match index.
    pub index: usize,
    /// Starting UTF-16 code unit offset, matching JavaScript string indices.
    pub start: usize,
    /// Ending UTF-16 code unit offset, matching JavaScript string indices.
    pub end: usize,
    /// Full matched text.
    pub matched: String,
    /// Captured groups in numeric order.
    pub groups: Vec<Option<String>>,
    /// Captured groups keyed by their names.
    pub named_groups: BTreeMap<String, Option<String>>,
}
/// Regex results, replacement preview, and whether the output hit its cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexEvaluation {
    /// Match details, capped at 500.
    pub matches: Vec<RegexMatch>,
    /// Whether another match existed past the cap.
    pub truncated: bool,
    /// Replacement preview when a replacement string was supplied.
    pub replaced: Option<String>,
}

/// Evaluates a pattern with `g`, `i`, `m`, `s`, and `u` flags, capped at 500 matches.
pub fn evaluate_regex(
    pattern: &str,
    flags: &str,
    input: &str,
    replacement: Option<&str>,
) -> Result<RegexEvaluation, String> {
    let normalized_flags = normalize_flags(flags);
    let started = Instant::now();
    let timeout = Arc::new(AtomicBool::new(false));
    let runtime = Runtime::new().map_err(|_| "The pattern could not be tested here.".to_owned())?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    let handler_timeout = Arc::clone(&timeout);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let is_over_time = started.elapsed() >= TIME_LIMIT;
        if is_over_time {
            handler_timeout.store(true, Ordering::Relaxed);
        }
        is_over_time
    })));
    let context =
        Context::full(&runtime).map_err(|_| "The pattern could not be tested here.".to_owned())?;
    let encoded = context.with(|ctx| {
        let globals = ctx.globals();
        globals
            .set("__dawshaPattern", pattern)
            .map_err(|_| "The pattern could not be tested here.".to_owned())?;
        globals
            .set("__dawshaFlags", normalized_flags.as_str())
            .map_err(|_| "The pattern could not be tested here.".to_owned())?;
        globals
            .set("__dawshaInput", input)
            .map_err(|_| "The pattern could not be tested here.".to_owned())?;
        globals
            .set("__dawshaReplaceEnabled", replacement.is_some())
            .map_err(|_| "The pattern could not be tested here.".to_owned())?;
        globals
            .set("__dawshaReplacement", replacement.unwrap_or(""))
            .map_err(|_| "The pattern could not be tested here.".to_owned())?;
        ctx.eval::<String, _>(REGEX_SCRIPT).map_err(|_| {
            ctx.catch()
                .into_object()
                .and_then(Exception::from_object)
                .and_then(|exception| exception.message())
                .unwrap_or_else(|| "Invalid regular expression.".into())
        })
    });
    let encoded = match encoded {
        Ok(encoded) => encoded,
        Err(_) if timeout.load(Ordering::Relaxed) => return Err("Pattern too slow".into()),
        Err(error) => return Err(error),
    };
    if timeout.load(Ordering::Relaxed) {
        return Err("Pattern too slow".into());
    }
    let value: Value = serde_json::from_str(&encoded)
        .map_err(|_| "The regex result could not be read.".to_owned())?;
    let matches = value
        .get("matches")
        .and_then(Value::as_array)
        .ok_or_else(|| "The regex result did not include matches.".to_owned())?
        .iter()
        .map(decode_match)
        .collect::<Result<Vec<_>, _>>()?;
    let truncated = value
        .get("truncated")
        .and_then(Value::as_bool)
        .ok_or_else(|| "The regex result did not include its match limit.".to_owned())?;
    let replaced = value
        .get("replaced")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(RegexEvaluation {
        matches,
        truncated,
        replaced,
    })
}

fn normalize_flags(flags: &str) -> String {
    let mut normalized = String::new();
    for flag in flags.chars() {
        if !normalized.contains(flag) {
            normalized.push(flag);
        }
    }
    normalized
}

fn decode_match(value: &Value) -> Result<RegexMatch, String> {
    let index = value
        .get("index")
        .and_then(Value::as_u64)
        .and_then(|number| usize::try_from(number).ok())
        .ok_or_else(|| "The regex match had an invalid index.".to_owned())?;
    let start = value
        .get("start")
        .and_then(Value::as_u64)
        .and_then(|number| usize::try_from(number).ok())
        .ok_or_else(|| "The regex match had an invalid start position.".to_owned())?;
    let end = value
        .get("end")
        .and_then(Value::as_u64)
        .and_then(|number| usize::try_from(number).ok())
        .ok_or_else(|| "The regex match had an invalid end position.".to_owned())?;
    let matched = value
        .get("matched")
        .and_then(Value::as_str)
        .ok_or_else(|| "The regex match had no text.".to_owned())?
        .to_owned();
    let groups = value
        .get("groups")
        .and_then(Value::as_array)
        .ok_or_else(|| "The regex match had invalid capture groups.".to_owned())?
        .iter()
        .map(optional_text)
        .collect();
    let named_groups = value
        .get("named_groups")
        .and_then(Value::as_object)
        .ok_or_else(|| "The regex match had invalid named capture groups.".to_owned())?
        .iter()
        .map(|(name, text)| (name.clone(), optional_text(text)))
        .collect::<BTreeMap<_, _>>();
    Ok(RegexMatch {
        index,
        start,
        end,
        matched,
        groups,
        named_groups,
    })
}

fn optional_text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}
