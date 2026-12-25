use crate::changelog::compare_patch_versions_desc;
use crate::error::{BackendError, Result};
use crate::model::{
    BaseItemInput, BuffInput, ChangeCounts, ChangeType, EntityType, ItemClassInput, ModInput,
    ModSpawnWeightInput, ModStatInput, SkillGemInput, SnapshotInput, SnapshotSummary, SyncReport,
    UniqueInput,
};
use crate::schema::SCHEMA_VERSION;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

struct ExistingEntity {
    name: String,
    content_hash: String,
    is_active: bool,
    canonical: Value,
}

struct HistoryRecordParams<'a> {
    snapshot_id: i64,
    game_version: &'a str,
    entity_type: EntityType,
    entity_id: &'a str,
    entity_name: &'a str,
    change_type: ChangeType,
    old_hash: Option<&'a str>,
    new_hash: Option<&'a str>,
    diff: Value,
    recorded_at: &'a str,
}

pub fn compute_field_diff(before: &Value, after: &Value) -> Value {
    let mut diff = Map::new();
    let (Some(before_obj), Some(after_obj)) = (before.as_object(), after.as_object()) else {
        if before != after {
            diff.insert(
                "value".to_string(),
                json!({ "before": before, "after": after }),
            );
        }
        return Value::Object(diff);
    };

    let mut keys = BTreeSet::new();
    for key in before_obj.keys() {
        keys.insert(key.as_str());
    }
    for key in after_obj.keys() {
        keys.insert(key.as_str());
    }

    for key in keys {
        let old_val = before_obj.get(key).unwrap_or(&Value::Null);
        let new_val = after_obj.get(key).unwrap_or(&Value::Null);
        if old_val != new_val {
            diff.insert(
                key.to_string(),
                json!({ "before": old_val, "after": new_val }),
            );
        }
    }
    Value::Object(diff)
}

pub fn ingest_snapshot(conn: &mut Connection, input: &SnapshotInput) -> Result<SyncReport> {
    let tx = conn.transaction()?;

    if let Some((snapshot_id, game_version, summary_json)) = tx
        .query_row(
            "SELECT id, game_version, summary_json FROM data_snapshots WHERE source_commit = ?1",
            [&input.source_commit],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?
    {
        let summary: SnapshotSummary = serde_json::from_str(&summary_json).unwrap_or_default();
        tx.commit()?;
        return Ok(SyncReport {
            snapshot_id,
            game_version,
            source_commit: input.source_commit.clone(),
            already_synced: true,
            is_initial_baseline: summary.is_initial_baseline,
            summary,
        });
    }

    let latest_version: Option<String> = tx
        .query_row(
            "SELECT game_version FROM data_snapshots ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(existing_version) = latest_version.as_deref() {
        if compare_patch_versions_desc(&input.game_version, existing_version) == Ordering::Greater {
            return Err(BackendError::SnapshotRollback(format!(
                "cannot ingest older version '{}' (commit {}) after '{}'; rebuild from a fresh database to backfill older history",
                input.game_version, input.source_commit, existing_version
            )));
        }
    }

    let is_initial_baseline = latest_version.is_none();
    let synced_at = input
        .synced_at
        .clone()
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    tx.execute(
        "INSERT INTO data_snapshots (game_version, source_commit, synced_at, summary_json)
         VALUES (?1, ?2, ?3, '{}')",
        params![input.game_version, input.source_commit, synced_at],
    )?;
    let snapshot_id = tx.last_insert_rowid();

    let mut changes = ChangeCounts::default();

    reconcile_item_classes(
        &tx,
        snapshot_id,
        &input.game_version,
        &synced_at,
        is_initial_baseline,
        &input.item_classes,
        &mut changes,
    )?;
    reconcile_mods(
        &tx,
        snapshot_id,
        &input.game_version,
        &synced_at,
        is_initial_baseline,
        &input.mods,
        &mut changes,
    )?;
    reconcile_base_items(
        &tx,
        snapshot_id,
        &input.game_version,
        &synced_at,
        is_initial_baseline,
        &input.base_items,
        &mut changes,
    )?;
    reconcile_uniques(
        &tx,
        snapshot_id,
        &input.game_version,
        &synced_at,
        is_initial_baseline,
        &input.uniques,
        &mut changes,
    )?;
    reconcile_skill_gems(
        &tx,
        snapshot_id,
        &input.game_version,
        &synced_at,
        is_initial_baseline,
        &input.skill_gems,
        &mut changes,
    )?;
    reconcile_buffs(
        &tx,
        snapshot_id,
        &input.game_version,
        &synced_at,
        is_initial_baseline,
        &input.buffs,
        &mut changes,
    )?;

    replace_stat_translations(&tx, &input.stat_translations)?;

    let summary = SnapshotSummary {
        item_classes: input.item_classes.len(),
        mods: input.mods.len(),
        waystone_mods: input.mods.iter().filter(|m| m.is_waystone).count(),
        stat_translations: input.stat_translations.len(),
        base_items: input.base_items.len(),
        uniques: input.uniques.len(),
        skill_gems: input.skill_gems.len(),
        buffs: input.buffs.len(),
        is_initial_baseline,
        changes,
    };

    let summary_json = serde_json::to_string(&summary)?;
    tx.execute(
        "UPDATE data_snapshots SET summary_json = ?1 WHERE id = ?2",
        params![summary_json, snapshot_id],
    )?;

    set_meta(&tx, "schema_version", &SCHEMA_VERSION.to_string())?;
    set_meta(&tx, "game_version", &input.game_version)?;
    set_meta(&tx, "source_commit", &input.source_commit)?;
    set_meta(&tx, "last_synced_at", &synced_at)?;
    set_meta(&tx, "source_repo", &input.source_repo)?;

    tx.commit()?;

    Ok(SyncReport {
        snapshot_id,
        game_version: input.game_version.clone(),
        source_commit: input.source_commit.clone(),
        already_synced: false,
        is_initial_baseline,
        summary,
    })
}

fn set_meta(tx: &Transaction<'_>, key: &str, value: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn record_history(tx: &Transaction<'_>, rec: HistoryRecordParams<'_>) -> Result<()> {
    let diff_json = serde_json::to_string(&rec.diff)?;
    tx.execute(
        "INSERT INTO entity_history (
            snapshot_id, game_version, entity_type, entity_id, entity_name,
            change_type, old_hash, new_hash, diff_json, recorded_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            rec.snapshot_id,
            rec.game_version,
            rec.entity_type.as_str(),
            rec.entity_id,
            rec.entity_name,
            rec.change_type.as_str(),
            rec.old_hash,
            rec.new_hash,
            diff_json,
            rec.recorded_at,
        ],
    )?;
    Ok(())
}

fn display_or_id<'a>(name: &'a str, id: &'a str) -> &'a str {
    if name.is_empty() {
        id
    } else {
        name
    }
}

fn reconcile_item_classes(
    tx: &Transaction<'_>,
    snapshot_id: i64,
    game_version: &str,
    synced_at: &str,
    is_initial_baseline: bool,
    incoming: &[ItemClassInput],
    changes: &mut ChangeCounts,
) -> Result<()> {
    let mut existing: BTreeMap<String, ExistingEntity> = BTreeMap::new();
    {
        let mut stmt =
            tx.prepare("SELECT id, name, category, content_hash, is_active FROM item_classes")?;
        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let name: String = row.get(1)?;
            let category: String = row.get(2)?;
            let content_hash: String = row.get(3)?;
            let is_active: i64 = row.get(4)?;
            Ok((id, name, category, content_hash, is_active != 0))
        })?;
        for row in rows {
            let (id, name, category, content_hash, is_active) = row?;
            let canonical = json!({ "category": category, "name": name });
            existing.insert(
                id,
                ExistingEntity {
                    name,
                    content_hash,
                    is_active,
                    canonical,
                },
            );
        }
    }

    let mut seen = HashSet::new();
    let mut ordered: BTreeMap<&str, &ItemClassInput> = BTreeMap::new();
    for item in incoming {
        ordered.insert(item.id.as_str(), item);
    }

    for (id, item) in ordered {
        seen.insert(id.to_string());
        let new_canonical = item.canonical_value();
        let new_hash = item.content_hash();
        let entity_name = display_or_id(&item.name, id);

        match existing.get(id) {
            None => {
                tx.execute(
                    "INSERT INTO item_classes (id, name, category, content_hash, first_seen_version, last_seen_version, is_active)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?5, 1)",
                    params![item.id, item.name, item.category, new_hash, game_version],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::ItemClass,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: None,
                            new_hash: Some(&new_hash),
                            diff: json!({ "before": Value::Null, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if !prev.is_active => {
                tx.execute(
                    "UPDATE item_classes SET name = ?1, category = ?2, content_hash = ?3, last_seen_version = ?4, is_active = 1 WHERE id = ?5",
                    params![item.name, item.category, new_hash, game_version, item.id],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::ItemClass,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: json!({ "reappeared": true, "before": prev.canonical, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if prev.content_hash != new_hash => {
                tx.execute(
                    "UPDATE item_classes SET name = ?1, category = ?2, content_hash = ?3, last_seen_version = ?4, is_active = 1 WHERE id = ?5",
                    params![item.name, item.category, new_hash, game_version, item.id],
                )?;
                if !is_initial_baseline {
                    changes.modified += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::ItemClass,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Modified,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: compute_field_diff(&prev.canonical, &new_canonical),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(_) => {
                tx.execute(
                    "UPDATE item_classes SET last_seen_version = ?1 WHERE id = ?2",
                    params![game_version, item.id],
                )?;
            }
        }
    }

    for (id, prev) in existing {
        if prev.is_active && !seen.contains(&id) {
            tx.execute("UPDATE item_classes SET is_active = 0 WHERE id = ?1", [&id])?;
            if !is_initial_baseline {
                changes.removed += 1;
                record_history(
                    tx,
                    HistoryRecordParams {
                        snapshot_id,
                        game_version,
                        entity_type: EntityType::ItemClass,
                        entity_id: &id,
                        entity_name: display_or_id(&prev.name, &id),
                        change_type: ChangeType::Removed,
                        old_hash: Some(&prev.content_hash),
                        new_hash: None,
                        diff: json!({ "before": prev.canonical, "after": Value::Null }),
                        recorded_at: synced_at,
                    },
                )?;
            }
        }
    }

    Ok(())
}

fn reconcile_mods(
    tx: &Transaction<'_>,
    snapshot_id: i64,
    game_version: &str,
    synced_at: &str,
    is_initial_baseline: bool,
    incoming: &[ModInput],
    changes: &mut ChangeCounts,
) -> Result<()> {
    let mut existing_stats: HashMap<String, Vec<ModStatInput>> = HashMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT mod_id, stat_id, min_val, max_val FROM mod_stats ORDER BY stat_id, min_val, max_val",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                ModStatInput {
                    stat_id: row.get(1)?,
                    min_val: row.get(2)?,
                    max_val: row.get(3)?,
                },
            ))
        })?;
        for row in rows {
            let (mod_id, stat) = row?;
            existing_stats.entry(mod_id).or_default().push(stat);
        }
    }

    let mut existing_weights: HashMap<String, Vec<ModSpawnWeightInput>> = HashMap::new();
    {
        let mut stmt =
            tx.prepare("SELECT mod_id, tag, weight FROM mod_spawn_weights ORDER BY tag, weight")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                ModSpawnWeightInput {
                    tag: row.get(1)?,
                    weight: row.get(2)?,
                },
            ))
        })?;
        for row in rows {
            let (mod_id, weight) = row?;
            existing_weights.entry(mod_id).or_default().push(weight);
        }
    }

    let mut existing: BTreeMap<String, ExistingEntity> = BTreeMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, domain, generation_type, name, required_level, groups_json, is_waystone, content_hash, is_active FROM mods",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)? != 0,
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)? != 0,
            ))
        })?;
        for row in rows {
            let (
                id,
                domain,
                generation_type,
                name,
                required_level,
                groups_json,
                is_waystone,
                content_hash,
                is_active,
            ) = row?;
            let groups: Value = serde_json::from_str(&groups_json).unwrap_or_else(|_| json!([]));
            let mut stats = existing_stats.remove(&id).unwrap_or_default();
            stats.sort();
            let mut weights = existing_weights.remove(&id).unwrap_or_default();
            weights.sort();
            let canonical = json!({
                "domain": domain,
                "generation_type": generation_type,
                "groups": groups,
                "is_waystone": is_waystone,
                "name": name,
                "required_level": required_level,
                "spawn_weights": weights,
                "stats": stats,
            });
            existing.insert(
                id,
                ExistingEntity {
                    name,
                    content_hash,
                    is_active,
                    canonical,
                },
            );
        }
    }

    let mut seen = HashSet::new();
    let mut ordered: BTreeMap<&str, &ModInput> = BTreeMap::new();
    for item in incoming {
        ordered.insert(item.id.as_str(), item);
    }

    for (id, item) in ordered {
        seen.insert(id.to_string());
        let new_canonical = item.canonical_value();
        let new_hash = item.content_hash();
        let groups_json = serde_json::to_string(&item.groups)?;
        let entity_name = display_or_id(&item.name, id);

        match existing.get(id) {
            None => {
                tx.execute(
                    "INSERT INTO mods (id, domain, generation_type, name, required_level, groups_json, is_waystone, content_hash, first_seen_version, last_seen_version, is_active)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 1)",
                    params![
                        item.id,
                        item.domain,
                        item.generation_type,
                        item.name,
                        item.required_level,
                        groups_json,
                        i64::from(item.is_waystone),
                        new_hash,
                        game_version,
                    ],
                )?;
                replace_mod_children(tx, item)?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Mod,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: None,
                            new_hash: Some(&new_hash),
                            diff: json!({ "before": Value::Null, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if !prev.is_active => {
                tx.execute(
                    "UPDATE mods SET domain = ?1, generation_type = ?2, name = ?3, required_level = ?4, groups_json = ?5, is_waystone = ?6, content_hash = ?7, last_seen_version = ?8, is_active = 1 WHERE id = ?9",
                    params![
                        item.domain,
                        item.generation_type,
                        item.name,
                        item.required_level,
                        groups_json,
                        i64::from(item.is_waystone),
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                replace_mod_children(tx, item)?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Mod,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: json!({ "reappeared": true, "before": prev.canonical, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if prev.content_hash != new_hash => {
                tx.execute(
                    "UPDATE mods SET domain = ?1, generation_type = ?2, name = ?3, required_level = ?4, groups_json = ?5, is_waystone = ?6, content_hash = ?7, last_seen_version = ?8, is_active = 1 WHERE id = ?9",
                    params![
                        item.domain,
                        item.generation_type,
                        item.name,
                        item.required_level,
                        groups_json,
                        i64::from(item.is_waystone),
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                replace_mod_children(tx, item)?;
                if !is_initial_baseline {
                    changes.modified += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Mod,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Modified,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: compute_field_diff(&prev.canonical, &new_canonical),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(_) => {
                tx.execute(
                    "UPDATE mods SET last_seen_version = ?1 WHERE id = ?2",
                    params![game_version, item.id],
                )?;
            }
        }
    }

    for (id, prev) in existing {
        if prev.is_active && !seen.contains(&id) {
            tx.execute("UPDATE mods SET is_active = 0 WHERE id = ?1", [&id])?;
            if !is_initial_baseline {
                changes.removed += 1;
                record_history(
                    tx,
                    HistoryRecordParams {
                        snapshot_id,
                        game_version,
                        entity_type: EntityType::Mod,
                        entity_id: &id,
                        entity_name: display_or_id(&prev.name, &id),
                        change_type: ChangeType::Removed,
                        old_hash: Some(&prev.content_hash),
                        new_hash: None,
                        diff: json!({ "before": prev.canonical, "after": Value::Null }),
                        recorded_at: synced_at,
                    },
                )?;
            }
        }
    }

    Ok(())
}

fn replace_mod_children(tx: &Transaction<'_>, item: &ModInput) -> Result<()> {
    tx.execute("DELETE FROM mod_stats WHERE mod_id = ?1", [&item.id])?;
    tx.execute(
        "DELETE FROM mod_spawn_weights WHERE mod_id = ?1",
        [&item.id],
    )?;

    let mut stat_stmt = tx.prepare_cached(
        "INSERT INTO mod_stats (mod_id, stat_id, min_val, max_val) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for stat in &item.stats {
        stat_stmt.execute(params![item.id, stat.stat_id, stat.min_val, stat.max_val])?;
    }

    let mut weight_stmt = tx.prepare_cached(
        "INSERT INTO mod_spawn_weights (mod_id, tag, weight) VALUES (?1, ?2, ?3)",
    )?;
    for weight in &item.spawn_weights {
        weight_stmt.execute(params![item.id, weight.tag, weight.weight])?;
    }

    Ok(())
}

fn reconcile_base_items(
    tx: &Transaction<'_>,
    snapshot_id: i64,
    game_version: &str,
    synced_at: &str,
    is_initial_baseline: bool,
    incoming: &[BaseItemInput],
    changes: &mut ChangeCounts,
) -> Result<()> {
    let mut existing: BTreeMap<String, ExistingEntity> = BTreeMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, name, item_class, domain, drop_level, release_state, tags_json, implicits_json, properties_json, content_hash, is_active FROM base_items",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
                row.get::<_, i64>(10)? != 0,
            ))
        })?;
        for row in rows {
            let (
                id,
                name,
                item_class,
                domain,
                drop_level,
                release_state,
                tags_json,
                implicits_json,
                properties_json,
                content_hash,
                is_active,
            ) = row?;
            let tags: Value = serde_json::from_str(&tags_json).unwrap_or_else(|_| json!([]));
            let implicits: Value =
                serde_json::from_str(&implicits_json).unwrap_or_else(|_| json!([]));
            let properties: Value =
                serde_json::from_str(&properties_json).unwrap_or_else(|_| json!({}));
            let canonical = json!({
                "domain": domain,
                "drop_level": drop_level,
                "implicits": implicits,
                "item_class": item_class,
                "name": name,
                "properties": properties,
                "release_state": release_state,
                "tags": tags,
            });
            existing.insert(
                id,
                ExistingEntity {
                    name,
                    content_hash,
                    is_active,
                    canonical,
                },
            );
        }
    }

    let mut seen = HashSet::new();
    let mut ordered: BTreeMap<&str, &BaseItemInput> = BTreeMap::new();
    for item in incoming {
        ordered.insert(item.id.as_str(), item);
    }

    for (id, item) in ordered {
        seen.insert(id.to_string());
        let new_canonical = item.canonical_value();
        let new_hash = item.content_hash();
        let tags_json = serde_json::to_string(&item.tags)?;
        let implicits_json = serde_json::to_string(&item.implicits)?;
        let properties_json = serde_json::to_string(&item.properties)?;
        let entity_name = display_or_id(&item.name, id);

        match existing.get(id) {
            None => {
                tx.execute(
                    "INSERT INTO base_items (id, name, item_class, domain, drop_level, release_state, tags_json, implicits_json, properties_json, content_hash, first_seen_version, last_seen_version, is_active)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, 1)",
                    params![
                        item.id,
                        item.name,
                        item.item_class,
                        item.domain,
                        item.drop_level,
                        item.release_state,
                        tags_json,
                        implicits_json,
                        properties_json,
                        new_hash,
                        game_version,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::BaseItem,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: None,
                            new_hash: Some(&new_hash),
                            diff: json!({ "before": Value::Null, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if !prev.is_active => {
                tx.execute(
                    "UPDATE base_items SET name = ?1, item_class = ?2, domain = ?3, drop_level = ?4, release_state = ?5, tags_json = ?6, implicits_json = ?7, properties_json = ?8, content_hash = ?9, last_seen_version = ?10, is_active = 1 WHERE id = ?11",
                    params![
                        item.name,
                        item.item_class,
                        item.domain,
                        item.drop_level,
                        item.release_state,
                        tags_json,
                        implicits_json,
                        properties_json,
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::BaseItem,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: json!({ "reappeared": true, "before": prev.canonical, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if prev.content_hash != new_hash => {
                tx.execute(
                    "UPDATE base_items SET name = ?1, item_class = ?2, domain = ?3, drop_level = ?4, release_state = ?5, tags_json = ?6, implicits_json = ?7, properties_json = ?8, content_hash = ?9, last_seen_version = ?10, is_active = 1 WHERE id = ?11",
                    params![
                        item.name,
                        item.item_class,
                        item.domain,
                        item.drop_level,
                        item.release_state,
                        tags_json,
                        implicits_json,
                        properties_json,
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.modified += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::BaseItem,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Modified,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: compute_field_diff(&prev.canonical, &new_canonical),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(_) => {
                tx.execute(
                    "UPDATE base_items SET last_seen_version = ?1 WHERE id = ?2",
                    params![game_version, item.id],
                )?;
            }
        }
    }

    for (id, prev) in existing {
        if prev.is_active && !seen.contains(&id) {
            tx.execute("UPDATE base_items SET is_active = 0 WHERE id = ?1", [&id])?;
            if !is_initial_baseline {
                changes.removed += 1;
                record_history(
                    tx,
                    HistoryRecordParams {
                        snapshot_id,
                        game_version,
                        entity_type: EntityType::BaseItem,
                        entity_id: &id,
                        entity_name: display_or_id(&prev.name, &id),
                        change_type: ChangeType::Removed,
                        old_hash: Some(&prev.content_hash),
                        new_hash: None,
                        diff: json!({ "before": prev.canonical, "after": Value::Null }),
                        recorded_at: synced_at,
                    },
                )?;
            }
        }
    }

    Ok(())
}

fn reconcile_uniques(
    tx: &Transaction<'_>,
    snapshot_id: i64,
    game_version: &str,
    synced_at: &str,
    is_initial_baseline: bool,
    incoming: &[UniqueInput],
    changes: &mut ChangeCounts,
) -> Result<()> {
    let mut existing: BTreeMap<String, ExistingEntity> = BTreeMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, name, item_class, is_alternate_art, content_hash, is_active FROM uniques",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)? != 0,
                row.get::<_, String>(4)?,
                row.get::<_, i64>(5)? != 0,
            ))
        })?;
        for row in rows {
            let (id, name, item_class, is_alternate_art, content_hash, is_active) = row?;
            let canonical = json!({
                "is_alternate_art": is_alternate_art,
                "item_class": item_class,
                "name": name,
            });
            existing.insert(
                id,
                ExistingEntity {
                    name,
                    content_hash,
                    is_active,
                    canonical,
                },
            );
        }
    }

    let mut seen = HashSet::new();
    let mut ordered: BTreeMap<&str, &UniqueInput> = BTreeMap::new();
    for item in incoming {
        ordered.insert(item.id.as_str(), item);
    }

    for (id, item) in ordered {
        seen.insert(id.to_string());
        let new_canonical = item.canonical_value();
        let new_hash = item.content_hash();
        let entity_name = display_or_id(&item.name, id);

        match existing.get(id) {
            None => {
                tx.execute(
                    "INSERT INTO uniques (id, name, item_class, is_alternate_art, content_hash, first_seen_version, last_seen_version, is_active)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, 1)",
                    params![
                        item.id,
                        item.name,
                        item.item_class,
                        i64::from(item.is_alternate_art),
                        new_hash,
                        game_version,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Unique,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: None,
                            new_hash: Some(&new_hash),
                            diff: json!({ "before": Value::Null, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if !prev.is_active => {
                tx.execute(
                    "UPDATE uniques SET name = ?1, item_class = ?2, is_alternate_art = ?3, content_hash = ?4, last_seen_version = ?5, is_active = 1 WHERE id = ?6",
                    params![
                        item.name,
                        item.item_class,
                        i64::from(item.is_alternate_art),
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Unique,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: json!({ "reappeared": true, "before": prev.canonical, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if prev.content_hash != new_hash => {
                tx.execute(
                    "UPDATE uniques SET name = ?1, item_class = ?2, is_alternate_art = ?3, content_hash = ?4, last_seen_version = ?5, is_active = 1 WHERE id = ?6",
                    params![
                        item.name,
                        item.item_class,
                        i64::from(item.is_alternate_art),
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.modified += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Unique,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Modified,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: compute_field_diff(&prev.canonical, &new_canonical),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(_) => {
                tx.execute(
                    "UPDATE uniques SET last_seen_version = ?1 WHERE id = ?2",
                    params![game_version, item.id],
                )?;
            }
        }
    }

    for (id, prev) in existing {
        if prev.is_active && !seen.contains(&id) {
            tx.execute("UPDATE uniques SET is_active = 0 WHERE id = ?1", [&id])?;
            if !is_initial_baseline {
                changes.removed += 1;
                record_history(
                    tx,
                    HistoryRecordParams {
                        snapshot_id,
                        game_version,
                        entity_type: EntityType::Unique,
                        entity_id: &id,
                        entity_name: display_or_id(&prev.name, &id),
                        change_type: ChangeType::Removed,
                        old_hash: Some(&prev.content_hash),
                        new_hash: None,
                        diff: json!({ "before": prev.canonical, "after": Value::Null }),
                        recorded_at: synced_at,
                    },
                )?;
            }
        }
    }

    Ok(())
}

fn reconcile_skill_gems(
    tx: &Transaction<'_>,
    snapshot_id: i64,
    game_version: &str,
    synced_at: &str,
    is_initial_baseline: bool,
    incoming: &[SkillGemInput],
    changes: &mut ChangeCounts,
) -> Result<()> {
    let mut existing: BTreeMap<String, ExistingEntity> = BTreeMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, display_name, gem_type, color, crafting_level, release_state, grants_skills_json, content_hash, is_active FROM skill_gems",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)? != 0,
            ))
        })?;
        for row in rows {
            let (
                id,
                display_name,
                gem_type,
                color,
                crafting_level,
                release_state,
                grants_skills_json,
                content_hash,
                is_active,
            ) = row?;
            let grants_skills: Value =
                serde_json::from_str(&grants_skills_json).unwrap_or_else(|_| json!([]));
            let canonical = json!({
                "color": color,
                "crafting_level": crafting_level,
                "display_name": display_name,
                "gem_type": gem_type,
                "grants_skills": grants_skills,
                "release_state": release_state,
            });
            existing.insert(
                id,
                ExistingEntity {
                    name: display_name,
                    content_hash,
                    is_active,
                    canonical,
                },
            );
        }
    }

    let mut seen = HashSet::new();
    let mut ordered: BTreeMap<&str, &SkillGemInput> = BTreeMap::new();
    for item in incoming {
        ordered.insert(item.id.as_str(), item);
    }

    for (id, item) in ordered {
        seen.insert(id.to_string());
        let new_canonical = item.canonical_value();
        let new_hash = item.content_hash();
        let grants_skills_json = serde_json::to_string(&item.grants_skills)?;
        let entity_name = display_or_id(&item.display_name, id);

        match existing.get(id) {
            None => {
                tx.execute(
                    "INSERT INTO skill_gems (id, display_name, gem_type, color, crafting_level, release_state, grants_skills_json, content_hash, first_seen_version, last_seen_version, is_active)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 1)",
                    params![
                        item.id,
                        item.display_name,
                        item.gem_type,
                        item.color,
                        item.crafting_level,
                        item.release_state,
                        grants_skills_json,
                        new_hash,
                        game_version,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::SkillGem,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: None,
                            new_hash: Some(&new_hash),
                            diff: json!({ "before": Value::Null, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if !prev.is_active => {
                tx.execute(
                    "UPDATE skill_gems SET display_name = ?1, gem_type = ?2, color = ?3, crafting_level = ?4, release_state = ?5, grants_skills_json = ?6, content_hash = ?7, last_seen_version = ?8, is_active = 1 WHERE id = ?9",
                    params![
                        item.display_name,
                        item.gem_type,
                        item.color,
                        item.crafting_level,
                        item.release_state,
                        grants_skills_json,
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::SkillGem,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: json!({ "reappeared": true, "before": prev.canonical, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if prev.content_hash != new_hash => {
                tx.execute(
                    "UPDATE skill_gems SET display_name = ?1, gem_type = ?2, color = ?3, crafting_level = ?4, release_state = ?5, grants_skills_json = ?6, content_hash = ?7, last_seen_version = ?8, is_active = 1 WHERE id = ?9",
                    params![
                        item.display_name,
                        item.gem_type,
                        item.color,
                        item.crafting_level,
                        item.release_state,
                        grants_skills_json,
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.modified += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::SkillGem,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Modified,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: compute_field_diff(&prev.canonical, &new_canonical),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(_) => {
                tx.execute(
                    "UPDATE skill_gems SET last_seen_version = ?1 WHERE id = ?2",
                    params![game_version, item.id],
                )?;
            }
        }
    }

    for (id, prev) in existing {
        if prev.is_active && !seen.contains(&id) {
            tx.execute("UPDATE skill_gems SET is_active = 0 WHERE id = ?1", [&id])?;
            if !is_initial_baseline {
                changes.removed += 1;
                record_history(
                    tx,
                    HistoryRecordParams {
                        snapshot_id,
                        game_version,
                        entity_type: EntityType::SkillGem,
                        entity_id: &id,
                        entity_name: display_or_id(&prev.name, &id),
                        change_type: ChangeType::Removed,
                        old_hash: Some(&prev.content_hash),
                        new_hash: None,
                        diff: json!({ "before": prev.canonical, "after": Value::Null }),
                        recorded_at: synced_at,
                    },
                )?;
            }
        }
    }

    Ok(())
}

fn reconcile_buffs(
    tx: &Transaction<'_>,
    snapshot_id: i64,
    game_version: &str,
    synced_at: &str,
    is_initial_baseline: bool,
    incoming: &[BuffInput],
    changes: &mut ChangeCounts,
) -> Result<()> {
    let mut existing: BTreeMap<String, ExistingEntity> = BTreeMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, name, category, description_plain, invisible, removable, stats_json, content_hash, is_active FROM buffs",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)? != 0,
                row.get::<_, i64>(5)? != 0,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)? != 0,
            ))
        })?;
        for row in rows {
            let (
                id,
                name,
                category,
                description_plain,
                invisible,
                removable,
                stats_json,
                content_hash,
                is_active,
            ) = row?;
            let stats: Value = serde_json::from_str(&stats_json).unwrap_or_else(|_| json!([]));
            let canonical = json!({
                "category": category,
                "description_plain": description_plain,
                "invisible": invisible,
                "name": name,
                "removable": removable,
                "stats": stats,
            });
            existing.insert(
                id,
                ExistingEntity {
                    name,
                    content_hash,
                    is_active,
                    canonical,
                },
            );
        }
    }

    let mut seen = HashSet::new();
    let mut ordered: BTreeMap<&str, &BuffInput> = BTreeMap::new();
    for item in incoming {
        ordered.insert(item.id.as_str(), item);
    }

    for (id, item) in ordered {
        seen.insert(id.to_string());
        let new_canonical = item.canonical_value();
        let new_hash = item.content_hash();
        let stats_json = serde_json::to_string(&item.stats)?;
        let entity_name = display_or_id(&item.name, id);

        match existing.get(id) {
            None => {
                tx.execute(
                    "INSERT INTO buffs (id, name, category, description_plain, invisible, removable, stats_json, content_hash, first_seen_version, last_seen_version, is_active)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 1)",
                    params![
                        item.id,
                        item.name,
                        item.category,
                        item.description_plain,
                        i64::from(item.invisible),
                        i64::from(item.removable),
                        stats_json,
                        new_hash,
                        game_version,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Buff,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: None,
                            new_hash: Some(&new_hash),
                            diff: json!({ "before": Value::Null, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if !prev.is_active => {
                tx.execute(
                    "UPDATE buffs SET name = ?1, category = ?2, description_plain = ?3, invisible = ?4, removable = ?5, stats_json = ?6, content_hash = ?7, last_seen_version = ?8, is_active = 1 WHERE id = ?9",
                    params![
                        item.name,
                        item.category,
                        item.description_plain,
                        i64::from(item.invisible),
                        i64::from(item.removable),
                        stats_json,
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.added += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Buff,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Added,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: json!({ "reappeared": true, "before": prev.canonical, "after": new_canonical }),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(prev) if prev.content_hash != new_hash => {
                tx.execute(
                    "UPDATE buffs SET name = ?1, category = ?2, description_plain = ?3, invisible = ?4, removable = ?5, stats_json = ?6, content_hash = ?7, last_seen_version = ?8, is_active = 1 WHERE id = ?9",
                    params![
                        item.name,
                        item.category,
                        item.description_plain,
                        i64::from(item.invisible),
                        i64::from(item.removable),
                        stats_json,
                        new_hash,
                        game_version,
                        item.id,
                    ],
                )?;
                if !is_initial_baseline {
                    changes.modified += 1;
                    record_history(
                        tx,
                        HistoryRecordParams {
                            snapshot_id,
                            game_version,
                            entity_type: EntityType::Buff,
                            entity_id: id,
                            entity_name,
                            change_type: ChangeType::Modified,
                            old_hash: Some(&prev.content_hash),
                            new_hash: Some(&new_hash),
                            diff: compute_field_diff(&prev.canonical, &new_canonical),
                            recorded_at: synced_at,
                        },
                    )?;
                }
            }
            Some(_) => {
                tx.execute(
                    "UPDATE buffs SET last_seen_version = ?1 WHERE id = ?2",
                    params![game_version, item.id],
                )?;
            }
        }
    }

    for (id, prev) in existing {
        if prev.is_active && !seen.contains(&id) {
            tx.execute("UPDATE buffs SET is_active = 0 WHERE id = ?1", [&id])?;
            if !is_initial_baseline {
                changes.removed += 1;
                record_history(
                    tx,
                    HistoryRecordParams {
                        snapshot_id,
                        game_version,
                        entity_type: EntityType::Buff,
                        entity_id: &id,
                        entity_name: display_or_id(&prev.name, &id),
                        change_type: ChangeType::Removed,
                        old_hash: Some(&prev.content_hash),
                        new_hash: None,
                        diff: json!({ "before": prev.canonical, "after": Value::Null }),
                        recorded_at: synced_at,
                    },
                )?;
            }
        }
    }

    Ok(())
}

fn replace_stat_translations(
    tx: &Transaction<'_>,
    translations: &[crate::model::StatTranslationInput],
) -> Result<()> {
    tx.execute("DELETE FROM stat_translations", [])?;
    let mut stmt = tx.prepare_cached(
        "INSERT INTO stat_translations (
            source_file, stat_ids_json, template_raw, template_plain,
            trade_stat_id, conditions_json, handlers_json, content_hash
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for item in translations {
        let stat_ids_json = serde_json::to_string(&item.stat_ids)?;
        let conditions_json = serde_json::to_string(&item.conditions)?;
        let handlers_json = serde_json::to_string(&item.handlers)?;
        let content_hash = item.content_hash();
        stmt.execute(params![
            item.source_file,
            stat_ids_json,
            item.template_raw,
            item.template_plain,
            item.trade_stat_id,
            conditions_json,
            handlers_json,
            content_hash,
        ])?;
    }
    Ok(())
}
