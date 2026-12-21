//! Parses CSV and JSON files used for collection iterations.

use serde_json::Value;
use std::collections::HashSet;

/// Parses CSV or JSON rows for repeated collection requests.
pub fn parse_data(
    text: &str,
    json_format: bool,
) -> Result<Vec<std::collections::BTreeMap<String, String>>, String> {
    if json_format {
        let value: Value = serde_json::from_str(text)
            .map_err(|_| "Runner JSON could not be parsed.".to_owned())?;
        let rows = value
            .as_array()
            .ok_or_else(|| "Runner JSON must be an array of objects.".to_owned())?;
        return rows
            .iter()
            .map(|row| {
                let object = row
                    .as_object()
                    .ok_or_else(|| "Runner JSON rows must be objects.".to_owned())?;
                Ok(object
                    .iter()
                    .map(|(key, value)| {
                        (
                            key.clone(),
                            value
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| value.to_string()),
                        )
                    })
                    .collect())
            })
            .collect();
    }
    let mut rows = Vec::<Vec<String>>::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let chars: Vec<char> = text.trim_start_matches('\u{feff}').chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '"' {
            if quoted && chars.get(index + 1) == Some(&'"') {
                field.push('"');
                index += 1;
            } else {
                quoted = !quoted;
            }
        } else if !quoted && (ch == ',' || ch == '\n' || ch == '\r') {
            row.push(std::mem::take(&mut field));
            if ch != ',' {
                if row.iter().any(|item| !item.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                if ch == '\r' && chars.get(index + 1) == Some(&'\n') {
                    index += 1;
                }
            }
        } else {
            field.push(ch);
        }
        index += 1;
    }
    if quoted {
        return Err("Runner CSV contains an unterminated quoted field.".into());
    }
    row.push(field);
    if row.iter().any(|item| !item.is_empty()) {
        rows.push(row);
    }
    let headers = rows.first().cloned().unwrap_or_default();
    if headers.iter().collect::<HashSet<_>>().len() != headers.len() {
        return Err("Runner CSV contains duplicate column names.".into());
    }
    Ok(rows
        .into_iter()
        .skip(1)
        .map(|values| {
            headers
                .iter()
                .enumerate()
                .map(|(i, key)| (key.clone(), values.get(i).cloned().unwrap_or_default()))
                .collect()
        })
        .collect())
}
