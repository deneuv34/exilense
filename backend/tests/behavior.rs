use exilense_backend::changelog::{parse_ea_forum_threads, parse_wiki_patch_page};
use exilense_backend::markup::{strip_mediawiki_markup, strip_poe2_markup};
use exilense_backend::repoe::{
    parse_base_items, parse_buffs, parse_item_classes, parse_mods, parse_repoe_snapshot,
    parse_skill_gems, parse_uniques, parse_version, RawRePoEFiles,
};
use exilense_backend::{
    BackendError, BaseItemInput, BuffInput, GameDataStore, ItemClassInput, ModInput,
    ModSpawnWeightInput, ModStatInput, SkillGemInput, SnapshotInput, StatTranslationInput,
    UniqueInput, DEFAULT_SOURCE_REPO, SCHEMA_VERSION,
};
use serde_json::{json, Map};
use tempfile::tempdir;

fn sample_raw_repoe_files() -> RawRePoEFiles {
    RawRePoEFiles {
        version_txt: "  1.0.1.2.2 \n".to_string(),
        item_classes_json: r#"{
            "Waystone": {
                "name": "Waystones",
                "category": "[Endgame|Endgame Items]",
                "category_id": "Endgame"
            },
            "Amulet": {
                "name": "Amulets",
                "category": "Jewellery",
                "category_id": "Jewellery"
            }
        }"#
        .to_string(),
        mods_json: r#"{
            "MapMonsterFireDamage": {
                "domain": "area",
                "generation_type": "prefix",
                "name": "Burning",
                "required_level": 65,
                "groups": ["MapMonsterAddedFire"],
                "stats": [
                    { "id": "map_monsters_fire_damage_+%", "min": 15, "max": 25 },
                    { "id": "shared_monster_life_+%", "min": 20, "max": 30 }
                ],
                "spawn_weights": [
                    { "tag": "waystone", "weight": 1000 },
                    { "tag": "default", "weight": 0 }
                ]
            },
            "MapZeroWeightMod": {
                "domain": "area",
                "generation_type": "suffix",
                "name": "Disabled",
                "required_level": 1,
                "groups": ["Disabled"],
                "stats": [
                    { "id": "disabled_stat", "min": 1, "max": 2 }
                ],
                "spawn_weights": [
                    { "tag": "waystone", "weight": 0 }
                ]
            },
            "ItemStrengthMod": {
                "domain": "item",
                "generation_type": "suffix",
                "name": "of the Brute",
                "required_level": 12,
                "groups": ["Strength"],
                "stats": [
                    { "id": "additional_strength", "min": 10, "max": 15 }
                ],
                "spawn_weights": [
                    { "tag": "amulet", "weight": 1000 }
                ]
            },
            "LegacyDelveMod": {
                "domain": "delve",
                "generation_type": "prefix",
                "name": "Legacy",
                "required_level": 1,
                "groups": ["Delve"],
                "stats": [],
                "spawn_weights": [
                    { "tag": "default", "weight": 500 }
                ]
            }
        }"#
        .to_string(),
        base_items_json: r#"{
            "Metadata/Items/Amulets/StellarAmulet": {
                "name": "Stellar Amulet",
                "item_class": "Amulet",
                "domain": "item",
                "drop_level": 10,
                "release_state": "released",
                "tags": ["amulet", "default"],
                "implicits": ["ImplicitAllAttributes"],
                "properties": {
                    "armour": null,
                    "description": "Grants [Attributes|All Attributes] and [Spirit].",
                    "stack_size": 1
                }
            },
            "Metadata/Items/Internal/Unnamed": {
                "name": "   ",
                "item_class": "Amulet",
                "domain": "item",
                "drop_level": 1,
                "release_state": "unreleased",
                "tags": [],
                "implicits": [],
                "properties": {}
            }
        }"#
        .to_string(),
        uniques_json: r#"{
            "0": {
                "id": "Metadata/Items/Amulets/UniqueAstramentis",
                "name": "Astramentis",
                "item_class": "Amulet",
                "is_alternate_art": true
            },
            "1": {
                "id": "Metadata/Items/Amulets/UniqueAstramentis",
                "name": "Astramentis",
                "item_class": "Amulet",
                "is_alternate_art": false
            },
            "2": {
                "id": "Metadata/Items/Rings/UniqueToxicResidue",
                "name": "Toxic Residue",
                "item_class": "Ring",
                "is_alternate_art": false
            },
            "3": {
                "id": "Metadata/Items/Rings/UniqueToxicResidue",
                "name": "Toxic Residue Duplicate",
                "item_class": "Ring",
                "is_alternate_art": false
            }
        }"#
        .to_string(),
        skill_gems_json: r#"{
            "Metadata/Items/Gems/SkillGemFireball": {
                "base_item": {
                    "id": "Metadata/Items/Gems/SkillGemFireball",
                    "display_name": "Fireball",
                    "release_state": "released"
                },
                "gem_type": "Active",
                "color": "b",
                "crafting_level": 5,
                "grants_skills": ["FireballPlayer"]
            },
            "Metadata/Items/Gems/EmptyGem": {
                "base_item": null,
                "gem_type": "Support",
                "color": "r",
                "crafting_level": 1,
                "grants_skills": []
            }
        }"#
        .to_string(),
        buffs_json: r#"{
            "ignited_ground": {
                "name": "Ignited Ground",
                "category": "Ailment",
                "description": "Deals [Fire|Fire Damage] over time while [Ignited].",
                "invisible": false,
                "removable": true,
                "stats": ["base_fire_damage_to_deal_per_minute"]
            }
        }"#
        .to_string(),
        stat_translation_files: vec![(
            "map_stat_descriptions.json".to_string(),
            r##"[
                {
                    "ids": ["map_monsters_fire_damage_+%"],
                    "English": [
                        {
                            "condition": [{"min": 1}],
                            "format": ["+#%"],
                            "index_handlers": [[]],
                            "string": "Monsters deal {0}% extra [Fire|Fire Damage]"
                        }
                    ],
                    "trade_stats": [
                        { "id": "explicit.stat_fire_map", "text": "Monsters deal #% extra Fire Damage", "type": "explicit" }
                    ]
                }
            ]"##
            .to_string(),
        )],
        core_stat_descriptions_json: Some(
            r##"[
                {
                    "ids": ["shared_monster_life_+%"],
                    "English": [
                        {
                            "condition": [{"min": 1}],
                            "format": ["#%"],
                            "index_handlers": [[]],
                            "string": "{0}% increased [MonsterLife|Monster Life]"
                        }
                    ],
                    "trade_stats": []
                },
                {
                    "ids": ["additional_strength"],
                    "English": [
                        {
                            "condition": [{"min": 1}],
                            "format": ["+#"],
                            "index_handlers": [[]],
                            "string": "{0} to Strength"
                        }
                    ],
                    "trade_stats": []
                }
            ]"##
            .to_string(),
        ),
    }
}

fn build_snapshot(
    game_version: &str,
    commit: &str,
    mods: Vec<ModInput>,
    base_items: Vec<BaseItemInput>,
    uniques: Vec<UniqueInput>,
    skill_gems: Vec<SkillGemInput>,
    buffs: Vec<BuffInput>,
) -> SnapshotInput {
    SnapshotInput {
        game_version: game_version.to_string(),
        source_commit: commit.to_string(),
        source_repo: DEFAULT_SOURCE_REPO.to_string(),
        synced_at: Some("2026-04-15T12:00:00Z".to_string()),
        item_classes: vec![ItemClassInput {
            id: "Amulet".to_string(),
            name: "Amulets".to_string(),
            category: "Jewellery".to_string(),
        }],
        mods,
        stat_translations: vec![StatTranslationInput {
            source_file: "map_stat_descriptions.json".to_string(),
            stat_ids: vec!["map_monsters_fire_damage_+%".to_string()],
            template_raw: "Monsters deal {0}% extra [Fire|Fire Damage]".to_string(),
            template_plain: "Monsters deal {0}% extra Fire Damage".to_string(),
            trade_stat_id: Some("explicit.stat_fire_map".to_string()),
            conditions: json!([{"min": 1}]),
            handlers: json!([[]]),
        }],
        base_items,
        uniques,
        skill_gems,
        buffs,
    }
}

#[test]
fn markup_strippers_clean_poe2_and_mediawiki_syntax() {
    assert_eq!(
        strip_poe2_markup("Monsters deal {0}% extra [Fire|Fire Damage] and cause [Ignite]."),
        "Monsters deal {0}% extra Fire Damage and cause Ignite."
    );
    assert_eq!(
        strip_poe2_markup("Line one\r\n[HitDamage|Hit Damage]"),
        "Line one\nHit Damage"
    );

    let wiki = "'''1.0.1''' for ''Path of Exile 2'' updates {{il|Toxic Residue}} in [[Hunting Grounds]] by [[Grinding Gear Games|GGG]].<ref name=\"Patch Notes\">{{cite web|url=https://pathofexile2.com/community/post/1}}</ref><ref name=\"dup\" />";
    assert_eq!(
        strip_mediawiki_markup(wiki),
        "1.0.1 for Path of Exile 2 updates Toxic Residue in Hunting Grounds by GGG."
    );
}

#[test]
fn repoe_parsers_filter_poe2_domains_uniques_and_waystone_translations() {
    let raw = sample_raw_repoe_files();

    assert_eq!(parse_version(&raw.version_txt).unwrap(), "1.0.1.2.2");
    assert!(matches!(
        parse_version("   \n "),
        Err(BackendError::Parse(_))
    ));

    let classes = parse_item_classes(&raw.item_classes_json).unwrap();
    let waystone_class = classes.iter().find(|c| c.id == "Waystone").unwrap();
    assert_eq!(waystone_class.category, "Endgame Items");

    let mods = parse_mods(&raw.mods_json).unwrap();
    assert_eq!(mods.len(), 3);
    assert!(mods.iter().all(|m| m.domain != "delve"));
    assert!(
        mods.iter()
            .find(|m| m.id == "MapMonsterFireDamage")
            .unwrap()
            .is_waystone
    );
    assert!(
        !mods
            .iter()
            .find(|m| m.id == "MapZeroWeightMod")
            .unwrap()
            .is_waystone
    );
    assert!(
        !mods
            .iter()
            .find(|m| m.id == "ItemStrengthMod")
            .unwrap()
            .is_waystone
    );

    let bases = parse_base_items(&raw.base_items_json).unwrap();
    assert_eq!(bases.len(), 1);
    assert!(!bases[0].properties.contains_key("armour"));
    assert_eq!(
        bases[0].properties.get("description").unwrap(),
        &json!("Grants All Attributes and Spirit.")
    );

    let uniques = parse_uniques(&raw.uniques_json).unwrap();
    assert_eq!(uniques.len(), 3);
    let primary_astra = uniques
        .iter()
        .find(|u| u.id == "Metadata/Items/Amulets/UniqueAstramentis")
        .unwrap();
    assert!(!primary_astra.is_alternate_art);
    let alt_astra = uniques
        .iter()
        .find(|u| u.id == "Metadata/Items/Amulets/UniqueAstramentis::alt")
        .unwrap();
    assert!(alt_astra.is_alternate_art);
    let toxic = uniques
        .iter()
        .find(|u| u.id == "Metadata/Items/Rings/UniqueToxicResidue")
        .unwrap();
    assert_eq!(toxic.name, "Toxic Residue");

    let gems = parse_skill_gems(&raw.skill_gems_json).unwrap();
    assert_eq!(gems.len(), 1);
    assert_eq!(gems[0].display_name, "Fireball");

    let buffs = parse_buffs(&raw.buffs_json).unwrap();
    assert_eq!(
        buffs[0].description_plain,
        "Deals Fire Damage over time while Ignited."
    );

    let snapshot = parse_repoe_snapshot(
        "commit_abc".to_string(),
        DEFAULT_SOURCE_REPO.to_string(),
        Some("2026-04-15T12:00:00Z".to_string()),
        &raw,
    )
    .unwrap();

    assert_eq!(snapshot.stat_translations.len(), 2);
    assert!(snapshot
        .stat_translations
        .iter()
        .any(|t| t.source_file == "map_stat_descriptions.json"
            && t.template_plain == "Monsters deal {0}% extra Fire Damage"));
    assert!(snapshot
        .stat_translations
        .iter()
        .any(|t| t.source_file == "stat_descriptions.json"
            && t.stat_ids == vec!["shared_monster_life_+%".to_string()]));
    assert!(!snapshot
        .stat_translations
        .iter()
        .any(|t| t.stat_ids.contains(&"additional_strength".to_string())));
}

#[test]
fn ingest_snapshot_is_idempotent_and_skips_baseline_history_flood() {
    let mut store = GameDataStore::open_in_memory().unwrap();
    let raw = sample_raw_repoe_files();
    let snapshot = parse_repoe_snapshot(
        "abc1234".to_string(),
        DEFAULT_SOURCE_REPO.to_string(),
        Some("2026-04-15T12:00:00Z".to_string()),
        &raw,
    )
    .unwrap();

    let first = store.ingest_snapshot(&snapshot).unwrap();
    assert!(!first.already_synced);
    assert!(first.is_initial_baseline);
    assert_eq!(first.summary.waystone_mods, 1);
    assert_eq!(store.list_snapshots().unwrap().len(), 1);
    assert_eq!(store.list_history(None, None, None, 100).unwrap().len(), 0);

    let second = store.ingest_snapshot(&snapshot).unwrap();
    assert!(second.already_synced);
    assert_eq!(second.snapshot_id, first.snapshot_id);
    assert_eq!(store.list_snapshots().unwrap().len(), 1);
    assert_eq!(store.list_history(None, None, None, 100).unwrap().len(), 0);
}

#[test]
fn cross_patch_ingestion_tracks_added_modified_removed_and_reappeared_entities() {
    let mut store = GameDataStore::open_in_memory().unwrap();

    let mod_v1 = ModInput {
        id: "MapFireMod".to_string(),
        domain: "area".to_string(),
        generation_type: "prefix".to_string(),
        name: "Burning".to_string(),
        required_level: 65,
        groups: vec!["MapFire".to_string()],
        is_waystone: true,
        stats: vec![ModStatInput {
            stat_id: "map_monsters_fire_damage_+%".to_string(),
            min_val: 15,
            max_val: 25,
        }],
        spawn_weights: vec![ModSpawnWeightInput {
            tag: "waystone".to_string(),
            weight: 1000,
        }],
    };
    let mut base_props = Map::new();
    base_props.insert("stack_size".to_string(), json!(1));
    let base_v1 = BaseItemInput {
        id: "BaseAmulet".to_string(),
        name: "Stellar Amulet".to_string(),
        item_class: "Amulet".to_string(),
        domain: "item".to_string(),
        drop_level: 10,
        release_state: "released".to_string(),
        tags: vec!["amulet".to_string()],
        implicits: vec![],
        properties: base_props.clone(),
    };
    let unique_v1 = UniqueInput {
        id: "UniqueAstra".to_string(),
        name: "Astramentis".to_string(),
        item_class: "Amulet".to_string(),
        is_alternate_art: false,
    };
    let gem_v1 = SkillGemInput {
        id: "GemFireball".to_string(),
        display_name: "Fireball".to_string(),
        gem_type: "Active".to_string(),
        color: "b".to_string(),
        crafting_level: 5,
        release_state: "released".to_string(),
        grants_skills: vec!["FireballPlayer".to_string()],
    };
    let buff_v1 = BuffInput {
        id: "BuffIgnite".to_string(),
        name: "Ignited Ground".to_string(),
        category: "Ailment".to_string(),
        description_plain: "Deals Fire Damage.".to_string(),
        invisible: false,
        removable: true,
        stats: json!([]),
    };

    let snap1 = build_snapshot(
        "1.0.0",
        "commit-1",
        vec![mod_v1.clone()],
        vec![base_v1.clone()],
        vec![unique_v1.clone()],
        vec![gem_v1.clone()],
        vec![buff_v1.clone()],
    );
    let r1 = store.ingest_snapshot(&snap1).unwrap();
    assert!(r1.is_initial_baseline);

    let mut mod_v2 = mod_v1.clone();
    mod_v2.stats[0].min_val = 20;
    mod_v2.stats[0].max_val = 35;

    let mut base_v2 = base_v1.clone();
    base_v2.drop_level = 18;

    let unique_new = UniqueInput {
        id: "UniqueHeadhunter".to_string(),
        name: "Headhunter".to_string(),
        item_class: "Belt".to_string(),
        is_alternate_art: false,
    };

    let snap2 = build_snapshot(
        "1.0.1",
        "commit-2",
        vec![mod_v2.clone()],
        vec![base_v2.clone()],
        vec![unique_v1.clone(), unique_new.clone()],
        vec![],
        vec![],
    );
    let r2 = store.ingest_snapshot(&snap2).unwrap();
    assert!(!r2.is_initial_baseline);
    assert_eq!(r2.summary.changes.added, 1);
    assert_eq!(r2.summary.changes.modified, 2);
    assert_eq!(r2.summary.changes.removed, 2);

    let v2_mod_events = store
        .list_history(Some("1.0.1"), Some("mod"), Some("modified"), 10)
        .unwrap();
    assert_eq!(v2_mod_events.len(), 1);
    assert_eq!(v2_mod_events[0].entity_id, "MapFireMod");
    assert_eq!(
        v2_mod_events[0].diff["stats"]["before"][0]["min_val"],
        json!(15)
    );
    assert_eq!(
        v2_mod_events[0].diff["stats"]["after"][0]["min_val"],
        json!(20)
    );

    let v2_base_events = store
        .list_history(Some("1.0.1"), Some("base_item"), Some("modified"), 10)
        .unwrap();
    assert_eq!(v2_base_events.len(), 1);
    assert_eq!(v2_base_events[0].diff["drop_level"]["before"], json!(10));
    assert_eq!(v2_base_events[0].diff["drop_level"]["after"], json!(18));

    let v2_removed = store
        .list_history(Some("1.0.1"), None, Some("removed"), 10)
        .unwrap();
    assert_eq!(v2_removed.len(), 2);

    let status_after_v2 = store.status().unwrap();
    assert_eq!(status_after_v2.active_skill_gems, 0);
    assert_eq!(status_after_v2.active_buffs, 0);
    assert_eq!(status_after_v2.active_uniques, 2);

    let snap3 = build_snapshot(
        "1.0.2",
        "commit-3",
        vec![mod_v2],
        vec![base_v2],
        vec![unique_v1, unique_new],
        vec![gem_v1],
        vec![],
    );
    let r3 = store.ingest_snapshot(&snap3).unwrap();
    assert_eq!(r3.summary.changes.added, 1);
    assert_eq!(r3.summary.changes.modified, 0);
    assert_eq!(r3.summary.changes.removed, 0);

    let v3_reappeared = store
        .list_history(Some("1.0.2"), Some("skill_gem"), Some("added"), 10)
        .unwrap();
    assert_eq!(v3_reappeared.len(), 1);
    assert_eq!(v3_reappeared[0].entity_id, "GemFireball");
    assert_eq!(v3_reappeared[0].diff["reappeared"], json!(true));

    let gem_results = store
        .search_catalog(Some("skill_gem"), Some("Fireball"), 10)
        .unwrap();
    assert_eq!(gem_results.len(), 1);
    assert_eq!(gem_results[0].first_seen_version, "1.0.0");
    assert_eq!(gem_results[0].last_seen_version, "1.0.2");

    assert!(matches!(
        store.list_history(None, Some("unknown_entity"), None, 10),
        Err(BackendError::InvalidFilter {
            field: "entity_type",
            ..
        })
    ));
    assert!(matches!(
        store.list_history(None, None, Some("exploded"), 10),
        Err(BackendError::InvalidFilter {
            field: "change_type",
            ..
        })
    ));
}

#[test]
fn changelog_parsing_entity_linking_revisions_and_forum_priority() {
    let mut store = GameDataStore::open_in_memory().unwrap();
    let raw = sample_raw_repoe_files();
    let snapshot = parse_repoe_snapshot(
        "snap-1".to_string(),
        DEFAULT_SOURCE_REPO.to_string(),
        Some("2026-04-15T10:00:00Z".to_string()),
        &raw,
    )
    .unwrap();
    store.ingest_snapshot(&snapshot).unwrap();

    assert!(parse_wiki_patch_page("Version 1.0.1", "#REDIRECT [[Version 1.0.1b]]", None).is_none());

    let wikitext_v1 = r#"{{version
| patch = 1.0.1
| patchdate = 2026-04-15
}}
'''1.0.1''' is a patch for ''Path of Exile 2''.<ref name="Patch Notes">{{cite web | url = https://pathofexile2.com/community/post/9999 | title = 1.0.1 Patch Notes | author = [[Grinding Gear Games|GGG]] }}</ref>

===Skill Changes===
* Increased [[Fireball]]'s explosion damage by 15%.
* Updated {{il|Toxic Residue}} drop rate in [[Hunting Grounds]].

===Bug Fixes===
* Fixed a display issue with {{il|Astramentis}}.
* Fixed a generic crash affecting players on area load.

==References==
{{reflist}}
[[Category:Version history]]
"#;

    let parsed_v1 = parse_wiki_patch_page(
        "Version 1.0.1",
        wikitext_v1,
        Some("2026-04-15T12:00:00Z".to_string()),
    )
    .unwrap();
    assert_eq!(parsed_v1.patch_version, "1.0.1");
    assert_eq!(parsed_v1.released_at.as_deref(), Some("2026-04-15"));
    assert_eq!(
        parsed_v1.source_url,
        "https://pathofexile2.com/community/post/9999"
    );
    assert!(!parsed_v1.body_markdown.contains("reflist"));
    assert!(!parsed_v1.body_markdown.contains("Category:"));

    let up1 = store.upsert_changelog(&parsed_v1).unwrap();
    assert!(up1.revision_added);
    assert_eq!(up1.items_stored, 4);
    assert_eq!(up1.items_linked, 3);

    let up_same = store.upsert_changelog(&parsed_v1).unwrap();
    assert!(!up_same.revision_added);

    let wikitext_hotfix = wikitext_v1.replace(
        "==References==",
        "===Hotfix===\n* Fixed {{il|Stellar Amulet}} implicit roll.\n\n==References==",
    );
    let parsed_hotfix = parse_wiki_patch_page(
        "Version 1.0.1",
        &wikitext_hotfix,
        Some("2026-04-16T08:00:00Z".to_string()),
    )
    .unwrap();
    let up2 = store.upsert_changelog(&parsed_hotfix).unwrap();
    assert!(up2.revision_added);
    assert_eq!(up2.items_stored, 5);
    assert_eq!(up2.items_linked, 4);

    let detail = store.get_changelog("1.0.1").unwrap().unwrap();
    assert_eq!(detail.summary.revision_count, 2);
    assert_eq!(detail.revisions.len(), 2);
    assert_ne!(
        detail.revisions[0].content_hash,
        detail.revisions[1].content_hash
    );

    let fireball_item = detail
        .items
        .iter()
        .find(|i| i.entry_text.contains("Fireball"))
        .unwrap();
    assert_eq!(fireball_item.section, "Skill Changes");
    assert_eq!(
        fireball_item.linked_entity_type.as_deref(),
        Some("skill_gem")
    );
    assert_eq!(
        fireball_item.linked_entity_id.as_deref(),
        Some("Metadata/Items/Gems/SkillGemFireball")
    );

    let toxic_item = detail
        .items
        .iter()
        .find(|i| i.entry_text.contains("Toxic Residue"))
        .unwrap();
    assert_eq!(toxic_item.linked_entity_type.as_deref(), Some("unique"));

    let generic_item = detail
        .items
        .iter()
        .find(|i| i.entry_text.contains("generic crash"))
        .unwrap();
    assert!(generic_item.linked_entity_type.is_none());

    let forum_html = r#"
        <div class="thread">
            <a href="/forum/view-thread/3600001">0.1.0c Patch Notes</a>
            <a href="/forum/view-thread/3800002">1.0.1 Patch Notes</a>
            <a href="/forum/view-thread/3900003">1.0.10 Patch Notes</a>
            <a href="/forum/view-thread/3999999">Server Maintenance Notice</a>
        </div>
    "#;
    let forum_logs = parse_ea_forum_threads(forum_html, Some("2026-04-17T00:00:00Z".to_string()));
    assert_eq!(forum_logs.len(), 3);

    let forum_reports = store.upsert_changelogs(&forum_logs).unwrap();
    let skipped = forum_reports
        .iter()
        .find(|r| r.patch_version == "1.0.1")
        .unwrap();
    assert!(skipped.skipped_lower_priority);

    let listed = store.list_changelogs().unwrap();
    let versions: Vec<&str> = listed.iter().map(|c| c.patch_version.as_str()).collect();
    assert_eq!(versions, vec!["1.0.10", "1.0.1", "0.1.0c"]);
}

#[test]
fn read_only_store_queries_compacted_db_and_serializes_camel_case() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("gamedata.db");

    {
        let mut rw = GameDataStore::open_read_write(&db_path).unwrap();
        let raw = sample_raw_repoe_files();
        let snapshot = parse_repoe_snapshot(
            "disk-commit-1".to_string(),
            DEFAULT_SOURCE_REPO.to_string(),
            Some("2026-04-15T12:00:00Z".to_string()),
            &raw,
        )
        .unwrap();
        rw.ingest_snapshot(&snapshot).unwrap();
        rw.compact().unwrap();
    }

    let ro = GameDataStore::open_read_only(&db_path).unwrap();
    let status = ro.status().unwrap();
    assert_eq!(status.schema_version, SCHEMA_VERSION);
    assert_eq!(status.game_version.as_deref(), Some("1.0.1.2.2"));
    assert_eq!(status.source_commit.as_deref(), Some("disk-commit-1"));
    assert_eq!(status.active_waystone_mods, 1);
    assert_eq!(status.active_uniques, 3);
    assert_eq!(status.stat_translation_count, 2);

    let status_json = serde_json::to_value(&status).unwrap();
    assert!(status_json.get("schemaVersion").is_some());
    assert!(status_json.get("activeWaystoneMods").is_some());

    let waystone_mods = ro.list_waystone_mods(Some("extra fire"), 10).unwrap();
    assert_eq!(waystone_mods.len(), 1);
    assert_eq!(waystone_mods[0].id, "MapMonsterFireDamage");
    assert_eq!(waystone_mods[0].stats.len(), 2);
    assert_eq!(
        waystone_mods[0]
            .stats
            .iter()
            .find(|s| s.stat_id == "map_monsters_fire_damage_+%")
            .unwrap()
            .template_plain
            .as_deref(),
        Some("Monsters deal {0}% extra Fire Damage")
    );

    let catalog = ro.search_catalog(None, Some("astramentis"), 10).unwrap();
    assert_eq!(catalog.len(), 2);
    assert_eq!(catalog[0].entity_type, "unique");

    assert!(ro.get_changelog("9.9.9").unwrap().is_none());

    let future_db = dir.path().join("future.db");
    {
        let conn = rusqlite::Connection::open(&future_db).unwrap();
        conn.pragma_update(None, "user_version", 99u32).unwrap();
    }
    assert!(matches!(
        GameDataStore::open_read_only(&future_db),
        Err(BackendError::UnsupportedSchemaVersion {
            found: 99,
            expected: 1
        })
    ));
}

#[test]
fn wiki_parser_preserves_body_when_self_closing_ref_precedes_reflist() {
    let wikitext = r#"{{version
| before = 1.0.0c
| patch = 1.0.1
| patchdate = December 23, 2026
}}

==Patch notes==
These are the official patch notes for ''[[Path of Exile 2]]'' '''1.0.1'''.<ref name="Patch Notes" />

{{Blockquote top}}
===New Items===
*New Support: {{il|Toxic Residue}}.
*Enabled the Unique [[Amulet]] {{il|page=Astramentis}} to drop.
{{Blockquote bottom}}

==References==
{{Reflist|refs=
<ref name="Patch Notes">{{cite web
| url = https://pathofexile2.com/community/post/24252
| title = 1.0.1 Patch Notes
}}</ref>
}}
"#;

    let parsed = parse_wiki_patch_page("Version 1.0.1", wikitext, None).unwrap();
    assert_eq!(parsed.patch_version, "1.0.1");
    assert_eq!(
        parsed.source_url,
        "https://pathofexile2.com/community/post/24252"
    );
    assert_eq!(parsed.items.len(), 2);
    assert_eq!(parsed.items[0].section, "New Items");
    assert_eq!(parsed.items[0].entry_text, "New Support: Toxic Residue.");
    assert_eq!(
        parsed.items[1].entry_text,
        "Enabled the Unique Amulet Astramentis to drop."
    );
    assert!(!parsed.body_markdown.contains("Blockquote"));
}

#[test]
fn raw_file_urls_pin_to_immutable_commit_sha() {
    let sha = "a81cb43314612d1f577f0ad08f413cc8a6f92f64";
    assert_eq!(
        exilense_backend::repoe::build_raw_file_url("repoe-fork/poe2", sha, "data/mods.json"),
        format!("https://raw.githubusercontent.com/repoe-fork/poe2/{sha}/data/mods.json")
    );
}

#[test]
fn ingest_snapshot_rejects_older_version_rollback_without_mutating_active_data() {
    let mut store = GameDataStore::open_in_memory().unwrap();
    let newer_unique = UniqueInput {
        id: "UniqueGatecrasher".to_string(),
        name: "Gatecrasher".to_string(),
        item_class: "Crossbow".to_string(),
        is_alternate_art: false,
    };
    let newer = build_snapshot(
        "1.0.1.2.2",
        "a81cb43314612d1f577f0ad08f413cc8a6f92f64",
        vec![],
        vec![],
        vec![newer_unique],
        vec![],
        vec![],
    );
    store.ingest_snapshot(&newer).unwrap();

    let older = build_snapshot(
        "1.0.0.5.3",
        "0b5ccbb000000000000000000000000000000001",
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
    );
    assert!(matches!(
        store.ingest_snapshot(&older),
        Err(BackendError::SnapshotRollback(_))
    ));

    let status = store.status().unwrap();
    assert_eq!(status.game_version.as_deref(), Some("1.0.1.2.2"));
    assert_eq!(status.snapshot_count, 1);
    assert_eq!(status.active_uniques, 1);
    assert_eq!(status.history_event_count, 0);
}

#[cfg(feature = "sync")]
#[test]
fn sync_sequence_rejects_backfill_preceding_recorded_commit() {
    use exilense_backend::sync::validate_sync_sequence;
    use std::collections::HashSet;

    let a = "0b5ccbb000000000000000000000000000000001".to_string();
    let b = "3e883fe000000000000000000000000000000002".to_string();
    let c = "a81cb43314612d1f577f0ad08f413cc8a6f92f64".to_string();

    let only_b: HashSet<String> = [b.clone()].into_iter().collect();
    assert!(matches!(
        validate_sync_sequence(&[a.clone(), b.clone()], &only_b),
        Err(BackendError::SnapshotRollback(_))
    ));

    let a_and_b: HashSet<String> = [a.clone(), b.clone()].into_iter().collect();
    assert!(validate_sync_sequence(&[a.clone(), b.clone()], &a_and_b).is_ok());
    assert!(validate_sync_sequence(&[a, b, c], &a_and_b).is_ok());
}
