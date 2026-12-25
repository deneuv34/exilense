use crate::error::{BackendError, Result};
use rusqlite::Connection;

pub const SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_SOURCE_REPO: &str = "repoe-fork/poe2";

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS data_snapshots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    game_version TEXT NOT NULL,
    source_commit TEXT NOT NULL UNIQUE,
    synced_at TEXT NOT NULL,
    summary_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS item_classes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    first_seen_version TEXT NOT NULL,
    last_seen_version TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS mods (
    id TEXT PRIMARY KEY,
    domain TEXT NOT NULL,
    generation_type TEXT NOT NULL,
    name TEXT NOT NULL,
    required_level INTEGER NOT NULL,
    groups_json TEXT NOT NULL,
    is_waystone INTEGER NOT NULL DEFAULT 0,
    content_hash TEXT NOT NULL,
    first_seen_version TEXT NOT NULL,
    last_seen_version TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_mods_domain_gen ON mods(domain, generation_type);
CREATE INDEX IF NOT EXISTS idx_mods_waystone ON mods(is_waystone, is_active);

CREATE TABLE IF NOT EXISTS mod_stats (
    mod_id TEXT NOT NULL REFERENCES mods(id) ON DELETE CASCADE,
    stat_id TEXT NOT NULL,
    min_val INTEGER NOT NULL,
    max_val INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_mod_stats_mod ON mod_stats(mod_id);
CREATE INDEX IF NOT EXISTS idx_mod_stats_stat ON mod_stats(stat_id);

CREATE TABLE IF NOT EXISTS mod_spawn_weights (
    mod_id TEXT NOT NULL REFERENCES mods(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    weight INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_mod_weights_mod ON mod_spawn_weights(mod_id);
CREATE INDEX IF NOT EXISTS idx_mod_weights_tag ON mod_spawn_weights(tag);

CREATE TABLE IF NOT EXISTS stat_translations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_file TEXT NOT NULL,
    stat_ids_json TEXT NOT NULL,
    template_raw TEXT NOT NULL,
    template_plain TEXT NOT NULL,
    trade_stat_id TEXT,
    conditions_json TEXT NOT NULL,
    handlers_json TEXT NOT NULL,
    content_hash TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_stat_translations_file ON stat_translations(source_file);
CREATE INDEX IF NOT EXISTS idx_stat_translations_plain ON stat_translations(template_plain);

CREATE TABLE IF NOT EXISTS base_items (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    item_class TEXT NOT NULL,
    domain TEXT NOT NULL,
    drop_level INTEGER NOT NULL,
    release_state TEXT NOT NULL,
    tags_json TEXT NOT NULL,
    implicits_json TEXT NOT NULL,
    properties_json TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    first_seen_version TEXT NOT NULL,
    last_seen_version TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_base_items_class ON base_items(item_class, is_active);
CREATE INDEX IF NOT EXISTS idx_base_items_name ON base_items(name);

CREATE TABLE IF NOT EXISTS uniques (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    item_class TEXT NOT NULL,
    is_alternate_art INTEGER NOT NULL DEFAULT 0,
    content_hash TEXT NOT NULL,
    first_seen_version TEXT NOT NULL,
    last_seen_version TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_uniques_class ON uniques(item_class, is_active);
CREATE INDEX IF NOT EXISTS idx_uniques_name ON uniques(name);

CREATE TABLE IF NOT EXISTS skill_gems (
    id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    gem_type TEXT NOT NULL,
    color TEXT NOT NULL,
    crafting_level INTEGER NOT NULL,
    release_state TEXT NOT NULL,
    grants_skills_json TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    first_seen_version TEXT NOT NULL,
    last_seen_version TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_skill_gems_type ON skill_gems(gem_type, is_active);

CREATE TABLE IF NOT EXISTS buffs (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    description_plain TEXT NOT NULL,
    invisible INTEGER NOT NULL DEFAULT 0,
    removable INTEGER NOT NULL DEFAULT 0,
    stats_json TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    first_seen_version TEXT NOT NULL,
    last_seen_version TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_buffs_cat ON buffs(category, is_active);

CREATE TABLE IF NOT EXISTS entity_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    snapshot_id INTEGER NOT NULL REFERENCES data_snapshots(id) ON DELETE CASCADE,
    game_version TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    entity_name TEXT NOT NULL,
    change_type TEXT NOT NULL CHECK(change_type IN ('added','modified','removed')),
    old_hash TEXT,
    new_hash TEXT,
    diff_json TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    UNIQUE(snapshot_id, entity_type, entity_id)
);
CREATE INDEX IF NOT EXISTS idx_entity_history_version ON entity_history(game_version, entity_type, change_type);
CREATE INDEX IF NOT EXISTS idx_entity_history_entity ON entity_history(entity_type, entity_id);

CREATE TABLE IF NOT EXISTS patch_changelogs (
    patch_version TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    released_at TEXT,
    source TEXT NOT NULL,
    source_url TEXT NOT NULL,
    body_markdown TEXT NOT NULL,
    content_hash TEXT NOT NULL,
    fetched_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS patch_changelog_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    patch_version TEXT NOT NULL REFERENCES patch_changelogs(patch_version) ON DELETE CASCADE,
    section TEXT NOT NULL,
    entry_text TEXT NOT NULL,
    linked_entity_type TEXT,
    linked_entity_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_patch_items_version ON patch_changelog_items(patch_version);
CREATE INDEX IF NOT EXISTS idx_patch_items_entity ON patch_changelog_items(linked_entity_type, linked_entity_id);

CREATE TABLE IF NOT EXISTS patch_changelog_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    patch_version TEXT NOT NULL REFERENCES patch_changelogs(patch_version) ON DELETE CASCADE,
    content_hash TEXT NOT NULL,
    body_markdown TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    UNIQUE(patch_version, content_hash)
);
"#;

pub fn configure_read_write(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA cache_size = -1024;
         PRAGMA mmap_size = 0;",
    )?;
    Ok(())
}

pub fn configure_read_only(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA cache_size = -1024;
         PRAGMA mmap_size = 0;",
    )?;
    let version = read_user_version(conn)?;
    if version > SCHEMA_VERSION {
        return Err(BackendError::UnsupportedSchemaVersion {
            found: version,
            expected: SCHEMA_VERSION,
        });
    }
    Ok(())
}

pub fn init_schema(conn: &Connection) -> Result<()> {
    let version = read_user_version(conn)?;
    if version > SCHEMA_VERSION {
        return Err(BackendError::UnsupportedSchemaVersion {
            found: version,
            expected: SCHEMA_VERSION,
        });
    }
    conn.execute_batch(SCHEMA_SQL)?;
    if version < SCHEMA_VERSION {
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('source_repo', ?1)",
        [DEFAULT_SOURCE_REPO],
    )?;
    Ok(())
}

pub fn read_user_version(conn: &Connection) -> Result<u32> {
    let version: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(version)
}

pub fn compact_database(conn: &Connection) -> Result<()> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    Ok(())
}
