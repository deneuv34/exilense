use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
const MIN_RES_TOTAL: i64 = -200;
const MAX_RES_TOTAL: i64 = 500;
const MIN_RES_CAP: i64 = 1;
const MAX_RES_CAP: i64 = 90;
const MAX_STAT_VALUE: i64 = 10_000_000;
const MAX_NAME_LEN: usize = 48;
const ALLOWED_MOD_IDS: &[&str] = &["W1", "W2", "W3", "W4", "W5", "W6", "W7", "W8"];

#[derive(Debug, Error)]
pub enum DbError {
    #[error("INVALID_INPUT: {0}")]
    InvalidInput(String),
    #[error("DUPLICATE_PROFILE_NAME")]
    DuplicateName,
    #[error("PROFILE_NOT_FOUND")]
    NotFound,
    #[error("BACKUP_NOT_FOUND")]
    BackupNotFound,
    #[error("BACKUP_NEWER_SCHEMA")]
    BackupNewerSchema,
    #[error("STORAGE_EPHEMERAL: {0}")]
    Ephemeral(String),
    #[error("SQLITE_ERROR: {0}")]
    Sqlite(String),
    #[error("IO_ERROR: {0}")]
    Io(String),
}

impl From<rusqlite::Error> for DbError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err.to_string())
    }
}

impl From<std::io::Error> for DbError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResistanceStat {
    pub total: i64,
    pub cap: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileResistances {
    pub fire: ResistanceStat,
    pub cold: ResistanceStat,
    pub lightning: ResistanceStat,
    pub chaos: ResistanceStat,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub revision: i64,
    pub name: String,
    pub life: i64,
    pub energy_shield: Option<i64>,
    pub armour: Option<i64>,
    pub res: ProfileResistances,
    pub uses_armour: bool,
    pub needs_cooldown: bool,
    pub uses_elemental_damage: bool,
    pub model_supported: bool,
    pub avoid: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveProfilePayload {
    pub id: Option<String>,
    pub name: String,
    pub life: i64,
    pub energy_shield: Option<i64>,
    pub armour: Option<i64>,
    pub res: ProfileResistances,
    pub uses_armour: bool,
    pub needs_cooldown: bool,
    pub uses_elemental_damage: bool,
    pub model_supported: bool,
    pub avoid: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub active_profile_id: Option<String>,
    pub game_patch: String,
    pub display_mode: String,
    pub shortcut: String,
    pub corner: String,
    pub duration_sec: u32,
    pub onboarding_dismissed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_profile_id: None,
            game_patch: "poe2-1.0.1-en".to_string(),
            display_mode: "overlay".to_string(),
            shortcut: "Alt+D".to_string(),
            corner: "top-right".to_string(),
            duration_sec: 8,
            onboarding_dismissed: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub game_patch: Option<String>,
    pub display_mode: Option<String>,
    pub shortcut: Option<String>,
    pub corner: Option<String>,
    pub duration_sec: Option<u32>,
    pub onboarding_dismissed: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DbStatus {
    pub mode: String,
    pub schema_version: u32,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub filename: String,
    pub schema_version: Option<u32>,
    pub created_at: String,
    pub size_bytes: u64,
}

pub enum DbStartupMode {
    Persistent,
    Ephemeral { reason: String },
}

pub struct DatabaseManager {
    conn: Connection,
    db_path: PathBuf,
    backup_dir: PathBuf,
    startup_mode: DbStartupMode,
}

fn validate_profile_payload(payload: &SaveProfilePayload) -> Result<(String, Vec<String>), DbError> {
    let trimmed = payload.name.trim();
    let char_count = trimmed.chars().count();
    if char_count == 0 || char_count > MAX_NAME_LEN {
        return Err(DbError::InvalidInput(format!(
            "Profile name must be 1-{MAX_NAME_LEN} characters."
        )));
    }
    if payload.life < 1 || payload.life > MAX_STAT_VALUE {
        return Err(DbError::InvalidInput(
            "Life must be between 1 and 10,000,000.".to_string(),
        ));
    }
    if let Some(es) = payload.energy_shield {
        if !(0..=MAX_STAT_VALUE).contains(&es) {
            return Err(DbError::InvalidInput(
                "Energy Shield must be between 0 and 10,000,000.".to_string(),
            ));
        }
    }
    if let Some(armour) = payload.armour {
        if !(0..=MAX_STAT_VALUE).contains(&armour) {
            return Err(DbError::InvalidInput(
                "Armour must be between 0 and 10,000,000.".to_string(),
            ));
        }
    }

    for (label, stat) in [
        ("Fire", &payload.res.fire),
        ("Cold", &payload.res.cold),
        ("Lightning", &payload.res.lightning),
        ("Chaos", &payload.res.chaos),
    ] {
        if !(MIN_RES_TOTAL..=MAX_RES_TOTAL).contains(&stat.total) {
            return Err(DbError::InvalidInput(format!(
                "{label} total resistance must be between {MIN_RES_TOTAL} and {MAX_RES_TOTAL}."
            )));
        }
        if !(MIN_RES_CAP..=MAX_RES_CAP).contains(&stat.cap) {
            return Err(DbError::InvalidInput(format!(
                "{label} resistance cap must be between {MIN_RES_CAP} and {MAX_RES_CAP}."
            )));
        }
    }

    let mut clean_avoid: Vec<String> = Vec::new();
    for id in &payload.avoid {
        if !ALLOWED_MOD_IDS.contains(&id.as_str()) {
            return Err(DbError::InvalidInput(format!("Invalid modifier ID: {id}.")));
        }
        if !clean_avoid.contains(id) {
            clean_avoid.push(id.clone());
        }
    }
    clean_avoid.sort();

    Ok((trimmed.to_string(), clean_avoid))
}

fn read_user_version(conn: &Connection) -> Result<u32, DbError> {
    let ver: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(ver)
}

fn init_schema(conn: &mut Connection) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS profiles (
            id TEXT PRIMARY KEY,
            revision INTEGER NOT NULL,
            name TEXT NOT NULL,
            name_lower TEXT NOT NULL UNIQUE,
            life INTEGER NOT NULL,
            energy_shield INTEGER NULL,
            armour INTEGER NULL,
            fire_total INTEGER NOT NULL,
            fire_cap INTEGER NOT NULL,
            cold_total INTEGER NOT NULL,
            cold_cap INTEGER NOT NULL,
            lightning_total INTEGER NOT NULL,
            lightning_cap INTEGER NOT NULL,
            chaos_total INTEGER NOT NULL,
            chaos_cap INTEGER NOT NULL,
            uses_armour INTEGER NOT NULL,
            needs_cooldown INTEGER NOT NULL,
            uses_elemental_damage INTEGER NOT NULL,
            model_supported INTEGER NOT NULL,
            avoid_json TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS settings (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            active_profile_id TEXT NULL REFERENCES profiles(id) ON DELETE SET NULL,
            game_patch TEXT NOT NULL,
            display_mode TEXT NOT NULL,
            shortcut TEXT NOT NULL,
            corner TEXT NOT NULL,
            duration_sec INTEGER NOT NULL,
            onboarding_dismissed INTEGER NOT NULL
        );

        INSERT OR IGNORE INTO settings (
            id, active_profile_id, game_patch, display_mode, shortcut, corner, duration_sec, onboarding_dismissed
        ) VALUES (1, NULL, 'poe2-1.0.1-en', 'overlay', 'Alt+D', 'top-right', 8, 0);

        PRAGMA user_version = 1;
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn configure_connection(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        PRAGMA cache_size = -1024;
        PRAGMA temp_store = MEMORY;
        PRAGMA mmap_size = 0;
        ",
    )?;
    Ok(())
}

fn open_ephemeral(db_path: PathBuf, backup_dir: PathBuf, reason: String) -> DatabaseManager {
    let mut conn = Connection::open_in_memory().expect("in-memory SQLite must succeed");
    let _ = configure_connection(&conn);
    init_schema(&mut conn).expect("in-memory schema initialization must succeed");
    DatabaseManager {
        conn,
        db_path,
        backup_dir,
        startup_mode: DbStartupMode::Ephemeral { reason },
    }
}

fn copy_backup(db_path: &Path, backup_dir: &Path, schema_ver: u32) -> Result<PathBuf, DbError> {
    fs::create_dir_all(backup_dir)?;
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
    let filename = format!("exilense-v{schema_ver}-{ts}.db");
    let target = backup_dir.join(filename);
    fs::copy(db_path, &target)?;
    Ok(target)
}

fn probe_writable(dir: &Path) -> Result<(), std::io::Error> {
    let probe = dir.join(format!(".exilense-write-probe-{}", Uuid::new_v4()));
    fs::write(&probe, b"ok")?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

impl DatabaseManager {
    pub fn open_at(db_dir: &Path) -> Self {
        let db_path = db_dir.join("exilense.db");
        let backup_dir = db_dir.join("backups");

        if let Err(err) = fs::create_dir_all(db_dir) {
            return open_ephemeral(
                db_path,
                backup_dir,
                format!("Data directory is not writable ({err}). Running in temporary mode."),
            );
        }

        if let Err(err) = probe_writable(db_dir) {
            return open_ephemeral(
                db_path,
                backup_dir,
                format!("Data directory is read-only ({err}). Running in temporary mode."),
            );
        }

        if db_path.exists() {
            // Inspect schema version read-only first so we never mutate a newer DB file.
            let ro_flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
            match Connection::open_with_flags(&db_path, ro_flags) {
                Ok(ro_conn) => {
                    let version = match read_user_version(&ro_conn) {
                        Ok(v) => v,
                        Err(err) => {
                            return open_ephemeral(
                                db_path,
                                backup_dir,
                                format!("Could not read database version ({err}). Running in temporary mode."),
                            );
                        }
                    };
                    drop(ro_conn);

                    if version > CURRENT_SCHEMA_VERSION {
                        return open_ephemeral(
                            db_path,
                            backup_dir,
                            format!(
                                "Existing database schema v{version} is newer than supported v{CURRENT_SCHEMA_VERSION}. Original file was left untouched."
                            ),
                        );
                    }

                    if version > 0 && version < CURRENT_SCHEMA_VERSION {
                        if let Err(err) = copy_backup(&db_path, &backup_dir, version) {
                            return open_ephemeral(
                                db_path,
                                backup_dir,
                                format!("Pre-migration backup failed ({err}). Running in temporary mode."),
                            );
                        }
                    }
                }
                Err(err) => {
                    return open_ephemeral(
                        db_path,
                        backup_dir,
                        format!("Could not inspect existing database ({err}). Running in temporary mode."),
                    );
                }
            }
        }

        let mut conn = match Connection::open(&db_path) {
            Ok(c) => c,
            Err(err) => {
                return open_ephemeral(
                    db_path,
                    backup_dir,
                    format!("Could not open SQLite database ({err}). Running in temporary mode."),
                );
            }
        };

        if let Err(err) = configure_connection(&conn) {
            return open_ephemeral(
                db_path,
                backup_dir,
                format!("Could not configure SQLite ({err}). Running in temporary mode."),
            );
        }

        if let Err(err) = init_schema(&mut conn) {
            return open_ephemeral(
                db_path,
                backup_dir,
                format!("Database migration failed ({err}). Original file preserved; running in temporary mode."),
            );
        }

        DatabaseManager {
            conn,
            db_path,
            backup_dir,
            startup_mode: DbStartupMode::Persistent,
        }
    }

    pub fn status(&self) -> DbStatus {
        let schema_version = read_user_version(&self.conn).unwrap_or(CURRENT_SCHEMA_VERSION);
        match &self.startup_mode {
            DbStartupMode::Persistent => DbStatus {
                mode: "persistent".to_string(),
                schema_version,
                reason: None,
            },
            DbStartupMode::Ephemeral { reason } => DbStatus {
                mode: "ephemeral".to_string(),
                schema_version,
                reason: Some(reason.clone()),
            },
        }
    }

    pub fn list_profiles(&self) -> Result<Vec<Profile>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, revision, name, life, energy_shield, armour,
                    fire_total, fire_cap, cold_total, cold_cap,
                    lightning_total, lightning_cap, chaos_total, chaos_cap,
                    uses_armour, needs_cooldown, uses_elemental_damage, model_supported,
                    avoid_json, updated_at
             FROM profiles
             ORDER BY name_lower ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            let avoid_json: String = row.get(18)?;
            let avoid: Vec<String> = serde_json::from_str(&avoid_json).unwrap_or_default();
            Ok(Profile {
                id: row.get(0)?,
                revision: row.get(1)?,
                name: row.get(2)?,
                life: row.get(3)?,
                energy_shield: row.get(4)?,
                armour: row.get(5)?,
                res: ProfileResistances {
                    fire: ResistanceStat {
                        total: row.get(6)?,
                        cap: row.get(7)?,
                    },
                    cold: ResistanceStat {
                        total: row.get(8)?,
                        cap: row.get(9)?,
                    },
                    lightning: ResistanceStat {
                        total: row.get(10)?,
                        cap: row.get(11)?,
                    },
                    chaos: ResistanceStat {
                        total: row.get(12)?,
                        cap: row.get(13)?,
                    },
                },
                uses_armour: row.get::<_, i64>(14)? != 0,
                needs_cooldown: row.get::<_, i64>(15)? != 0,
                uses_elemental_damage: row.get::<_, i64>(16)? != 0,
                model_supported: row.get::<_, i64>(17)? != 0,
                avoid,
                updated_at: row.get(19)?,
            })
        })?;

        let mut profiles = Vec::new();
        for item in rows {
            profiles.push(item?);
        }
        Ok(profiles)
    }

    pub fn save_profile(&mut self, payload: SaveProfilePayload) -> Result<Profile, DbError> {
        let (clean_name, clean_avoid) = validate_profile_payload(&payload)?;
        let name_lower = clean_name.to_lowercase();
        let avoid_json = serde_json::to_string(&clean_avoid)
            .map_err(|err| DbError::InvalidInput(err.to_string()))?;
        let now = Utc::now().to_rfc3339();

        let id = payload.id.unwrap_or_else(|| Uuid::new_v4().to_string());

        let dup: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM profiles WHERE name_lower = ?1 AND id != ?2",
                params![name_lower, id],
                |row| row.get(0),
            )
            .optional()?;
        if dup.is_some() {
            return Err(DbError::DuplicateName);
        }

        let existing_rev: Option<i64> = self
            .conn
            .query_row(
                "SELECT revision FROM profiles WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;

        let next_rev = existing_rev.map(|r| r + 1).unwrap_or(1);

        if existing_rev.is_some() {
            self.conn.execute(
                "UPDATE profiles SET
                    revision = ?1, name = ?2, name_lower = ?3,
                    life = ?4, energy_shield = ?5, armour = ?6,
                    fire_total = ?7, fire_cap = ?8, cold_total = ?9, cold_cap = ?10,
                    lightning_total = ?11, lightning_cap = ?12, chaos_total = ?13, chaos_cap = ?14,
                    uses_armour = ?15, needs_cooldown = ?16, uses_elemental_damage = ?17,
                    model_supported = ?18, avoid_json = ?19, updated_at = ?20
                 WHERE id = ?21",
                params![
                    next_rev,
                    clean_name,
                    name_lower,
                    payload.life,
                    payload.energy_shield,
                    payload.armour,
                    payload.res.fire.total,
                    payload.res.fire.cap,
                    payload.res.cold.total,
                    payload.res.cold.cap,
                    payload.res.lightning.total,
                    payload.res.lightning.cap,
                    payload.res.chaos.total,
                    payload.res.chaos.cap,
                    i64::from(payload.uses_armour),
                    i64::from(payload.needs_cooldown),
                    i64::from(payload.uses_elemental_damage),
                    i64::from(payload.model_supported),
                    avoid_json,
                    now,
                    id,
                ],
            )?;
        } else {
            self.conn.execute(
                "INSERT INTO profiles (
                    id, revision, name, name_lower, life, energy_shield, armour,
                    fire_total, fire_cap, cold_total, cold_cap,
                    lightning_total, lightning_cap, chaos_total, chaos_cap,
                    uses_armour, needs_cooldown, uses_elemental_damage,
                    model_supported, avoid_json, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
                params![
                    id,
                    next_rev,
                    clean_name,
                    name_lower,
                    payload.life,
                    payload.energy_shield,
                    payload.armour,
                    payload.res.fire.total,
                    payload.res.fire.cap,
                    payload.res.cold.total,
                    payload.res.cold.cap,
                    payload.res.lightning.total,
                    payload.res.lightning.cap,
                    payload.res.chaos.total,
                    payload.res.chaos.cap,
                    i64::from(payload.uses_armour),
                    i64::from(payload.needs_cooldown),
                    i64::from(payload.uses_elemental_damage),
                    i64::from(payload.model_supported),
                    avoid_json,
                    now,
                ],
            )?;
        }

        Ok(Profile {
            id,
            revision: next_rev,
            name: clean_name,
            life: payload.life,
            energy_shield: payload.energy_shield,
            armour: payload.armour,
            res: payload.res,
            uses_armour: payload.uses_armour,
            needs_cooldown: payload.needs_cooldown,
            uses_elemental_damage: payload.uses_elemental_damage,
            model_supported: payload.model_supported,
            avoid: clean_avoid,
            updated_at: now,
        })
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), DbError> {
        let deleted = self
            .conn
            .execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
        if deleted == 0 {
            return Err(DbError::NotFound);
        }
        Ok(())
    }

    pub fn get_settings(&self) -> Result<AppSettings, DbError> {
        let row = self.conn.query_row(
            "SELECT active_profile_id, game_patch, display_mode, shortcut, corner, duration_sec, onboarding_dismissed
             FROM settings WHERE id = 1",
            [],
            |row| {
                Ok(AppSettings {
                    active_profile_id: row.get(0)?,
                    game_patch: row.get(1)?,
                    display_mode: row.get(2)?,
                    shortcut: row.get(3)?,
                    corner: row.get(4)?,
                    duration_sec: row.get(5)?,
                    onboarding_dismissed: row.get::<_, i64>(6)? != 0,
                })
            },
        )?;
        Ok(row)
    }

    pub fn set_active_profile(&mut self, id: Option<String>) -> Result<AppSettings, DbError> {
        if let Some(ref pid) = id {
            let exists: Option<String> = self
                .conn
                .query_row("SELECT id FROM profiles WHERE id = ?1", params![pid], |r| {
                    r.get(0)
                })
                .optional()?;
            if exists.is_none() {
                return Err(DbError::NotFound);
            }
        }
        self.conn.execute(
            "UPDATE settings SET active_profile_id = ?1 WHERE id = 1",
            params![id],
        )?;
        self.get_settings()
    }

    pub fn update_settings(&mut self, patch: SettingsPatch) -> Result<AppSettings, DbError> {
        let current = self.get_settings()?;
        let next_mode = patch.display_mode.unwrap_or(current.display_mode);
        if next_mode != "overlay" && next_mode != "window" {
            return Err(DbError::InvalidInput("Invalid displayMode.".to_string()));
        }
        let next_corner = patch.corner.unwrap_or(current.corner);
        if !["top-right", "top-left", "bottom-right", "bottom-left"].contains(&next_corner.as_str())
        {
            return Err(DbError::InvalidInput("Invalid overlay corner.".to_string()));
        }
        let next_duration = patch.duration_sec.unwrap_or(current.duration_sec);
        if ![4, 8, 15].contains(&next_duration) {
            return Err(DbError::InvalidInput("Invalid overlay durationSec.".to_string()));
        }
        let next_patch = patch.game_patch.unwrap_or(current.game_patch);
        let next_shortcut = patch.shortcut.unwrap_or(current.shortcut);
        let next_onboarding = patch
            .onboarding_dismissed
            .unwrap_or(current.onboarding_dismissed);

        self.conn.execute(
            "UPDATE settings SET
                game_patch = ?1,
                display_mode = ?2,
                shortcut = ?3,
                corner = ?4,
                duration_sec = ?5,
                onboarding_dismissed = ?6
             WHERE id = 1",
            params![
                next_patch,
                next_mode,
                next_shortcut,
                next_corner,
                next_duration,
                i64::from(next_onboarding),
            ],
        )?;
        self.get_settings()
    }

    pub fn create_backup(&self) -> Result<BackupEntry, DbError> {
        if !matches!(self.startup_mode, DbStartupMode::Persistent) {
            return Err(DbError::Ephemeral(
                "Backups are disabled in temporary mode.".to_string(),
            ));
        }
        let ver = read_user_version(&self.conn)?;
        let path = copy_backup(&self.db_path, &self.backup_dir, ver)?;
        let meta = fs::metadata(&path)?;
        Ok(BackupEntry {
            filename: path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string(),
            schema_version: Some(ver),
            created_at: Utc::now().to_rfc3339(),
            size_bytes: meta.len(),
        })
    }

    pub fn list_backups(&self) -> Result<Vec<BackupEntry>, DbError> {
        if !self.backup_dir.exists() {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        for item in fs::read_dir(&self.backup_dir)? {
            let entry = item?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("db") {
                continue;
            }
            let filename = match path.file_name().and_then(|n| n.to_str()) {
                Some(name) => name.to_string(),
                None => continue,
            };
            let meta = entry.metadata()?;
            let schema_version = Connection::open_with_flags(
                &path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                    | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .ok()
            .and_then(|c| read_user_version(&c).ok());

            let created_at = meta
                .modified()
                .ok()
                .map(|t| chrono::DateTime::<Utc>::from(t).to_rfc3339())
                .unwrap_or_default();
            entries.push(BackupEntry {
                filename,
                schema_version,
                created_at,
                size_bytes: meta.len(),
            });
        }
        entries.sort_by(|a, b| b.filename.cmp(&a.filename));
        Ok(entries)
    }

    pub fn restore_backup(&mut self, filename: &str) -> Result<DbStatus, DbError> {
        if !matches!(self.startup_mode, DbStartupMode::Persistent) {
            return Err(DbError::Ephemeral(
                "Cannot restore backups in temporary mode.".to_string(),
            ));
        }
        if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
            return Err(DbError::InvalidInput("Invalid backup filename.".to_string()));
        }
        let backup_path = self.backup_dir.join(filename);
        if !backup_path.exists() {
            return Err(DbError::BackupNotFound);
        }

        let ro = Connection::open_with_flags(
            &backup_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let version = read_user_version(&ro)?;
        drop(ro);
        if version > CURRENT_SCHEMA_VERSION {
            return Err(DbError::BackupNewerSchema);
        }

        fs::copy(&backup_path, &self.db_path)?;
        let mut conn = Connection::open(&self.db_path)?;
        configure_connection(&conn)?;
        init_schema(&mut conn)?;
        self.conn = conn;
        Ok(self.status())
    }

    pub fn factory_reset(&mut self) -> Result<(), DbError> {
        if matches!(self.startup_mode, DbStartupMode::Persistent) {
            if self.backup_dir.exists() {
                let _ = fs::remove_dir_all(&self.backup_dir);
            }
            let tmp = Connection::open_in_memory()?;
            self.conn = tmp;
            if self.db_path.exists() {
                let _ = fs::remove_file(&self.db_path);
            }
            let mut fresh = Connection::open(&self.db_path)?;
            configure_connection(&fresh)?;
            init_schema(&mut fresh)?;
            self.conn = fresh;
        } else {
            let mut fresh = Connection::open_in_memory()?;
            configure_connection(&fresh)?;
            init_schema(&mut fresh)?;
            self.conn = fresh;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample_payload(name: &str) -> SaveProfilePayload {
        SaveProfilePayload {
            id: None,
            name: name.to_string(),
            life: 3200,
            energy_shield: Some(0),
            armour: None,
            res: ProfileResistances {
                fire: ResistanceStat { total: 95, cap: 75 },
                cold: ResistanceStat { total: 62, cap: 75 },
                lightning: ResistanceStat { total: 75, cap: 75 },
                chaos: ResistanceStat { total: -10, cap: 75 },
            },
            uses_armour: true,
            needs_cooldown: false,
            uses_elemental_damage: false,
            model_supported: true,
            avoid: vec!["W8".to_string()],
        }
    }

    #[test]
    fn persists_profiles_restores_active_and_clears_on_delete_qa07_qa19() {
        let dir = tempdir().unwrap();
        let mut db = DatabaseManager::open_at(dir.path());
        assert_eq!(db.status().mode, "persistent");

        let created = db.save_profile(sample_payload("Duelist Bleed")).unwrap();
        assert_eq!(created.revision, 1);
        assert_eq!(created.energy_shield, Some(0));
        assert_eq!(created.armour, None);

        // Case-insensitive duplicate rejected
        assert!(matches!(
            db.save_profile(sample_payload("duelist bleed")),
            Err(DbError::DuplicateName)
        ));

        let mut edit = sample_payload("Duelist Bleed");
        edit.id = Some(created.id.clone());
        edit.life = 4000;
        let updated = db.save_profile(edit).unwrap();
        assert_eq!(updated.revision, 2);

        db.set_active_profile(Some(created.id.clone())).unwrap();
        drop(db);

        // Reopen and verify persistence
        let mut reopened = DatabaseManager::open_at(dir.path());
        assert_eq!(reopened.get_settings().unwrap().active_profile_id, Some(created.id.clone()));

        // Verify no raw marker strings or clipboard columns exist in DB file
        let bytes = fs::read(dir.path().join("exilense.db")).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("Item Class: Waystones"));
        assert!(!text.contains("hotkey_enabled"));

        reopened.delete_profile(&created.id).unwrap();
        assert_eq!(reopened.get_settings().unwrap().active_profile_id, None);
    }

    #[test]
    fn opens_ephemeral_when_schema_is_newer_without_touching_file_qa20() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("exilense.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("CREATE TABLE sentinel (v INTEGER); INSERT INTO sentinel VALUES (99); PRAGMA user_version = 99;")
                .unwrap();
        }
        let before = fs::read(&db_path).unwrap();

        let db = DatabaseManager::open_at(dir.path());
        assert_eq!(db.status().mode, "ephemeral");
        assert_eq!(fs::read(&db_path).unwrap(), before);
    }

    #[test]
    fn backup_restore_and_factory_reset_work_safely_qa20() {
        let dir = tempdir().unwrap();
        let mut db = DatabaseManager::open_at(dir.path());
        let p1 = db.save_profile(sample_payload("Alpha")).unwrap();
        let backup = db.create_backup().unwrap();
        db.delete_profile(&p1.id).unwrap();
        assert!(db.list_profiles().unwrap().is_empty());

        db.restore_backup(&backup.filename).unwrap();
        assert_eq!(db.list_profiles().unwrap().len(), 1);

        db.factory_reset().unwrap();
        assert!(db.list_profiles().unwrap().is_empty());
        assert!(db.list_backups().unwrap().is_empty());
    }

    #[test]
    fn configures_bounded_sqlite_memory_pragmas() {
        let dir = tempdir().unwrap();
        let db = DatabaseManager::open_at(dir.path());
        let cache_size: i64 = db
            .conn
            .query_row("PRAGMA cache_size", [], |row| row.get(0))
            .unwrap();
        let mmap_size: i64 = db
            .conn
            .query_row("PRAGMA mmap_size", [], |row| row.get(0))
            .unwrap();
        let temp_store: i64 = db
            .conn
            .query_row("PRAGMA temp_store", [], |row| row.get(0))
            .unwrap();
        assert_eq!(cache_size, -1024);
        assert_eq!(mmap_size, 0);
        assert_eq!(temp_store, 2);
    }
}
