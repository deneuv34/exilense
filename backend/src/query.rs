use crate::changelog::{compare_patch_versions_desc, upsert_changelog, upsert_changelogs};
use crate::error::Result;
use crate::history::ingest_snapshot;
use crate::model::{
    CatalogItemRecord, ChangeType, ChangelogUpsertReport, EntityType, GameDataStatus,
    HistoryEventRecord, ModStatRange, PatchChangelogDetail, PatchChangelogInput,
    PatchChangelogItemRecord, PatchChangelogSummary, PatchRevisionRecord, SnapshotInput,
    SnapshotRecord, SyncReport, WaystoneModRecord,
};
use crate::schema::{
    compact_database, configure_read_only, configure_read_write, init_schema, read_user_version,
};
use rusqlite::{
    params_from_iter, types::Value as SqlValue, Connection, OpenFlags, OptionalExtension,
};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

pub struct GameDataStore {
    conn: Connection,
}

impl GameDataStore {
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure_read_only(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_read_write(path: impl AsRef<Path>) -> Result<Self> {
        let path_ref = path.as_ref();
        if let Some(parent) = path_ref.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open_with_flags(
            path_ref,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure_read_write(&conn)?;
        init_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        configure_read_write(&conn)?;
        init_schema(&conn)?;
        Ok(Self { conn })
    }

    pub fn find_sync_report_by_commit(&self, source_commit: &str) -> Result<Option<SyncReport>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, game_version, summary_json FROM data_snapshots WHERE source_commit = ?1",
                [source_commit],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        Ok(row.map(|(snapshot_id, game_version, summary_json)| {
            let summary: crate::model::SnapshotSummary =
                serde_json::from_str(&summary_json).unwrap_or_default();
            SyncReport {
                snapshot_id,
                game_version,
                source_commit: source_commit.to_string(),
                already_synced: true,
                is_initial_baseline: summary.is_initial_baseline,
                summary,
            }
        }))
    }

    pub fn has_snapshot_commit(&self, source_commit: &str) -> Result<bool> {
        let exists: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM data_snapshots WHERE source_commit = ?1 LIMIT 1",
                [source_commit],
                |row| row.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }

    pub fn ingest_snapshot(&mut self, snapshot: &SnapshotInput) -> Result<SyncReport> {
        ingest_snapshot(&mut self.conn, snapshot)
    }

    pub fn upsert_changelog(
        &mut self,
        changelog: &PatchChangelogInput,
    ) -> Result<ChangelogUpsertReport> {
        upsert_changelog(&mut self.conn, changelog)
    }

    pub fn upsert_changelogs(
        &mut self,
        changelogs: &[PatchChangelogInput],
    ) -> Result<Vec<ChangelogUpsertReport>> {
        upsert_changelogs(&mut self.conn, changelogs)
    }

    pub fn compact(&self) -> Result<()> {
        compact_database(&self.conn)
    }

    pub fn status(&self) -> Result<GameDataStatus> {
        let schema_version = read_user_version(&self.conn)?;
        let mut meta = HashMap::new();
        {
            let mut stmt = self.conn.prepare("SELECT key, value FROM meta")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (k, v) = row?;
                meta.insert(k, v);
            }
        }

        Ok(GameDataStatus {
            schema_version,
            game_version: meta.remove("game_version"),
            source_commit: meta.remove("source_commit"),
            source_repo: meta.remove("source_repo"),
            last_synced_at: meta.remove("last_synced_at"),
            snapshot_count: self.count_query("SELECT COUNT(*) FROM data_snapshots")?,
            changelog_count: self.count_query("SELECT COUNT(*) FROM patch_changelogs")?,
            active_item_classes: self
                .count_query("SELECT COUNT(*) FROM item_classes WHERE is_active = 1")?,
            active_mods: self.count_query("SELECT COUNT(*) FROM mods WHERE is_active = 1")?,
            active_waystone_mods: self
                .count_query("SELECT COUNT(*) FROM mods WHERE is_waystone = 1 AND is_active = 1")?,
            active_base_items: self
                .count_query("SELECT COUNT(*) FROM base_items WHERE is_active = 1")?,
            active_uniques: self.count_query("SELECT COUNT(*) FROM uniques WHERE is_active = 1")?,
            active_skill_gems: self
                .count_query("SELECT COUNT(*) FROM skill_gems WHERE is_active = 1")?,
            active_buffs: self.count_query("SELECT COUNT(*) FROM buffs WHERE is_active = 1")?,
            stat_translation_count: self.count_query("SELECT COUNT(*) FROM stat_translations")?,
            history_event_count: self.count_query("SELECT COUNT(*) FROM entity_history")?,
        })
    }

    pub fn list_waystone_mods(
        &self,
        search: Option<&str>,
        limit: usize,
    ) -> Result<Vec<WaystoneModRecord>> {
        if limit == 0 {
            return Ok(Vec::new());
        }

        let needle = search
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);

        let translations = self.load_stat_translation_lookup()?;

        let mut stats_by_mod: HashMap<String, Vec<ModStatRange>> = HashMap::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT ms.mod_id, ms.stat_id, ms.min_val, ms.max_val
                 FROM mod_stats ms
                 INNER JOIN mods m ON m.id = ms.mod_id
                 WHERE m.is_waystone = 1 AND m.is_active = 1
                 ORDER BY ms.stat_id, ms.min_val, ms.max_val",
            )?;
            let rows = stmt.query_map([], |row| {
                let mod_id: String = row.get(0)?;
                let stat_id: String = row.get(1)?;
                let min: i64 = row.get(2)?;
                let max: i64 = row.get(3)?;
                Ok((mod_id, stat_id, min, max))
            })?;
            for row in rows {
                let (mod_id, stat_id, min, max) = row?;
                let template_plain = translations.get(&stat_id).map(|(_, text)| text.clone());
                stats_by_mod.entry(mod_id).or_default().push(ModStatRange {
                    stat_id,
                    min,
                    max,
                    template_plain,
                });
            }
        }

        let mut stmt = self.conn.prepare(
            "SELECT id, name, generation_type, required_level, groups_json, first_seen_version, last_seen_version
             FROM mods
             WHERE is_waystone = 1 AND is_active = 1
             ORDER BY generation_type ASC, required_level ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?;

        let mut results = Vec::new();
        for row in rows {
            let (
                id,
                name,
                generation_type,
                required_level,
                groups_json,
                first_seen_version,
                last_seen_version,
            ) = row?;
            let groups: Vec<String> = serde_json::from_str(&groups_json).unwrap_or_default();
            let stats = stats_by_mod.remove(&id).unwrap_or_default();

            if let Some(q) = &needle {
                let matches_mod = id.to_ascii_lowercase().contains(q)
                    || name.to_ascii_lowercase().contains(q)
                    || generation_type.to_ascii_lowercase().contains(q)
                    || stats.iter().any(|s| {
                        s.stat_id.to_ascii_lowercase().contains(q)
                            || s.template_plain
                                .as_deref()
                                .is_some_and(|t| t.to_ascii_lowercase().contains(q))
                    });
                if !matches_mod {
                    continue;
                }
            }

            results.push(WaystoneModRecord {
                id,
                name,
                generation_type,
                required_level,
                groups,
                stats,
                first_seen_version,
                last_seen_version,
            });
            if results.len() >= limit {
                break;
            }
        }

        Ok(results)
    }

    pub fn search_catalog(
        &self,
        entity_type: Option<&str>,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CatalogItemRecord>> {
        if limit == 0 {
            return Ok(Vec::new());
        }

        let target_types: Vec<EntityType> = match entity_type {
            Some(raw) if !raw.trim().is_empty() => vec![EntityType::parse(raw)?],
            _ => EntityType::ALL.to_vec(),
        };

        let normalized_query = query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);
        let like_pattern = normalized_query
            .as_deref()
            .map(|q| format!("%{}%", escape_like(q)));

        let mut results = Vec::new();
        for kind in target_types {
            self.query_catalog_table(kind, like_pattern.as_deref(), limit, &mut results)?;
        }

        if let Some(q) = &normalized_query {
            results.sort_by(|a, b| {
                catalog_rank(&a.name, q)
                    .cmp(&catalog_rank(&b.name, q))
                    .then_with(|| {
                        a.name
                            .to_ascii_lowercase()
                            .cmp(&b.name.to_ascii_lowercase())
                    })
                    .then_with(|| a.id.cmp(&b.id))
            });
        } else {
            results.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
                    .then_with(|| a.id.cmp(&b.id))
            });
        }

        results.truncate(limit);
        Ok(results)
    }

    pub fn list_snapshots(&self) -> Result<Vec<SnapshotRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, game_version, source_commit, synced_at, summary_json
             FROM data_snapshots
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let summary_json: String = row.get(4)?;
            let summary: Value = serde_json::from_str(&summary_json)
                .unwrap_or_else(|_| Value::Object(Default::default()));
            Ok(SnapshotRecord {
                id: row.get(0)?,
                game_version: row.get(1)?,
                source_commit: row.get(2)?,
                synced_at: row.get(3)?,
                summary,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_history(
        &self,
        game_version: Option<&str>,
        entity_type: Option<&str>,
        change_type: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HistoryEventRecord>> {
        if limit == 0 {
            return Ok(Vec::new());
        }

        let mut clauses: Vec<&'static str> = Vec::new();
        let mut bind_values: Vec<SqlValue> = Vec::new();

        if let Some(v) = game_version.map(str::trim).filter(|s| !s.is_empty()) {
            clauses.push("game_version = ?");
            bind_values.push(SqlValue::Text(v.to_string()));
        }
        if let Some(et) = entity_type.map(str::trim).filter(|s| !s.is_empty()) {
            let parsed = EntityType::parse(et)?;
            clauses.push("entity_type = ?");
            bind_values.push(SqlValue::Text(parsed.as_str().to_string()));
        }
        if let Some(ct) = change_type.map(str::trim).filter(|s| !s.is_empty()) {
            let parsed = ChangeType::parse(ct)?;
            clauses.push("change_type = ?");
            bind_values.push(SqlValue::Text(parsed.as_str().to_string()));
        }

        let mut sql = String::from(
            "SELECT id, snapshot_id, game_version, entity_type, entity_id, entity_name,
                    change_type, old_hash, new_hash, diff_json, recorded_at
             FROM entity_history",
        );
        if !clauses.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&clauses.join(" AND "));
        }
        sql.push_str(" ORDER BY id DESC LIMIT ?");
        bind_values.push(SqlValue::Integer(limit as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(bind_values), |row| {
            let diff_json: String = row.get(9)?;
            let diff: Value = serde_json::from_str(&diff_json)
                .unwrap_or_else(|_| Value::Object(Default::default()));
            Ok(HistoryEventRecord {
                id: row.get(0)?,
                snapshot_id: row.get(1)?,
                game_version: row.get(2)?,
                entity_type: row.get(3)?,
                entity_id: row.get(4)?,
                entity_name: row.get(5)?,
                change_type: row.get(6)?,
                old_hash: row.get(7)?,
                new_hash: row.get(8)?,
                diff,
                recorded_at: row.get(10)?,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_changelogs(&self) -> Result<Vec<PatchChangelogSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.patch_version, c.title, c.released_at, c.source, c.source_url,
                    c.content_hash, c.fetched_at,
                    (SELECT COUNT(*) FROM patch_changelog_items i WHERE i.patch_version = c.patch_version) AS item_count,
                    (SELECT COUNT(*) FROM patch_changelog_history h WHERE h.patch_version = c.patch_version) AS revision_count
             FROM patch_changelogs c",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PatchChangelogSummary {
                patch_version: row.get(0)?,
                title: row.get(1)?,
                released_at: row.get(2)?,
                source: row.get(3)?,
                source_url: row.get(4)?,
                content_hash: row.get(5)?,
                fetched_at: row.get(6)?,
                item_count: row.get::<_, i64>(7)? as usize,
                revision_count: row.get::<_, i64>(8)? as usize,
            })
        })?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        out.sort_by(|a, b| compare_patch_versions_desc(&a.patch_version, &b.patch_version));
        Ok(out)
    }

    pub fn get_changelog(&self, patch_version: &str) -> Result<Option<PatchChangelogDetail>> {
        let header: Option<(PatchChangelogSummary, String)> = self
            .conn
            .query_row(
                "SELECT c.patch_version, c.title, c.released_at, c.source, c.source_url,
                        c.content_hash, c.fetched_at, c.body_markdown,
                        (SELECT COUNT(*) FROM patch_changelog_items i WHERE i.patch_version = c.patch_version),
                        (SELECT COUNT(*) FROM patch_changelog_history h WHERE h.patch_version = c.patch_version)
                 FROM patch_changelogs c
                 WHERE c.patch_version = ?1",
                [patch_version],
                |row| {
                    Ok((
                        PatchChangelogSummary {
                            patch_version: row.get(0)?,
                            title: row.get(1)?,
                            released_at: row.get(2)?,
                            source: row.get(3)?,
                            source_url: row.get(4)?,
                            content_hash: row.get(5)?,
                            fetched_at: row.get(6)?,
                            item_count: row.get::<_, i64>(8)? as usize,
                            revision_count: row.get::<_, i64>(9)? as usize,
                        },
                        row.get(7)?,
                    ))
                },
            )
            .optional()?;

        let Some((summary, body_markdown)) = header else {
            return Ok(None);
        };

        let mut items = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, patch_version, section, entry_text, linked_entity_type, linked_entity_id
                 FROM patch_changelog_items
                 WHERE patch_version = ?1
                 ORDER BY id ASC",
            )?;
            let rows = stmt.query_map([patch_version], |row| {
                Ok(PatchChangelogItemRecord {
                    id: row.get(0)?,
                    patch_version: row.get(1)?,
                    section: row.get(2)?,
                    entry_text: row.get(3)?,
                    linked_entity_type: row.get(4)?,
                    linked_entity_id: row.get(5)?,
                })
            })?;
            for row in rows {
                items.push(row?);
            }
        }

        let mut revisions = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, patch_version, content_hash, body_markdown, recorded_at
                 FROM patch_changelog_history
                 WHERE patch_version = ?1
                 ORDER BY id ASC",
            )?;
            let rows = stmt.query_map([patch_version], |row| {
                Ok(PatchRevisionRecord {
                    id: row.get(0)?,
                    patch_version: row.get(1)?,
                    content_hash: row.get(2)?,
                    body_markdown: row.get(3)?,
                    recorded_at: row.get(4)?,
                })
            })?;
            for row in rows {
                revisions.push(row?);
            }
        }

        Ok(Some(PatchChangelogDetail {
            summary,
            body_markdown,
            items,
            revisions,
        }))
    }

    fn count_query(&self, sql: &str) -> Result<usize> {
        let count: i64 = self.conn.query_row(sql, [], |row| row.get(0))?;
        Ok(count as usize)
    }

    fn load_stat_translation_lookup(&self) -> Result<HashMap<String, (u8, String)>> {
        let mut map: HashMap<String, (u8, String)> = HashMap::new();
        let mut stmt = self
            .conn
            .prepare("SELECT source_file, stat_ids_json, template_plain FROM stat_translations")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (source_file, stat_ids_json, template_plain) = row?;
            let prio = translation_file_priority(&source_file);
            let stat_ids: Vec<String> = serde_json::from_str(&stat_ids_json).unwrap_or_default();
            for stat_id in stat_ids {
                match map.get(&stat_id) {
                    Some((existing_prio, _)) if *existing_prio >= prio => {}
                    _ => {
                        map.insert(stat_id, (prio, template_plain.clone()));
                    }
                }
            }
        }
        Ok(map)
    }

    fn query_catalog_table(
        &self,
        kind: EntityType,
        like_pattern: Option<&str>,
        limit: usize,
        out: &mut Vec<CatalogItemRecord>,
    ) -> Result<()> {
        let (sql, params): (&str, Vec<SqlValue>) = match (kind, like_pattern) {
            (EntityType::Unique, Some(pat)) => (
                "SELECT id, name, item_class, CASE WHEN is_alternate_art = 1 THEN 'Alternate Art' ELSE 'Unique' END, first_seen_version, last_seen_version, is_active
                 FROM uniques
                 WHERE is_active = 1 AND (LOWER(name) LIKE ?1 ESCAPE '\\' OR LOWER(id) LIKE ?1 ESCAPE '\\' OR LOWER(item_class) LIKE ?1 ESCAPE '\\')
                 ORDER BY name ASC, id ASC LIMIT ?2",
                vec![SqlValue::Text(pat.to_string()), SqlValue::Integer(limit as i64)],
            ),
            (EntityType::Unique, None) => (
                "SELECT id, name, item_class, CASE WHEN is_alternate_art = 1 THEN 'Alternate Art' ELSE 'Unique' END, first_seen_version, last_seen_version, is_active
                 FROM uniques WHERE is_active = 1 ORDER BY name ASC, id ASC LIMIT ?1",
                vec![SqlValue::Integer(limit as i64)],
            ),
            (EntityType::SkillGem, Some(pat)) => (
                "SELECT id, display_name, gem_type, color || ' (lvl ' || crafting_level || ', ' || release_state || ')', first_seen_version, last_seen_version, is_active
                 FROM skill_gems
                 WHERE is_active = 1 AND (LOWER(display_name) LIKE ?1 ESCAPE '\\' OR LOWER(id) LIKE ?1 ESCAPE '\\' OR LOWER(gem_type) LIKE ?1 ESCAPE '\\')
                 ORDER BY display_name ASC, id ASC LIMIT ?2",
                vec![SqlValue::Text(pat.to_string()), SqlValue::Integer(limit as i64)],
            ),
            (EntityType::SkillGem, None) => (
                "SELECT id, display_name, gem_type, color || ' (lvl ' || crafting_level || ', ' || release_state || ')', first_seen_version, last_seen_version, is_active
                 FROM skill_gems WHERE is_active = 1 ORDER BY display_name ASC, id ASC LIMIT ?1",
                vec![SqlValue::Integer(limit as i64)],
            ),
            (EntityType::BaseItem, Some(pat)) => (
                "SELECT id, name, item_class, domain || ' (drop lvl ' || drop_level || ', ' || release_state || ')', first_seen_version, last_seen_version, is_active
                 FROM base_items
                 WHERE is_active = 1 AND (LOWER(name) LIKE ?1 ESCAPE '\\' OR LOWER(id) LIKE ?1 ESCAPE '\\' OR LOWER(item_class) LIKE ?1 ESCAPE '\\')
                 ORDER BY name ASC, id ASC LIMIT ?2",
                vec![SqlValue::Text(pat.to_string()), SqlValue::Integer(limit as i64)],
            ),
            (EntityType::BaseItem, None) => (
                "SELECT id, name, item_class, domain || ' (drop lvl ' || drop_level || ', ' || release_state || ')', first_seen_version, last_seen_version, is_active
                 FROM base_items WHERE is_active = 1 ORDER BY name ASC, id ASC LIMIT ?1",
                vec![SqlValue::Integer(limit as i64)],
            ),
            (EntityType::Mod, Some(pat)) => (
                "SELECT id, CASE WHEN name = '' THEN id ELSE name END, domain, generation_type || ' (req lvl ' || required_level || ')', first_seen_version, last_seen_version, is_active
                 FROM mods
                 WHERE is_active = 1 AND (LOWER(name) LIKE ?1 ESCAPE '\\' OR LOWER(id) LIKE ?1 ESCAPE '\\' OR LOWER(domain) LIKE ?1 ESCAPE '\\')
                 ORDER BY name ASC, id ASC LIMIT ?2",
                vec![SqlValue::Text(pat.to_string()), SqlValue::Integer(limit as i64)],
            ),
            (EntityType::Mod, None) => (
                "SELECT id, CASE WHEN name = '' THEN id ELSE name END, domain, generation_type || ' (req lvl ' || required_level || ')', first_seen_version, last_seen_version, is_active
                 FROM mods WHERE is_active = 1 ORDER BY name ASC, id ASC LIMIT ?1",
                vec![SqlValue::Integer(limit as i64)],
            ),
            (EntityType::Buff, Some(pat)) => (
                "SELECT id, CASE WHEN name = '' THEN id ELSE name END, category, description_plain, first_seen_version, last_seen_version, is_active
                 FROM buffs
                 WHERE is_active = 1 AND (LOWER(name) LIKE ?1 ESCAPE '\\' OR LOWER(id) LIKE ?1 ESCAPE '\\' OR LOWER(description_plain) LIKE ?1 ESCAPE '\\')
                 ORDER BY name ASC, id ASC LIMIT ?2",
                vec![SqlValue::Text(pat.to_string()), SqlValue::Integer(limit as i64)],
            ),
            (EntityType::Buff, None) => (
                "SELECT id, CASE WHEN name = '' THEN id ELSE name END, category, description_plain, first_seen_version, last_seen_version, is_active
                 FROM buffs WHERE is_active = 1 ORDER BY name ASC, id ASC LIMIT ?1",
                vec![SqlValue::Integer(limit as i64)],
            ),
            (EntityType::ItemClass, Some(pat)) => (
                "SELECT id, CASE WHEN name = '' THEN id ELSE name END, category, id, first_seen_version, last_seen_version, is_active
                 FROM item_classes
                 WHERE is_active = 1 AND (LOWER(name) LIKE ?1 ESCAPE '\\' OR LOWER(id) LIKE ?1 ESCAPE '\\' OR LOWER(category) LIKE ?1 ESCAPE '\\')
                 ORDER BY name ASC, id ASC LIMIT ?2",
                vec![SqlValue::Text(pat.to_string()), SqlValue::Integer(limit as i64)],
            ),
            (EntityType::ItemClass, None) => (
                "SELECT id, CASE WHEN name = '' THEN id ELSE name END, category, id, first_seen_version, last_seen_version, is_active
                 FROM item_classes WHERE is_active = 1 ORDER BY name ASC, id ASC LIMIT ?1",
                vec![SqlValue::Integer(limit as i64)],
            ),
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params_from_iter(params), |row| {
            Ok(CatalogItemRecord {
                entity_type: kind.as_str().to_string(),
                id: row.get(0)?,
                name: row.get(1)?,
                category: row.get(2)?,
                summary: row.get(3)?,
                first_seen_version: row.get(4)?,
                last_seen_version: row.get(5)?,
                is_active: row.get::<_, i64>(6)? != 0,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
        Ok(())
    }
}

fn translation_file_priority(source_file: &str) -> u8 {
    match source_file {
        "endgame_map_stat_descriptions.json" => 5,
        "map_stat_descriptions.json" => 4,
        "tablet_stat_descriptions.json" => 3,
        "atlas_stat_descriptions.json" => 2,
        _ => 1,
    }
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            other => out.push(other),
        }
    }
    out
}

fn catalog_rank(name: &str, query_lower: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    if lower == query_lower {
        0
    } else if lower.starts_with(query_lower) {
        1
    } else {
        2
    }
}
