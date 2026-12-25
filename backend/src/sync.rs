use crate::changelog::{fetch_ea_forum_changelogs, fetch_poe2wiki_changelogs};
use crate::error::{BackendError, Result};
use crate::model::{ChangelogUpsertReport, SyncReport};
use crate::query::GameDataStore;
use crate::repoe::{fetch_repoe_snapshot, resolve_github_commit};
use crate::schema::DEFAULT_SOURCE_REPO;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct SyncOptions {
    pub source_repo: String,
    pub git_ref: Option<String>,
    pub history_refs: Vec<String>,
    pub skip_changelogs: bool,
    pub include_ea_forum: bool,
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            source_repo: DEFAULT_SOURCE_REPO.to_string(),
            git_ref: None,
            history_refs: Vec::new(),
            skip_changelogs: false,
            include_ea_forum: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FullSyncOutcome {
    pub snapshots: Vec<SyncReport>,
    pub changelogs: Vec<ChangelogUpsertReport>,
}

pub fn build_http_client() -> Result<reqwest::Client> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("exilense-gamedata/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(60))
        .build()?;
    Ok(client)
}

pub fn validate_sync_sequence(
    resolved_commits: &[String],
    existing_commits: &HashSet<String>,
) -> Result<()> {
    let mut first_unsynced: Option<&str> = None;
    for commit in resolved_commits {
        if existing_commits.contains(commit) {
            if let Some(unsynced) = first_unsynced {
                return Err(BackendError::SnapshotRollback(format!(
                    "unsynced commit '{unsynced}' precedes already-recorded commit '{commit}'; rebuild from a fresh database to backfill older history"
                )));
            }
        } else if first_unsynced.is_none() {
            first_unsynced = Some(commit.as_str());
        }
    }
    Ok(())
}

pub async fn run_sync(db_path: impl AsRef<Path>, options: &SyncOptions) -> Result<FullSyncOutcome> {
    let client = build_http_client()?;
    let mut store = GameDataStore::open_read_write(db_path)?;

    let refs_to_sync = resolve_ref_sequence(options);
    let mut resolved_commits = Vec::with_capacity(refs_to_sync.len());
    for git_ref in &refs_to_sync {
        resolved_commits.push(resolve_github_commit(&client, &options.source_repo, git_ref).await?);
    }

    let existing_commits: HashSet<String> = store
        .list_snapshots()?
        .into_iter()
        .map(|snap| snap.source_commit)
        .collect();
    validate_sync_sequence(&resolved_commits, &existing_commits)?;

    let mut snapshots = Vec::with_capacity(resolved_commits.len());
    for resolved_commit in resolved_commits {
        if let Some(existing) = store.find_sync_report_by_commit(&resolved_commit)? {
            snapshots.push(existing);
            continue;
        }

        let snapshot_input =
            fetch_repoe_snapshot(&client, &options.source_repo, resolved_commit).await?;
        let report = store.ingest_snapshot(&snapshot_input)?;
        snapshots.push(report);
    }

    let mut changelogs = Vec::new();
    if !options.skip_changelogs {
        let wiki_logs = fetch_poe2wiki_changelogs(&client).await?;
        changelogs.extend(store.upsert_changelogs(&wiki_logs)?);

        if options.include_ea_forum {
            let forum_logs = fetch_ea_forum_changelogs(&client).await?;
            changelogs.extend(store.upsert_changelogs(&forum_logs)?);
        }
    }

    store.compact()?;

    Ok(FullSyncOutcome {
        snapshots,
        changelogs,
    })
}

pub const DEFAULT_GIT_REF: &str = "master";

fn resolve_ref_sequence(options: &SyncOptions) -> Vec<String> {
    if options.history_refs.is_empty() {
        return vec![options
            .git_ref
            .clone()
            .unwrap_or_else(|| DEFAULT_GIT_REF.to_string())];
    }

    let mut refs: Vec<String> = options
        .history_refs
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();

    if let Some(git_ref) = options
        .git_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if refs.last().map(String::as_str) != Some(git_ref) {
            refs.push(git_ref.to_string());
        }
    }

    if refs.is_empty() {
        refs.push(DEFAULT_GIT_REF.to_string());
    }
    refs
}
