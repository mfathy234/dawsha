//! Azure changed files as diff patches: each file's content at the merge base and the source head, capped in count and size.

use crate::azure::{AzureProvider, MAX_DIFF_FILES, MAX_FILE_BYTES, MAX_ITEM_RESPONSE_BYTES};
use crate::azure_types::{AzurePr, FetchError, Page, Scope};
use crate::diff::text_patch;
use crate::model::ReviewFile;
use crate::provider::{encode_component as encode, DevopsError};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IterationRef {
    id: u64,
    common_ref_commit: Option<crate::azure_types::CommitRef>,
}

#[derive(Debug, Deserialize)]
struct ChangeItem {
    path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    item: ChangeItem,
    original_path: Option<String>,
    change_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangesPage {
    change_entries: Vec<Change>,
    next_skip: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct Blob {
    content: Option<String>,
    content_metadata: Option<BlobMetadata>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlobMetadata {
    is_binary: Option<bool>,
}

/// The text of one side of a file: present, absent (binary, missing or unreadable), or too large to diff.
#[derive(Debug, PartialEq, Eq)]
enum Content {
    Text(String),
    Absent,
    TooLarge,
}

impl AzureProvider<'_> {
    /// The changed files of the latest iteration, as patches. Files past the cap and files too large to diff have no patch.
    pub(crate) fn files(&self, pr: &AzurePr) -> Result<Vec<ReviewFile>, DevopsError> {
        let path = self.pr_path(pr.pull_request_id);
        let iterations: Page<IterationRef> =
            self.api(&format!("{path}/iterations"), "GET", None)?;
        let Some(latest) = iterations.value.last() else {
            return Ok(Vec::new());
        };
        let head = pr
            .last_merge_source_commit
            .as_ref()
            .map(|commit| commit.commit_id.clone());
        let base = latest
            .common_ref_commit
            .as_ref()
            .map(|commit| commit.commit_id.clone())
            .or_else(|| {
                pr.last_merge_target_commit
                    .as_ref()
                    .map(|commit| commit.commit_id.clone())
            });
        let own = self.repo_path();
        let source = match pr
            .fork_source
            .as_ref()
            .and_then(|fork| fork.repository.as_ref())
        {
            Some(repo) => format!("git/repositories/{}", encode(&repo.id)),
            None => own.clone(),
        };
        let mut files = Vec::new();
        let mut skip = 0;
        loop {
            let changes: ChangesPage = self.api(
                &format!(
                    "{path}/iterations/{}/changes?$compareTo=0&$top=100&$skip={skip}",
                    latest.id
                ),
                "GET",
                None,
            )?;
            for change in &changes.change_entries {
                let offset = files.len();
                files.push(self.file_of(
                    change,
                    offset,
                    [&own, &source],
                    [base.as_deref(), head.as_deref()],
                ));
            }
            match changes.next_skip {
                Some(next) if next > skip => skip = next,
                _ => return Ok(files),
            }
        }
    }

    fn file_of(
        &self,
        change: &Change,
        offset: usize,
        repos: [&str; 2],
        commits: [Option<&str>; 2],
    ) -> ReviewFile {
        let file = change.item.path.as_str();
        let path = file.strip_prefix('/').unwrap_or(file).to_owned();
        if offset >= MAX_DIFF_FILES {
            return ReviewFile {
                path,
                patch: String::new(),
                too_large: true,
            };
        }
        let kinds = change.change_type.to_ascii_lowercase();
        let before_path = change.original_path.as_deref().unwrap_or(file);
        let before = if kinds.contains("add") {
            Content::Text(String::new())
        } else {
            self.blob(repos[0], before_path, commits[0])
        };
        let after = if kinds.contains("delete") {
            Content::Text(String::new())
        } else {
            self.blob(repos[1], file, commits[1])
        };
        if before == Content::TooLarge || after == Content::TooLarge {
            return ReviewFile {
                path,
                patch: String::new(),
                too_large: true,
            };
        }
        match (before, after) {
            (Content::Text(before), Content::Text(after)) => ReviewFile {
                path,
                patch: text_patch(&before, &after),
                too_large: false,
            },
            _ => ReviewFile {
                path,
                patch: String::new(),
                too_large: false,
            },
        }
    }

    /// One file's text at a commit. A file over the size limit is TooLarge; anything unreadable is Absent.
    fn blob(&self, repo: &str, file: &str, commit: Option<&str>) -> Content {
        let Some(commit) = commit else {
            return Content::Absent;
        };
        let path = format!(
            "{repo}/items?path={}&includeContent=true&includeContentMetadata=true&versionDescriptor.versionType=commit&versionDescriptor.version={}",
            encode(file),
            encode(commit)
        );
        let fetched: Result<Blob, FetchError> = self.fetch(
            &path,
            "GET",
            None,
            Scope::Project,
            "7.1",
            Some(MAX_ITEM_RESPONSE_BYTES),
        );
        match fetched {
            Err(FetchError::TooLarge) => Content::TooLarge,
            Err(FetchError::Failed(_)) => Content::Absent,
            Ok(blob) => match blob.content {
                Some(content)
                    if !blob
                        .content_metadata
                        .as_ref()
                        .is_some_and(|meta| meta.is_binary == Some(true)) =>
                {
                    if content.len() > MAX_FILE_BYTES {
                        Content::TooLarge
                    } else {
                        Content::Text(content)
                    }
                }
                _ => Content::Absent,
            },
        }
    }
}
