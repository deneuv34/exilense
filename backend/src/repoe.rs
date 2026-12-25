use crate::error::{BackendError, Result};
use crate::markup::strip_poe2_markup;
use crate::model::{
    BaseItemInput, BuffInput, ItemClassInput, ModInput, ModSpawnWeightInput, ModStatInput,
    SkillGemInput, SnapshotInput, StatTranslationInput, UniqueInput,
};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

pub const POE2_MOD_DOMAINS: &[&str] = &[
    "area",
    "item",
    "flask",
    "tablet",
    "atlas",
    "desecrated",
    "crafted",
    "ultimatum_key",
    "sanctum_relic",
    "map_device",
    "monster",
    "chest",
    "strongbox",
    "expedition_relic",
];

pub const STAT_TRANSLATION_FILES: &[&str] = &[
    "map_stat_descriptions.json",
    "endgame_map_stat_descriptions.json",
    "tablet_stat_descriptions.json",
    "atlas_stat_descriptions.json",
];

pub const CORE_STAT_DESCRIPTIONS_FILE: &str = "stat_descriptions.json";

fn null_to_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Deserialize)]
struct RawItemClass {
    #[serde(default, deserialize_with = "null_to_default")]
    name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    category: String,
}

#[derive(Debug, Deserialize)]
struct RawModStat {
    #[serde(default, deserialize_with = "null_to_default")]
    id: String,
    #[serde(default, deserialize_with = "null_to_default")]
    min: i64,
    #[serde(default, deserialize_with = "null_to_default")]
    max: i64,
}

#[derive(Debug, Deserialize)]
struct RawSpawnWeight {
    #[serde(default, deserialize_with = "null_to_default")]
    tag: String,
    #[serde(default, deserialize_with = "null_to_default")]
    weight: i64,
}

#[derive(Debug, Deserialize)]
struct RawMod {
    #[serde(default, deserialize_with = "null_to_default")]
    domain: String,
    #[serde(default, deserialize_with = "null_to_default")]
    generation_type: String,
    #[serde(default, deserialize_with = "null_to_default")]
    name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    required_level: i64,
    #[serde(default, deserialize_with = "null_to_default")]
    groups: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    stats: Vec<RawModStat>,
    #[serde(default, deserialize_with = "null_to_default")]
    spawn_weights: Vec<RawSpawnWeight>,
}

#[derive(Debug, Deserialize)]
struct RawBaseItem {
    #[serde(default, deserialize_with = "null_to_default")]
    name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    item_class: String,
    #[serde(default, deserialize_with = "null_to_default")]
    domain: String,
    #[serde(default, deserialize_with = "null_to_default")]
    drop_level: i64,
    #[serde(default, deserialize_with = "null_to_default")]
    release_state: String,
    #[serde(default, deserialize_with = "null_to_default")]
    tags: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    implicits: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    properties: Map<String, Value>,
}

#[derive(Debug, Deserialize)]
struct RawUnique {
    #[serde(default, deserialize_with = "null_to_default")]
    id: String,
    #[serde(default, deserialize_with = "null_to_default")]
    name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    item_class: String,
    #[serde(default, deserialize_with = "null_to_default")]
    is_alternate_art: bool,
}

#[derive(Debug, Deserialize)]
struct RawSkillGemBaseItem {
    #[serde(default, deserialize_with = "null_to_default")]
    display_name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    release_state: String,
}

#[derive(Debug, Deserialize)]
struct RawSkillGem {
    #[serde(default)]
    base_item: Option<RawSkillGemBaseItem>,
    #[serde(default, deserialize_with = "null_to_default")]
    display_name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    release_state: String,
    #[serde(default, deserialize_with = "null_to_default")]
    gem_type: String,
    #[serde(default, deserialize_with = "null_to_default")]
    color: String,
    #[serde(default, deserialize_with = "null_to_default")]
    crafting_level: i64,
    #[serde(default, deserialize_with = "null_to_default")]
    grants_skills: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawBuff {
    #[serde(default, deserialize_with = "null_to_default")]
    name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    category: String,
    #[serde(default, deserialize_with = "null_to_default")]
    description: String,
    #[serde(default, deserialize_with = "null_to_default")]
    invisible: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    removable: bool,
    #[serde(default)]
    stats: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RawStatTranslationVariant {
    #[serde(default, deserialize_with = "null_to_default")]
    condition: Vec<Value>,
    #[serde(default, deserialize_with = "null_to_default")]
    index_handlers: Vec<Value>,
    #[serde(default, deserialize_with = "null_to_default")]
    string: String,
}

#[derive(Debug, Deserialize)]
struct RawTradeStat {
    #[serde(default, deserialize_with = "null_to_default")]
    id: String,
}

#[derive(Debug, Deserialize)]
struct RawStatTranslationEntry {
    #[serde(default, deserialize_with = "null_to_default")]
    ids: Vec<String>,
    #[serde(rename = "English", default, deserialize_with = "null_to_default")]
    english: Vec<RawStatTranslationVariant>,
    #[serde(default, deserialize_with = "null_to_default")]
    trade_stats: Vec<RawTradeStat>,
}

pub struct RawRePoEFiles {
    pub version_txt: String,
    pub item_classes_json: String,
    pub mods_json: String,
    pub base_items_json: String,
    pub uniques_json: String,
    pub skill_gems_json: String,
    pub buffs_json: String,
    pub stat_translation_files: Vec<(String, String)>,
    pub core_stat_descriptions_json: Option<String>,
}

pub fn parse_version(raw: &str) -> Result<String> {
    let version = raw.trim();
    if version.is_empty() {
        return Err(BackendError::Parse("empty version.txt".to_string()));
    }
    Ok(version.to_string())
}

pub fn parse_item_classes(raw: &str) -> Result<Vec<ItemClassInput>> {
    let parsed: BTreeMap<String, RawItemClass> = serde_json::from_str(raw)?;
    Ok(parsed
        .into_iter()
        .map(|(id, item)| ItemClassInput {
            id,
            name: strip_poe2_markup(&item.name).trim().to_string(),
            category: strip_poe2_markup(&item.category).trim().to_string(),
        })
        .collect())
}

pub fn is_poe2_mod_domain(domain: &str) -> bool {
    POE2_MOD_DOMAINS.contains(&domain)
}

pub fn parse_mods(raw: &str) -> Result<Vec<ModInput>> {
    let parsed: BTreeMap<String, RawMod> = serde_json::from_str(raw)?;
    let mut out = Vec::new();
    for (id, raw_mod) in parsed {
        if !is_poe2_mod_domain(&raw_mod.domain) {
            continue;
        }
        let is_waystone = raw_mod.domain == "area"
            && matches!(raw_mod.generation_type.as_str(), "prefix" | "suffix")
            && raw_mod.spawn_weights.iter().any(|weight| weight.weight > 0);
        let stats = raw_mod
            .stats
            .into_iter()
            .filter(|s| !s.id.is_empty())
            .map(|s| ModStatInput {
                stat_id: s.id,
                min_val: s.min,
                max_val: s.max,
            })
            .collect();
        let spawn_weights = raw_mod
            .spawn_weights
            .into_iter()
            .filter(|w| !w.tag.is_empty())
            .map(|w| ModSpawnWeightInput {
                tag: w.tag,
                weight: w.weight,
            })
            .collect();
        out.push(
            ModInput {
                id,
                domain: raw_mod.domain,
                generation_type: raw_mod.generation_type,
                name: strip_poe2_markup(&raw_mod.name).trim().to_string(),
                required_level: raw_mod.required_level,
                groups: raw_mod.groups,
                is_waystone,
                stats,
                spawn_weights,
            }
            .normalized(),
        );
    }
    Ok(out)
}

pub fn parse_base_items(raw: &str) -> Result<Vec<BaseItemInput>> {
    let parsed: BTreeMap<String, RawBaseItem> = serde_json::from_str(raw)?;
    let mut out = Vec::new();
    for (id, item) in parsed {
        let name = strip_poe2_markup(&item.name).trim().to_string();
        if name.is_empty() {
            continue;
        }
        let mut properties = Map::new();
        for (key, value) in item.properties {
            if value.is_null() {
                continue;
            }
            let cleaned = if key == "description" {
                match value {
                    Value::String(text) => {
                        Value::String(strip_poe2_markup(&text).trim().to_string())
                    }
                    other => other,
                }
            } else {
                value
            };
            properties.insert(key, cleaned);
        }
        out.push(BaseItemInput {
            id,
            name,
            item_class: item.item_class,
            domain: item.domain,
            drop_level: item.drop_level,
            release_state: item.release_state,
            tags: item.tags,
            implicits: item.implicits,
            properties,
        });
    }
    Ok(out)
}

pub fn parse_uniques(raw: &str) -> Result<Vec<UniqueInput>> {
    let parsed: BTreeMap<String, RawUnique> = serde_json::from_str(raw)?;
    let mut entries: Vec<(u64, String, RawUnique)> = parsed
        .into_iter()
        .map(|(key, val)| {
            let numeric = key.parse::<u64>().unwrap_or(u64::MAX);
            (numeric, key, val)
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut grouped: BTreeMap<String, Vec<RawUnique>> = BTreeMap::new();
    for (_, _, item) in entries {
        let id = item.id.trim().to_string();
        let name = strip_poe2_markup(&item.name).trim().to_string();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        grouped.entry(id).or_default().push(RawUnique {
            id: item.id.trim().to_string(),
            name,
            item_class: item.item_class,
            is_alternate_art: item.is_alternate_art,
        });
    }

    let mut out = Vec::new();
    for (base_id, mut group) in grouped {
        group.sort_by_key(|item| item.is_alternate_art);
        let mut primary_taken = false;
        let mut alt_count = 0usize;

        for item in group {
            if !item.is_alternate_art {
                if !primary_taken {
                    primary_taken = true;
                    out.push(UniqueInput {
                        id: base_id.clone(),
                        name: item.name,
                        item_class: item.item_class,
                        is_alternate_art: false,
                    });
                }
            } else if !primary_taken {
                primary_taken = true;
                out.push(UniqueInput {
                    id: base_id.clone(),
                    name: item.name,
                    item_class: item.item_class,
                    is_alternate_art: true,
                });
            } else {
                alt_count += 1;
                let alt_id = if alt_count == 1 {
                    format!("{base_id}::alt")
                } else {
                    format!("{base_id}::alt::{alt_count}")
                };
                out.push(UniqueInput {
                    id: alt_id,
                    name: item.name,
                    item_class: item.item_class,
                    is_alternate_art: true,
                });
            }
        }
    }
    Ok(out)
}

pub fn parse_skill_gems(raw: &str) -> Result<Vec<SkillGemInput>> {
    let parsed: BTreeMap<String, RawSkillGem> = serde_json::from_str(raw)?;
    let mut out = Vec::new();
    for (id, gem) in parsed {
        let display_name = gem
            .base_item
            .as_ref()
            .map(|b| b.display_name.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(gem.display_name.as_str());
        let display_name = strip_poe2_markup(display_name).trim().to_string();
        if display_name.is_empty() {
            continue;
        }
        let release_state = gem
            .base_item
            .as_ref()
            .map(|b| b.release_state.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(gem.release_state.as_str())
            .to_string();
        out.push(SkillGemInput {
            id,
            display_name,
            gem_type: gem.gem_type,
            color: gem.color,
            crafting_level: gem.crafting_level,
            release_state,
            grants_skills: gem.grants_skills,
        });
    }
    Ok(out)
}

pub fn parse_buffs(raw: &str) -> Result<Vec<BuffInput>> {
    let parsed: BTreeMap<String, RawBuff> = serde_json::from_str(raw)?;
    Ok(parsed
        .into_iter()
        .map(|(id, buff)| BuffInput {
            id,
            name: strip_poe2_markup(&buff.name).trim().to_string(),
            category: strip_poe2_markup(&buff.category).trim().to_string(),
            description_plain: strip_poe2_markup(&buff.description).trim().to_string(),
            invisible: buff.invisible,
            removable: buff.removable,
            stats: buff.stats.unwrap_or_else(|| Value::Array(Vec::new())),
        })
        .collect())
}

pub fn parse_stat_translations(
    source_file: &str,
    raw: &str,
    stat_id_filter: Option<&HashSet<String>>,
) -> Result<Vec<StatTranslationInput>> {
    let entries: Vec<RawStatTranslationEntry> = serde_json::from_str(raw)?;
    let mut out = Vec::new();
    for entry in entries {
        if entry.ids.is_empty() {
            continue;
        }
        if let Some(allowed) = stat_id_filter {
            if !entry.ids.iter().any(|id| allowed.contains(id)) {
                continue;
            }
        }
        let trade_stat_id = entry
            .trade_stats
            .iter()
            .map(|t| t.id.trim())
            .find(|id| !id.is_empty())
            .map(str::to_string);
        for variant in entry.english {
            if variant.string.trim().is_empty() {
                continue;
            }
            let template_plain = strip_poe2_markup(&variant.string).trim().to_string();
            out.push(StatTranslationInput {
                source_file: source_file.to_string(),
                stat_ids: entry.ids.clone(),
                template_raw: variant.string,
                template_plain,
                trade_stat_id: trade_stat_id.clone(),
                conditions: Value::Array(variant.condition),
                handlers: Value::Array(variant.index_handlers),
            });
        }
    }
    Ok(out)
}

pub fn parse_repoe_snapshot(
    source_commit: String,
    source_repo: String,
    synced_at: Option<String>,
    files: &RawRePoEFiles,
) -> Result<SnapshotInput> {
    let game_version = parse_version(&files.version_txt)?;
    let item_classes = parse_item_classes(&files.item_classes_json)?;
    let mods = parse_mods(&files.mods_json)?;
    let base_items = parse_base_items(&files.base_items_json)?;
    let uniques = parse_uniques(&files.uniques_json)?;
    let skill_gems = parse_skill_gems(&files.skill_gems_json)?;
    let buffs = parse_buffs(&files.buffs_json)?;

    let waystone_stat_ids: HashSet<String> = mods
        .iter()
        .filter(|m| m.is_waystone)
        .flat_map(|m| m.stats.iter().map(|s| s.stat_id.clone()))
        .collect();

    let mut stat_translations = Vec::new();
    for (file_name, content) in &files.stat_translation_files {
        stat_translations.extend(parse_stat_translations(file_name, content, None)?);
    }
    if let Some(core_raw) = &files.core_stat_descriptions_json {
        if !waystone_stat_ids.is_empty() {
            stat_translations.extend(parse_stat_translations(
                CORE_STAT_DESCRIPTIONS_FILE,
                core_raw,
                Some(&waystone_stat_ids),
            )?);
        }
    }

    Ok(SnapshotInput {
        game_version,
        source_commit,
        source_repo,
        synced_at,
        item_classes,
        mods,
        stat_translations,
        base_items,
        uniques,
        skill_gems,
        buffs,
    })
}

#[cfg(feature = "sync")]
fn is_immutable_commit_sha(value: &str) -> bool {
    (7..=40).contains(&value.len()) && value.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(feature = "sync")]
pub async fn resolve_github_commit(
    client: &reqwest::Client,
    source_repo: &str,
    git_ref: &str,
) -> Result<String> {
    let trimmed_ref = git_ref.trim();
    let url = format!("https://api.github.com/repos/{source_repo}/commits/{trimmed_ref}");
    let response = client
        .get(&url)
        .header("Accept", "application/vnd.github.sha")
        .send()
        .await;

    match response {
        Ok(resp) if resp.status().is_success() => {
            let sha = resp.text().await?.trim().to_string();
            if is_immutable_commit_sha(&sha) {
                Ok(sha)
            } else {
                Err(BackendError::Upstream {
                    source_name: "github",
                    detail: format!(
                        "unexpected non-SHA commit response while resolving ref '{trimmed_ref}'"
                    ),
                })
            }
        }
        Ok(resp)
            if (resp.status().as_u16() == 403 || resp.status().as_u16() == 429)
                && is_immutable_commit_sha(trimmed_ref) =>
        {
            Ok(trimmed_ref.to_ascii_lowercase())
        }
        Ok(resp) => Err(BackendError::Upstream {
            source_name: "github",
            detail: format!(
                "failed to resolve ref '{trimmed_ref}' to an immutable commit SHA (HTTP {})",
                resp.status()
            ),
        }),
        Err(err) => Err(BackendError::Http(err)),
    }
}

#[cfg(feature = "sync")]
async fn fetch_raw_text(
    client: &reqwest::Client,
    url: &str,
    optional: bool,
) -> Result<Option<String>> {
    let resp = client.get(url).send().await?;
    if resp.status().as_u16() == 404 && optional {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(BackendError::Upstream {
            source_name: "repoe",
            detail: format!("GET {url} failed with HTTP {}", resp.status()),
        });
    }
    Ok(Some(resp.text().await?))
}

pub fn build_raw_file_url(source_repo: &str, source_commit: &str, relative_path: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/{}/{}/{}",
        source_repo.trim_matches('/'),
        source_commit.trim(),
        relative_path.trim_start_matches('/')
    )
}

#[cfg(feature = "sync")]
pub async fn fetch_repoe_snapshot(
    client: &reqwest::Client,
    source_repo: &str,
    source_commit: String,
) -> Result<SnapshotInput> {
    let version_url = build_raw_file_url(source_repo, &source_commit, "version.txt");
    let item_classes_url =
        build_raw_file_url(source_repo, &source_commit, "data/item_classes.json");
    let mods_url = build_raw_file_url(source_repo, &source_commit, "data/mods.json");
    let base_items_url = build_raw_file_url(source_repo, &source_commit, "data/base_items.json");
    let uniques_url = build_raw_file_url(source_repo, &source_commit, "data/uniques.json");
    let skill_gems_url = build_raw_file_url(source_repo, &source_commit, "data/skill_gems.json");
    let buffs_url = build_raw_file_url(source_repo, &source_commit, "data/buffs.json");
    let core_stats_url = build_raw_file_url(
        source_repo,
        &source_commit,
        &format!("data/stat_translations/{CORE_STAT_DESCRIPTIONS_FILE}"),
    );

    let (
        version_txt,
        item_classes_json,
        mods_json,
        base_items_json,
        uniques_json,
        skill_gems_json,
        buffs_json,
        core_stat_descriptions_json,
    ) = tokio::try_join!(
        fetch_raw_text(client, &version_url, false),
        fetch_raw_text(client, &item_classes_url, false),
        fetch_raw_text(client, &mods_url, false),
        fetch_raw_text(client, &base_items_url, false),
        fetch_raw_text(client, &uniques_url, false),
        fetch_raw_text(client, &skill_gems_url, false),
        fetch_raw_text(client, &buffs_url, true),
        fetch_raw_text(client, &core_stats_url, true),
    )?;

    let mut stat_translation_files = Vec::new();
    for file_name in STAT_TRANSLATION_FILES {
        let url = build_raw_file_url(
            source_repo,
            &source_commit,
            &format!("data/stat_translations/{file_name}"),
        );
        if let Some(content) = fetch_raw_text(client, &url, true).await? {
            stat_translation_files.push(((*file_name).to_string(), content));
        }
    }

    let raw_files = RawRePoEFiles {
        version_txt: version_txt.unwrap_or_default(),
        item_classes_json: item_classes_json.unwrap_or_else(|| "{}".to_string()),
        mods_json: mods_json.unwrap_or_else(|| "{}".to_string()),
        base_items_json: base_items_json.unwrap_or_else(|| "{}".to_string()),
        uniques_json: uniques_json.unwrap_or_else(|| "{}".to_string()),
        skill_gems_json: skill_gems_json.unwrap_or_else(|| "{}".to_string()),
        buffs_json: buffs_json.unwrap_or_else(|| "{}".to_string()),
        stat_translation_files,
        core_stat_descriptions_json,
    };

    parse_repoe_snapshot(source_commit, source_repo.to_string(), None, &raw_files)
}
