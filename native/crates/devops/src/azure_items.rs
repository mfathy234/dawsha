//! Azure work items: WIQL queries for mine and the board, batch reads, and the HTML-to-text conversion of descriptions.

use crate::azure::AzureProvider;
use crate::azure_types::{Identity, Page};
use crate::links::{pull_request_ids_from_relations, Relation};
use crate::model::{BoardScope, WorkItem};
use crate::provider::{encode_component as encode, DevopsError};
use serde::Deserialize;
use serde_json::{json, Map, Value};

const BASE_OPEN: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @Project AND [System.AssignedTo] = @Me AND [System.State] NOT IN ('Closed','Done','Removed')";
const BOARD_BASE: &str = "SELECT [System.Id] FROM WorkItems WHERE [System.TeamProject] = @Project AND [System.State] NOT IN ('Closed','Done','Removed') AND [System.WorkItemType] NOT IN ('Epic','Feature','Test Case','Test Plan','Test Suite','Shared Steps')";
const BOARD_LIMIT: u32 = 200;

#[derive(Debug, Deserialize)]
struct WiqlId {
    id: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WiqlResult {
    #[serde(default)]
    work_items: Vec<WiqlId>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct AzureItem {
    id: u64,
    #[serde(default)]
    fields: Map<String, Value>,
    #[serde(default)]
    relations: Vec<Relation>,
}

fn field<'a>(item: &'a AzureItem, name: &str) -> Option<&'a str> {
    item.fields.get(name).and_then(Value::as_str)
}

impl AzureProvider<'_> {
    fn wiql(&self, query: &str, top: Option<u32>) -> Result<WiqlResult, DevopsError> {
        let path = match top {
            Some(count) => format!("wit/wiql?$top={count}"),
            None => "wit/wiql".to_owned(),
        };
        self.api(&path, "POST", Some(&json!({ "query": query })))
    }

    fn batch(&self, ids: &[u64], expand: Option<&str>) -> Result<Vec<AzureItem>, DevopsError> {
        let mut body = json!({ "ids": ids });
        if let Some(expand) = expand {
            body["$expand"] = json!(expand);
        }
        let page: Page<AzureItem> = self.api("wit/workitemsbatch", "POST", Some(&body))?;
        Ok(page.value)
    }

    /// My open work items in the current iteration, or in any iteration when the project has no current one.
    pub(crate) fn assigned_work_items(&self) -> Result<Vec<WorkItem>, DevopsError> {
        let current = self.wiql(&format!("{BASE_OPEN} AND [System.IterationPath] = @CurrentIteration ORDER BY [System.ChangedDate] DESC"), Some(100));
        let result = match current {
            Err(error) if error.state == crate::model::AccountState::Unavailable => self.wiql(
                &format!("{BASE_OPEN} ORDER BY [System.ChangedDate] DESC"),
                Some(100),
            )?,
            other => other?,
        };
        if result.work_items.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<u64> = result.work_items.iter().map(|item| item.id).collect();
        let batch = self.batch(&ids, None)?;
        Ok(ids
            .iter()
            .filter_map(|id| batch.iter().find(|item| item.id == *id))
            .map(|item| self.item(item, true))
            .collect())
    }

    /// Everyone's open work items for the board, without descriptions, with the pull requests each one links to.
    pub(crate) fn board_items(&self, scope: BoardScope) -> Result<Vec<WorkItem>, DevopsError> {
        let user = self.user()?;
        let sprint = match scope {
            BoardScope::Sprint => " AND [System.IterationPath] = @CurrentIteration",
            BoardScope::Open => "",
        };
        let result = self.wiql(
            &format!("{BOARD_BASE}{sprint} ORDER BY [System.ChangedDate] DESC"),
            Some(BOARD_LIMIT),
        )?;
        if result.work_items.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<u64> = result.work_items.iter().map(|item| item.id).collect();
        let batch = self.batch(&ids, Some("relations"))?;
        Ok(batch
            .iter()
            .map(|item| {
                let (assigned_to, mine) = assignee_of(item, &user);
                WorkItem {
                    pull_requests: pull_request_ids_from_relations(&item.relations),
                    assigned_to: Some(assigned_to),
                    mine: Some(mine),
                    ..self.item(item, false)
                }
            })
            .collect())
    }

    /// One work item with its description and acceptance criteria as plain text.
    pub(crate) fn work_item(&self, id: u64) -> Result<WorkItem, DevopsError> {
        let item: AzureItem = self.api(&format!("wit/workitems/{id}"), "GET", None)?;
        Ok(self.item(&item, true))
    }

    fn item(&self, item: &AzureItem, with_text: bool) -> WorkItem {
        let text = |name: &str| {
            if with_text {
                plain_text(field(item, name).unwrap_or(""))
            } else {
                String::new()
            }
        };
        WorkItem {
            id: item.id,
            title: field(item, "System.Title").unwrap_or("").to_owned(),
            state: field(item, "System.State").unwrap_or("").to_owned(),
            iteration: field(item, "System.IterationPath").map(str::to_owned),
            item_type: field(item, "System.WorkItemType").map(str::to_owned),
            url: Some(format!(
                "https://dev.azure.com/{}/{}/_workitems/edit/{}",
                encode(&self.remote.org),
                encode(&self.remote.project),
                item.id
            )),
            description: text("System.Description"),
            criteria: text("Microsoft.VSTS.Common.AcceptanceCriteria"),
            ..WorkItem::default()
        }
    }
}

/// The assignee's display name, and whether it is me. A plain-text assignee has its trailing e-mail address removed.
fn assignee_of(item: &AzureItem, user: &Identity) -> (String, bool) {
    match item.fields.get("System.AssignedTo") {
        Some(Value::Object(person)) => {
            let name = person
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let is_me = person.get("id").and_then(Value::as_str) == Some(user.id.as_str());
            (name, is_me)
        }
        Some(Value::String(text)) => (strip_address(text), false),
        _ => (String::new(), false),
    }
}

/// Removes a trailing `<address>` from a name such as "Sam Lee <sam@example.com>".
fn strip_address(text: &str) -> String {
    if let Some((before, after)) = text.rsplit_once('<') {
        if let Some(address) = after.strip_suffix('>') {
            if !address.contains('>') {
                return before.trim_end().to_owned();
            }
        }
    }
    text.to_owned()
}

const ENTITIES: [(&str, &str); 7] = [
    ("&nbsp;", " "),
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&quot;", "\""),
    ("&apos;", "'"),
    ("&amp;", "&"),
    ("&#39;", "'"),
];

/// Turns the HTML Azure stores in descriptions into plain text with line breaks, list dashes and no tags.
pub fn plain_text(html: &str) -> String {
    let untagged = strip_tags(html);
    let decoded = decode_entities(&untagged);
    let lines: Vec<String> = decoded
        .split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    text.trim().to_owned()
}

/// Replaces block tags with line breaks and list items with dashes, and removes every other tag.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let inner = &rest[open + 1..open + close];
        out.push_str(tag_replacement(inner));
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

fn tag_replacement(inner: &str) -> &'static str {
    let lower = inner.to_ascii_lowercase();
    let name_end = lower
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(lower.len());
    let name = &lower[..name_end];
    match lower.as_str() {
        "/p" | "/div" | "/li" | "/tr" | "/h1" | "/h2" | "/h3" | "/h4" | "/h5" | "/h6" => "\n",
        "/td" | "/th" => "  ",
        _ if name == "br" => "\n",
        _ if name == "li" => "- ",
        _ => "",
    }
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        rest = &rest[position..];
        match ENTITIES.iter().find(|(entity, _)| rest.starts_with(entity)) {
            Some((entity, replacement)) => {
                out.push_str(replacement);
                rest = &rest[entity.len()..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
