//! JSON, date and schedule helpers for the Tools workspace.

use super::ToolsState;

/// Formats, minifies, or compares JSON text.
pub(super) fn json_tools(left: &str, right: &str, operation: &str) -> Result<String, String> {
    if left.trim().is_empty() {
        return Ok("Paste JSON to format or compare.".into());
    }
    let value: serde_json::Value =
        serde_json::from_str(left).map_err(|error| format!("Invalid JSON: {error}"))?;
    match operation {
        "minify" => serde_json::to_string(&value).map_err(|error| error.to_string()),
        "compare" => {
            let other: serde_json::Value = serde_json::from_str(right)
                .map_err(|error| format!("Modified JSON is invalid: {error}"))?;
            Ok(if value == other {
                "The two documents are the same."
            } else {
                "The JSON values differ."
            }
            .into())
        }
        _ => serde_json::to_string_pretty(&value).map_err(|error| error.to_string()),
    }
}

/// Computes timestamp, cron, or the Tools crypto fallback result.
pub(super) fn converter_tools(
    state: &ToolsState,
    input: &str,
    operation: &str,
) -> Result<String, String> {
    match operation {
        "timestamp" => dawsha_devtools::parse_timestamp(input, chrono::Utc::now().timestamp_millis()).map(|time| format!(
            "ISO 8601  {}\nUTC        {}\nLocal      {}\nRelative   {}\nUnix sec   {}\nUnix ms    {}",
            time.iso, time.utc, time.local, time.relative, time.seconds, time.ms
        )),
        "cron" => dawsha_devtools::describe_cron(input, chrono::Utc::now().timestamp_millis(), 5).map(|cron| {
            format!("{}\nUpcoming UTC runs\n{}", cron.description, cron.runs_ms.iter().map(|ms| ms.to_string()).collect::<Vec<_>>().join("\n"))
        }),
        _ => super::crypto::crypto_tools(state, input, ""),
    }
}

/// Returns pretty JSON, or a short readable fallback if serialization fails.
pub(super) fn pretty(value: &serde_json::Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "Could not format JSON.".into())
}
