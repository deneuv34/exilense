use exilense_backend::{
    CatalogItemRecord, GameDataStatus, GameDataStore, HistoryEventRecord, PatchChangelogDetail,
    PatchChangelogSummary, SnapshotRecord, WaystoneModRecord,
};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const GAMEDATA_ENV_VAR: &str = "EXILENSE_GAMEDATA_DB";
pub const GAMEDATA_FILENAME: &str = "gamedata.db";
pub const MISSING_GAMEDATA_ERROR: &str =
    "No local gamedata.db found. Run `bun run gamedata:sync` to sync RePoE PoE 2 data and GGG changelogs.";

const MIN_LIMIT: usize = 1;
const MAX_LIMIT: usize = 200;
const DEFAULT_WAYSTONE_LIMIT: usize = 200;
const DEFAULT_CATALOG_LIMIT: usize = 50;
const DEFAULT_HISTORY_LIMIT: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDataSummaryResponse {
    pub available: bool,
    pub db_path: Option<String>,
    pub error: Option<String>,
    pub status: Option<GameDataStatus>,
}

pub struct GameDataManager {
    store: Option<GameDataStore>,
    db_path: Option<PathBuf>,
    last_error: Option<String>,
    candidate_paths: Vec<PathBuf>,
}

impl GameDataManager {
    pub fn resolve_candidates(
        app_data_dir: Option<&Path>,
        app_local_data_dir: Option<&Path>,
        resource_dir: Option<&Path>,
        exe_dir: Option<&Path>,
        cwd: Option<&Path>,
    ) -> Vec<PathBuf> {
        Self::resolve_candidates_with_env(
            std::env::var_os(GAMEDATA_ENV_VAR),
            app_data_dir,
            app_local_data_dir,
            resource_dir,
            exe_dir,
            cwd,
        )
    }

    fn resolve_candidates_with_env(
        env_override: Option<OsString>,
        app_data_dir: Option<&Path>,
        app_local_data_dir: Option<&Path>,
        resource_dir: Option<&Path>,
        exe_dir: Option<&Path>,
        cwd: Option<&Path>,
    ) -> Vec<PathBuf> {
        let mut candidates = Vec::new();
        let mut push_unique = |path: PathBuf| {
            if !path.as_os_str().is_empty() && !candidates.contains(&path) {
                candidates.push(path);
            }
        };

        if let Some(raw) = env_override {
            let path = PathBuf::from(raw);
            if !path.as_os_str().is_empty() {
                push_unique(path);
            }
        }
        if let Some(dir) = app_local_data_dir {
            push_unique(dir.join(GAMEDATA_FILENAME));
        }
        if let Some(dir) = app_data_dir {
            push_unique(dir.join(GAMEDATA_FILENAME));
        }
        if let Some(dir) = resource_dir {
            push_unique(dir.join(GAMEDATA_FILENAME));
        }
        if let Some(dir) = exe_dir {
            push_unique(dir.join(GAMEDATA_FILENAME));
        }
        if let Some(dir) = cwd {
            push_unique(dir.join("data").join(GAMEDATA_FILENAME));
            push_unique(dir.join("..").join("data").join(GAMEDATA_FILENAME));
        }

        candidates
    }

    pub fn open(candidates: Vec<PathBuf>) -> Self {
        let mut manager = Self {
            store: None,
            db_path: None,
            last_error: None,
            candidate_paths: candidates,
        };
        let initial_candidates = manager.candidate_paths.clone();
        manager.open_from_candidates(&initial_candidates);
        manager
    }

    pub fn reload(&mut self) -> GameDataSummaryResponse {
        self.reload_with_env(std::env::var_os(GAMEDATA_ENV_VAR))
    }

    fn reload_with_env(&mut self, env_override: Option<OsString>) -> GameDataSummaryResponse {
        self.store = None;
        self.db_path = None;
        self.last_error = None;

        let mut scan_paths = Vec::with_capacity(self.candidate_paths.len() + 1);
        if let Some(raw) = env_override {
            let path = PathBuf::from(raw);
            if !path.as_os_str().is_empty() {
                scan_paths.push(path);
            }
        }
        for path in &self.candidate_paths {
            if !scan_paths.contains(path) {
                scan_paths.push(path.clone());
            }
        }

        self.open_from_candidates(&scan_paths);
        self.summary()
    }

    fn open_from_candidates(&mut self, candidates: &[PathBuf]) {
        let mut first_failure: Option<(PathBuf, String)> = None;

        for path in candidates {
            if !path.is_file() {
                continue;
            }
            match GameDataStore::open_read_only(path).and_then(|store| {
                store.status()?;
                Ok(store)
            }) {
                Ok(store) => {
                    self.store = Some(store);
                    self.db_path = Some(path.clone());
                    self.last_error = None;
                    return;
                }
                Err(err) => {
                    if first_failure.is_none() {
                        first_failure = Some((
                            path.clone(),
                            format!("Failed to open {}: {err}", path.display()),
                        ));
                    }
                }
            }
        }

        self.store = None;
        if let Some((failed_path, message)) = first_failure {
            self.db_path = Some(failed_path);
            self.last_error = Some(message);
        } else {
            self.db_path = None;
            self.last_error = Some(MISSING_GAMEDATA_ERROR.to_string());
        }
    }

    pub fn summary(&self) -> GameDataSummaryResponse {
        let db_path = self.db_path.as_ref().map(|p| p.display().to_string());
        match &self.store {
            Some(store) => match store.status() {
                Ok(status) => GameDataSummaryResponse {
                    available: true,
                    db_path,
                    error: None,
                    status: Some(status),
                },
                Err(err) => GameDataSummaryResponse {
                    available: false,
                    db_path,
                    error: Some(err.to_string()),
                    status: None,
                },
            },
            None => GameDataSummaryResponse {
                available: false,
                db_path,
                error: self.last_error.clone(),
                status: None,
            },
        }
    }

    pub fn list_waystone_mods(
        &self,
        search: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<WaystoneModRecord>, String> {
        let Some(store) = &self.store else {
            return Ok(Vec::new());
        };
        let clamped = clamp_limit(limit, DEFAULT_WAYSTONE_LIMIT);
        store
            .list_waystone_mods(search, clamped)
            .map_err(|err| err.to_string())
    }

    pub fn search_catalog(
        &self,
        entity_type: Option<&str>,
        query: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<CatalogItemRecord>, String> {
        let Some(store) = &self.store else {
            return Ok(Vec::new());
        };
        let clamped = clamp_limit(limit, DEFAULT_CATALOG_LIMIT);
        store
            .search_catalog(entity_type, query, clamped)
            .map_err(|err| err.to_string())
    }

    pub fn list_snapshots(&self) -> Result<Vec<SnapshotRecord>, String> {
        let Some(store) = &self.store else {
            return Ok(Vec::new());
        };
        store.list_snapshots().map_err(|err| err.to_string())
    }

    pub fn list_history(
        &self,
        game_version: Option<&str>,
        entity_type: Option<&str>,
        change_type: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<HistoryEventRecord>, String> {
        let Some(store) = &self.store else {
            return Ok(Vec::new());
        };
        let clamped = clamp_limit(limit, DEFAULT_HISTORY_LIMIT);
        store
            .list_history(game_version, entity_type, change_type, clamped)
            .map_err(|err| err.to_string())
    }

    pub fn list_changelogs(&self) -> Result<Vec<PatchChangelogSummary>, String> {
        let Some(store) = &self.store else {
            return Ok(Vec::new());
        };
        store.list_changelogs().map_err(|err| err.to_string())
    }

    pub fn get_changelog(&self, patch_version: &str) -> Result<Option<PatchChangelogDetail>, String> {
        let Some(store) = &self.store else {
            return Ok(None);
        };
        store
            .get_changelog(patch_version)
            .map_err(|err| err.to_string())
    }
}

fn clamp_limit(limit: Option<usize>, default_limit: usize) -> usize {
    limit.unwrap_or(default_limit).clamp(MIN_LIMIT, MAX_LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use exilense_backend::{
        BaseItemInput, BuffInput, ItemClassInput, ModInput, ModSpawnWeightInput, ModStatInput,
        PatchChangelogInput, PatchChangelogItemInput, SkillGemInput, SnapshotInput,
        StatTranslationInput, UniqueInput, DEFAULT_SOURCE_REPO,
    };
    use serde_json::{json, Map};
    use tempfile::tempdir;

    fn sample_snapshot(game_version: &str, source_commit: &str, extra_chaos: i64) -> SnapshotInput {
        SnapshotInput {
            game_version: game_version.to_string(),
            source_commit: source_commit.to_string(),
            source_repo: DEFAULT_SOURCE_REPO.to_string(),
            synced_at: Some("2026-12-25T10:00:00Z".to_string()),
            item_classes: vec![ItemClassInput {
                id: "Waystone".to_string(),
                name: "Waystones".to_string(),
                category: "Endgame".to_string(),
            }],
            mods: vec![ModInput {
                id: "MapMonsterExtraChaos".to_string(),
                domain: "area".to_string(),
                generation_type: "prefix".to_string(),
                name: "of Chaos".to_string(),
                required_level: 65,
                groups: vec!["MapMonsterAddedDamage".to_string()],
                is_waystone: true,
                stats: vec![ModStatInput {
                    stat_id: "map_monsters_damage_to_add_as_chaos_%".to_string(),
                    min_val: extra_chaos,
                    max_val: extra_chaos + 10,
                }],
                spawn_weights: vec![ModSpawnWeightInput {
                    tag: "waystone".to_string(),
                    weight: 1000,
                }],
            }],
            stat_translations: vec![StatTranslationInput {
                source_file: "map_stat_descriptions.json".to_string(),
                stat_ids: vec!["map_monsters_damage_to_add_as_chaos_%".to_string()],
                template_raw: "Monsters gain {0}% of Damage as Extra Chaos Damage".to_string(),
                template_plain: "Monsters gain #% of Damage as Extra Chaos Damage".to_string(),
                trade_stat_id: None,
                conditions: json!([]),
                handlers: json!([]),
            }],
            base_items: vec![BaseItemInput {
                id: "Metadata/Items/Maps/WaystoneT15".to_string(),
                name: "Waystone (Tier 15)".to_string(),
                item_class: "Waystone".to_string(),
                domain: "item".to_string(),
                drop_level: 79,
                release_state: "released".to_string(),
                tags: vec!["waystone".to_string()],
                implicits: vec![],
                properties: Map::new(),
            }],
            uniques: vec![UniqueInput {
                id: "UniqueAstramentis".to_string(),
                name: "Astramentis".to_string(),
                item_class: "Amulet".to_string(),
                is_alternate_art: false,
            }],
            skill_gems: vec![SkillGemInput {
                id: "Metadata/Items/Gem/SkillGemSpark".to_string(),
                display_name: "Spark".to_string(),
                gem_type: "Active".to_string(),
                color: "Intelligence".to_string(),
                crafting_level: 1,
                release_state: "released".to_string(),
                grants_skills: vec!["SparkPlayer".to_string()],
            }],
            buffs: vec![BuffInput {
                id: "chill".to_string(),
                name: "Chilled".to_string(),
                category: "Debuff".to_string(),
                description_plain: "Slows action speed.".to_string(),
                invisible: false,
                removable: true,
                stats: json!(["action_speed_-%"]),
            }],
        }
    }

    fn populate_db(path: &Path) {
        let mut store = GameDataStore::open_read_write(path).expect("open rw store");
        store
            .ingest_snapshot(&sample_snapshot("1.0.0", "commit-1", 25))
            .expect("ingest snapshot 1");
        store
            .ingest_snapshot(&sample_snapshot("1.0.1", "commit-2", 35))
            .expect("ingest snapshot 2");
        store
            .upsert_changelog(&PatchChangelogInput {
                patch_version: "1.0.1".to_string(),
                title: "Path of Exile 2 Patch 1.0.1".to_string(),
                released_at: Some("December 23, 2026".to_string()),
                source: "poe2wiki".to_string(),
                source_url: "https://pathofexile2.com/community/post/24252".to_string(),
                body_markdown: "## Endgame\n- Adjusted Astramentis drop weight.".to_string(),
                fetched_at: Some("2026-12-25T10:05:00Z".to_string()),
                items: vec![PatchChangelogItemInput {
                    section: "Endgame".to_string(),
                    entry_text: "Adjusted Astramentis drop weight.".to_string(),
                    linked_entity_type: Some("unique".to_string()),
                    linked_entity_id: Some("UniqueAstramentis".to_string()),
                }],
            })
            .expect("upsert changelog");
    }

    #[test]
    fn missing_db_returns_unavailable_gracefully() {
        let dir = tempdir().expect("tempdir");
        let missing = dir.path().join("gamedata.db");
        let manager = GameDataManager::open(vec![missing]);

        let summary = manager.summary();
        assert!(!summary.available);
        assert!(summary.db_path.is_none());
        assert!(summary.status.is_none());
        assert_eq!(summary.error.as_deref(), Some(MISSING_GAMEDATA_ERROR));

        assert!(manager.list_waystone_mods(None, None).unwrap().is_empty());
        assert!(manager.search_catalog(None, None, None).unwrap().is_empty());
        assert!(manager.list_snapshots().unwrap().is_empty());
        assert!(manager
            .list_history(None, None, None, None)
            .unwrap()
            .is_empty());
        assert!(manager.list_changelogs().unwrap().is_empty());
        assert!(manager.get_changelog("1.0.1").unwrap().is_none());
    }

    #[test]
    fn resolve_candidates_orders_and_deduplicates_paths() {
        let root = tempdir().expect("tempdir");
        let env_db = root.path().join("custom.db");
        let local_dir = root.path().join("local");
        let app_dir = root.path().join("roaming");
        let res_dir = root.path().join("res");
        let exe_dir = root.path().join("exe");
        let cwd_dir = root.path().join("cwd");

        let candidates = GameDataManager::resolve_candidates_with_env(
            Some(env_db.as_os_str().to_os_string()),
            Some(&app_dir),
            Some(&local_dir),
            Some(&res_dir),
            Some(&exe_dir),
            Some(&cwd_dir),
        );

        assert_eq!(
            candidates,
            vec![
                env_db,
                local_dir.join(GAMEDATA_FILENAME),
                app_dir.join(GAMEDATA_FILENAME),
                res_dir.join(GAMEDATA_FILENAME),
                exe_dir.join(GAMEDATA_FILENAME),
                cwd_dir.join("data").join(GAMEDATA_FILENAME),
                cwd_dir.join("..").join("data").join(GAMEDATA_FILENAME),
            ]
        );

        let deduped = GameDataManager::resolve_candidates_with_env(
            None,
            Some(&local_dir),
            Some(&local_dir),
            None,
            None,
            None,
        );
        assert_eq!(deduped, vec![local_dir.join(GAMEDATA_FILENAME)]);
    }

    #[test]
    fn opens_populated_db_queries_all_views_and_reloads_new_file() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("gamedata.db");

        let mut manager = GameDataManager::open(vec![db_path.clone()]);
        assert!(!manager.summary().available);

        populate_db(&db_path);

        let reloaded = manager.reload_with_env(None);
        assert!(reloaded.available);
        assert_eq!(reloaded.db_path.as_deref(), Some(db_path.to_string_lossy().as_ref()));
        assert!(reloaded.error.is_none());

        let status = reloaded.status.expect("status");
        assert_eq!(status.game_version.as_deref(), Some("1.0.1"));
        assert_eq!(status.snapshot_count, 2);
        assert_eq!(status.changelog_count, 1);
        assert_eq!(status.active_waystone_mods, 1);
        assert_eq!(status.active_uniques, 1);
        assert_eq!(status.history_event_count, 1);

        let mods = manager
            .list_waystone_mods(Some("chaos"), Some(500))
            .expect("list waystone mods");
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].id, "MapMonsterExtraChaos");
        assert_eq!(mods[0].stats[0].min, 35);
        assert_eq!(mods[0].stats[0].max, 45);
        assert_eq!(
            mods[0].stats[0].template_plain.as_deref(),
            Some("Monsters gain #% of Damage as Extra Chaos Damage")
        );

        let catalog = manager
            .search_catalog(Some("unique"), Some("Astra"), Some(10))
            .expect("search catalog");
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].name, "Astramentis");

        let snapshots = manager.list_snapshots().expect("snapshots");
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].game_version, "1.0.1");

        let history = manager
            .list_history(Some("1.0.1"), Some("mod"), Some("modified"), Some(10))
            .expect("history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].entity_id, "MapMonsterExtraChaos");

        let changelogs = manager.list_changelogs().expect("changelogs");
        assert_eq!(changelogs.len(), 1);
        assert_eq!(changelogs[0].patch_version, "1.0.1");

        let detail = manager
            .get_changelog("1.0.1")
            .expect("changelog detail")
            .expect("patch exists");
        assert_eq!(detail.items.len(), 1);
        assert_eq!(detail.items[0].linked_entity_type.as_deref(), Some("unique"));
        assert_eq!(detail.revisions.len(), 1);
    }
}
