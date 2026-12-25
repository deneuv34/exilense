use crate::error::{BackendError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    ItemClass,
    Mod,
    BaseItem,
    Unique,
    SkillGem,
    Buff,
}

impl EntityType {
    pub const ALL: [EntityType; 6] = [
        EntityType::Unique,
        EntityType::SkillGem,
        EntityType::BaseItem,
        EntityType::Mod,
        EntityType::Buff,
        EntityType::ItemClass,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EntityType::ItemClass => "item_class",
            EntityType::Mod => "mod",
            EntityType::BaseItem => "base_item",
            EntityType::Unique => "unique",
            EntityType::SkillGem => "skill_gem",
            EntityType::Buff => "buff",
        }
    }

    pub fn parse(input: &str) -> Result<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "item_class" | "item_classes" | "itemclass" => Ok(EntityType::ItemClass),
            "mod" | "mods" => Ok(EntityType::Mod),
            "base_item" | "base_items" | "baseitem" => Ok(EntityType::BaseItem),
            "unique" | "uniques" => Ok(EntityType::Unique),
            "skill_gem" | "skill_gems" | "skillgem" | "gem" | "gems" => Ok(EntityType::SkillGem),
            "buff" | "buffs" => Ok(EntityType::Buff),
            other => Err(BackendError::InvalidFilter {
                field: "entity_type",
                value: other.to_string(),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeType {
    Added,
    Modified,
    Removed,
}

impl ChangeType {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeType::Added => "added",
            ChangeType::Modified => "modified",
            ChangeType::Removed => "removed",
        }
    }

    pub fn parse(input: &str) -> Result<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "added" => Ok(ChangeType::Added),
            "modified" => Ok(ChangeType::Modified),
            "removed" => Ok(ChangeType::Removed),
            other => Err(BackendError::InvalidFilter {
                field: "change_type",
                value: other.to_string(),
            }),
        }
    }
}

pub fn sha256_str(data: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn sha256_json(value: &Value) -> String {
    let canonical = serde_json::to_string(value).expect("canonical JSON value serializes");
    sha256_str(&canonical)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemClassInput {
    pub id: String,
    pub name: String,
    pub category: String,
}

impl ItemClassInput {
    pub fn canonical_value(&self) -> Value {
        json!({
            "category": self.category,
            "name": self.name,
        })
    }

    pub fn content_hash(&self) -> String {
        sha256_json(&self.canonical_value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModStatInput {
    pub stat_id: String,
    pub min_val: i64,
    pub max_val: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModSpawnWeightInput {
    pub tag: String,
    pub weight: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModInput {
    pub id: String,
    pub domain: String,
    pub generation_type: String,
    pub name: String,
    pub required_level: i64,
    pub groups: Vec<String>,
    pub is_waystone: bool,
    pub stats: Vec<ModStatInput>,
    pub spawn_weights: Vec<ModSpawnWeightInput>,
}

impl ModInput {
    pub fn normalized(mut self) -> Self {
        self.stats.sort();
        self.spawn_weights.sort();
        self
    }

    pub fn canonical_value(&self) -> Value {
        let mut stats = self.stats.clone();
        stats.sort();
        let mut weights = self.spawn_weights.clone();
        weights.sort();
        json!({
            "domain": self.domain,
            "generation_type": self.generation_type,
            "groups": self.groups,
            "is_waystone": self.is_waystone,
            "name": self.name,
            "required_level": self.required_level,
            "spawn_weights": weights,
            "stats": stats,
        })
    }

    pub fn content_hash(&self) -> String {
        sha256_json(&self.canonical_value())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatTranslationInput {
    pub source_file: String,
    pub stat_ids: Vec<String>,
    pub template_raw: String,
    pub template_plain: String,
    pub trade_stat_id: Option<String>,
    pub conditions: Value,
    pub handlers: Value,
}

impl StatTranslationInput {
    pub fn canonical_value(&self) -> Value {
        json!({
            "conditions": self.conditions,
            "handlers": self.handlers,
            "source_file": self.source_file,
            "stat_ids": self.stat_ids,
            "template_plain": self.template_plain,
            "template_raw": self.template_raw,
            "trade_stat_id": self.trade_stat_id,
        })
    }

    pub fn content_hash(&self) -> String {
        sha256_json(&self.canonical_value())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaseItemInput {
    pub id: String,
    pub name: String,
    pub item_class: String,
    pub domain: String,
    pub drop_level: i64,
    pub release_state: String,
    pub tags: Vec<String>,
    pub implicits: Vec<String>,
    pub properties: Map<String, Value>,
}

impl BaseItemInput {
    pub fn canonical_value(&self) -> Value {
        json!({
            "domain": self.domain,
            "drop_level": self.drop_level,
            "implicits": self.implicits,
            "item_class": self.item_class,
            "name": self.name,
            "properties": Value::Object(self.properties.clone()),
            "release_state": self.release_state,
            "tags": self.tags,
        })
    }

    pub fn content_hash(&self) -> String {
        sha256_json(&self.canonical_value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniqueInput {
    pub id: String,
    pub name: String,
    pub item_class: String,
    pub is_alternate_art: bool,
}

impl UniqueInput {
    pub fn canonical_value(&self) -> Value {
        json!({
            "is_alternate_art": self.is_alternate_art,
            "item_class": self.item_class,
            "name": self.name,
        })
    }

    pub fn content_hash(&self) -> String {
        sha256_json(&self.canonical_value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillGemInput {
    pub id: String,
    pub display_name: String,
    pub gem_type: String,
    pub color: String,
    pub crafting_level: i64,
    pub release_state: String,
    pub grants_skills: Vec<String>,
}

impl SkillGemInput {
    pub fn canonical_value(&self) -> Value {
        json!({
            "color": self.color,
            "crafting_level": self.crafting_level,
            "display_name": self.display_name,
            "gem_type": self.gem_type,
            "grants_skills": self.grants_skills,
            "release_state": self.release_state,
        })
    }

    pub fn content_hash(&self) -> String {
        sha256_json(&self.canonical_value())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuffInput {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description_plain: String,
    pub invisible: bool,
    pub removable: bool,
    pub stats: Value,
}

impl BuffInput {
    pub fn canonical_value(&self) -> Value {
        json!({
            "category": self.category,
            "description_plain": self.description_plain,
            "invisible": self.invisible,
            "name": self.name,
            "removable": self.removable,
            "stats": self.stats,
        })
    }

    pub fn content_hash(&self) -> String {
        sha256_json(&self.canonical_value())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotInput {
    pub game_version: String,
    pub source_commit: String,
    pub source_repo: String,
    pub synced_at: Option<String>,
    pub item_classes: Vec<ItemClassInput>,
    pub mods: Vec<ModInput>,
    pub stat_translations: Vec<StatTranslationInput>,
    pub base_items: Vec<BaseItemInput>,
    pub uniques: Vec<UniqueInput>,
    pub skill_gems: Vec<SkillGemInput>,
    pub buffs: Vec<BuffInput>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeCounts {
    pub added: usize,
    pub modified: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotSummary {
    pub item_classes: usize,
    pub mods: usize,
    pub waystone_mods: usize,
    pub stat_translations: usize,
    pub base_items: usize,
    pub uniques: usize,
    pub skill_gems: usize,
    pub buffs: usize,
    pub is_initial_baseline: bool,
    pub changes: ChangeCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub snapshot_id: i64,
    pub game_version: String,
    pub source_commit: String,
    pub already_synced: bool,
    pub is_initial_baseline: bool,
    pub summary: SnapshotSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchChangelogItemInput {
    pub section: String,
    pub entry_text: String,
    pub linked_entity_type: Option<String>,
    pub linked_entity_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatchChangelogInput {
    pub patch_version: String,
    pub title: String,
    pub released_at: Option<String>,
    pub source: String,
    pub source_url: String,
    pub body_markdown: String,
    pub fetched_at: Option<String>,
    pub items: Vec<PatchChangelogItemInput>,
}

impl PatchChangelogInput {
    pub fn content_hash(&self) -> String {
        sha256_str(self.body_markdown.trim())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangelogUpsertReport {
    pub patch_version: String,
    pub content_hash: String,
    pub revision_added: bool,
    pub skipped_lower_priority: bool,
    pub items_stored: usize,
    pub items_linked: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDataStatus {
    pub schema_version: u32,
    pub game_version: Option<String>,
    pub source_commit: Option<String>,
    pub source_repo: Option<String>,
    pub last_synced_at: Option<String>,
    pub snapshot_count: usize,
    pub changelog_count: usize,
    pub active_item_classes: usize,
    pub active_mods: usize,
    pub active_waystone_mods: usize,
    pub active_base_items: usize,
    pub active_uniques: usize,
    pub active_skill_gems: usize,
    pub active_buffs: usize,
    pub stat_translation_count: usize,
    pub history_event_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModStatRange {
    pub stat_id: String,
    pub min: i64,
    pub max: i64,
    pub template_plain: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaystoneModRecord {
    pub id: String,
    pub name: String,
    pub generation_type: String,
    pub required_level: i64,
    pub groups: Vec<String>,
    pub stats: Vec<ModStatRange>,
    pub first_seen_version: String,
    pub last_seen_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItemRecord {
    pub entity_type: String,
    pub id: String,
    pub name: String,
    pub category: String,
    pub summary: String,
    pub first_seen_version: String,
    pub last_seen_version: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotRecord {
    pub id: i64,
    pub game_version: String,
    pub source_commit: String,
    pub synced_at: String,
    pub summary: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEventRecord {
    pub id: i64,
    pub snapshot_id: i64,
    pub game_version: String,
    pub entity_type: String,
    pub entity_id: String,
    pub entity_name: String,
    pub change_type: String,
    pub old_hash: Option<String>,
    pub new_hash: Option<String>,
    pub diff: Value,
    pub recorded_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchChangelogSummary {
    pub patch_version: String,
    pub title: String,
    pub released_at: Option<String>,
    pub source: String,
    pub source_url: String,
    pub content_hash: String,
    pub fetched_at: String,
    pub item_count: usize,
    pub revision_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchChangelogItemRecord {
    pub id: i64,
    pub patch_version: String,
    pub section: String,
    pub entry_text: String,
    pub linked_entity_type: Option<String>,
    pub linked_entity_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchRevisionRecord {
    pub id: i64,
    pub patch_version: String,
    pub content_hash: String,
    pub body_markdown: String,
    pub recorded_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchChangelogDetail {
    pub summary: PatchChangelogSummary,
    pub body_markdown: String,
    pub items: Vec<PatchChangelogItemRecord>,
    pub revisions: Vec<PatchRevisionRecord>,
}
