use crate::error::Result;
use crate::markup::{decode_html_entities, strip_mediawiki_markup};
use crate::model::{
    ChangelogUpsertReport, EntityType, PatchChangelogInput, PatchChangelogItemInput,
};
use chrono::Utc;
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

pub const POE2WIKI_API_URL: &str = "https://www.poe2wiki.net/w/api.php";
pub const GGG_EA_FORUM_URL: &str = "https://www.pathofexile.com/forum/view-forum/2212";

static PATCH_NOTES_REF_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?is)<ref\b(?:[^>/]|/[^>])*name\s*=\s*["']?Patch Notes["']?(?:[^>/]|/[^>])*>(.*?)</ref>"#,
    )
    .expect("valid patch notes ref regex")
});
static GGG_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://(?:www\.)?pathofexile2?\.com/[^\s|}\]<"']+"#)
        .expect("valid ggg url regex")
});
static WIKI_HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(=+)\s*(.+?)\s*=+\s*$").expect("valid wiki heading regex"));
static WIKI_BULLET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\*+)\s*(.+)$").expect("valid wiki bullet regex"));
static WIKI_ORDERED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(#+)\s*(.+)$").expect("valid wiki ordered regex"));
static MD_HEADING_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#{2,6}\s+(.+)$").expect("valid markdown heading regex"));
static MD_ITEM_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:-|\d+\.)\s+(.+)$").expect("valid markdown item regex"));
static FORUM_THREAD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<a\b[^>]*href\s*=\s*["'](/forum/view-thread/(\d+))["'][^>]*>(.*?)</a>"#)
        .expect("valid forum thread regex")
});
static VERSION_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d+\.\d+\.\d+[a-z]?(?:\s+Hotfix\s+\d+)?)\b")
        .expect("valid version token regex")
});
static HTML_STRIP_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<[^>]+>").expect("valid html strip regex"));
static REF_SELF_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<ref\b[^>]*/\s*>").expect("valid ref self regex"));
static REF_BLOCK_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<ref(?:\s+(?:[^>/]|/[^>])*)?>.*?</ref>").expect("valid ref block regex")
});
static HTML_COMMENT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").expect("valid html comment regex"));

const GENERIC_SINGLE_WORDS: &[&str] = &[
    "life",
    "mana",
    "area",
    "item",
    "items",
    "map",
    "maps",
    "rare",
    "magic",
    "normal",
    "unique",
    "fire",
    "cold",
    "lightning",
    "chaos",
    "physical",
    "damage",
    "attack",
    "attacks",
    "spell",
    "spells",
    "skill",
    "skills",
    "buff",
    "buffs",
    "flask",
    "flasks",
    "ring",
    "rings",
    "belt",
    "belts",
    "bow",
    "bows",
    "staff",
    "wand",
    "helmet",
    "gloves",
    "boots",
    "shield",
    "armour",
    "armor",
    "amulet",
    "quiver",
    "claw",
    "dagger",
    "mace",
    "sword",
    "axe",
    "spear",
    "crossbow",
    "sceptre",
    "focus",
    "charm",
    "jewel",
    "relic",
    "tablet",
    "waystone",
    "waystones",
    "currency",
    "socket",
    "level",
    "quality",
    "speed",
    "crit",
    "critical",
    "curse",
    "aura",
    "minion",
    "totem",
    "trap",
    "mine",
    "ward",
    "energy",
    "evasion",
    "block",
    "dodge",
    "leech",
    "ignite",
    "chill",
    "freeze",
    "shock",
    "poison",
    "bleed",
    "stun",
    "blind",
    "taunt",
    "charge",
    "charges",
    "increased",
    "reduced",
    "more",
    "less",
    "extra",
    "added",
    "chance",
    "duration",
    "radius",
    "range",
    "power",
    "frenzy",
    "endurance",
    "general",
    "monster",
    "monsters",
    "player",
    "players",
];

pub fn parse_wiki_patch_page(
    page_title: &str,
    wikitext: &str,
    fetched_at: Option<String>,
) -> Option<PatchChangelogInput> {
    let trimmed = wikitext.trim();
    if trimmed.is_empty() || trimmed.to_ascii_lowercase().starts_with("#redirect") {
        return None;
    }

    let (version_fields, body_without_template) = extract_version_template(wikitext);
    let fallback_version = page_title
        .trim()
        .strip_prefix("Version ")
        .or_else(|| page_title.trim().strip_prefix("Version_"))
        .unwrap_or(page_title.trim())
        .to_string();

    let patch_version = version_fields
        .get("patch")
        .or_else(|| version_fields.get("version"))
        .map(|s| strip_mediawiki_markup(s))
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_version);

    if patch_version.is_empty() {
        return None;
    }

    let released_at = version_fields
        .get("patchdate")
        .or_else(|| version_fields.get("date"))
        .or_else(|| version_fields.get("release_date"))
        .map(|s| strip_mediawiki_markup(s))
        .filter(|s| !s.is_empty());

    let title = version_fields
        .get("title")
        .map(|s| strip_mediawiki_markup(s))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Path of Exile 2 Patch {patch_version}"));

    let wiki_url = format!(
        "https://www.poe2wiki.net/wiki/{}",
        page_title.trim().replace(' ', "_")
    );
    let source_url = extract_official_url(wikitext).unwrap_or(wiki_url);
    let body_markdown = wikitext_to_markdown(&body_without_template);
    let items = extract_changelog_items(&body_markdown);

    Some(PatchChangelogInput {
        patch_version,
        title,
        released_at,
        source: "poe2wiki".to_string(),
        source_url,
        body_markdown,
        fetched_at,
        items,
    })
}

fn extract_official_url(wikitext: &str) -> Option<String> {
    if let Some(caps) = PATCH_NOTES_REF_RE.captures(wikitext) {
        if let Some(url_match) = GGG_URL_RE.find(&caps[1]) {
            return Some(
                url_match
                    .as_str()
                    .trim_end_matches(['.', ',', ')'])
                    .to_string(),
            );
        }
    }
    GGG_URL_RE
        .find(wikitext)
        .map(|m| m.as_str().trim_end_matches(['.', ',', ')']).to_string())
}

fn extract_version_template(wikitext: &str) -> (HashMap<String, String>, String) {
    let lower = wikitext.to_ascii_lowercase();
    let Some(start) = lower.find("{{version") else {
        return (HashMap::new(), wikitext.to_string());
    };
    let after_prefix = &lower[start + "{{version".len()..];
    if let Some(next_char) = after_prefix.chars().next() {
        if next_char.is_ascii_alphanumeric() || next_char == '_' {
            return (HashMap::new(), wikitext.to_string());
        }
    }

    let bytes = wikitext.as_bytes();
    let mut depth = 0usize;
    let mut idx = start;
    let mut end = None;
    while idx + 1 < bytes.len() {
        if bytes[idx] == b'{' && bytes[idx + 1] == b'{' {
            depth += 1;
            idx += 2;
            continue;
        }
        if bytes[idx] == b'}' && bytes[idx + 1] == b'}' {
            depth = depth.saturating_sub(1);
            idx += 2;
            if depth == 0 {
                end = Some(idx);
                break;
            }
            continue;
        }
        idx += 1;
    }

    let Some(end_idx) = end else {
        return (HashMap::new(), wikitext.to_string());
    };

    let inner = &wikitext[start + 2..end_idx - 2];
    let fields = parse_template_fields(inner);
    let mut stripped = String::with_capacity(wikitext.len());
    stripped.push_str(&wikitext[..start]);
    stripped.push_str(&wikitext[end_idx..]);
    (fields, stripped)
}

fn parse_template_fields(inner: &str) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut chars = inner.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '{' && chars.peek() == Some(&'{') {
            brace_depth += 1;
            current.push(ch);
            current.push(chars.next().unwrap());
        } else if ch == '}' && chars.peek() == Some(&'}') {
            brace_depth = brace_depth.saturating_sub(1);
            current.push(ch);
            current.push(chars.next().unwrap());
        } else if ch == '[' && chars.peek() == Some(&'[') {
            bracket_depth += 1;
            current.push(ch);
            current.push(chars.next().unwrap());
        } else if ch == ']' && chars.peek() == Some(&']') {
            bracket_depth = bracket_depth.saturating_sub(1);
            current.push(ch);
            current.push(chars.next().unwrap());
        } else if ch == '|' && brace_depth == 0 && bracket_depth == 0 {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }

    for part in parts.into_iter().skip(1) {
        if let Some((k, v)) = part.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if !key.is_empty() && !val.is_empty() {
                fields.insert(key, val);
            }
        }
    }
    fields
}

pub fn wikitext_to_markdown(wikitext: &str) -> String {
    let cleaned = HTML_COMMENT_RE.replace_all(wikitext, "");
    let cleaned = REF_SELF_RE.replace_all(&cleaned, "");
    let cleaned = REF_BLOCK_RE.replace_all(&cleaned, "");

    let mut lines = Vec::new();
    let mut skip_section = false;
    for raw_line in cleaned.replace("\r\n", "\n").lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !skip_section && !lines.last().is_some_and(|l: &String| l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("[[category:")
            || lower.starts_with("{{reflist")
            || lower.starts_with("<references")
            || lower.starts_with("{{version history")
            || lower == "__toc__"
            || lower == "__notoc__"
        {
            continue;
        }

        if let Some(caps) = WIKI_HEADING_RE.captures(trimmed) {
            let level = caps[1].len().clamp(2, 6);
            let title = strip_mediawiki_markup(&caps[2]);
            let title_lower = title.to_ascii_lowercase();
            if matches!(
                title_lower.as_str(),
                "references" | "see also" | "external links"
            ) {
                skip_section = true;
                continue;
            }
            skip_section = false;
            if !title.is_empty() {
                if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
                    lines.push(String::new());
                }
                lines.push(format!("{} {}", "#".repeat(level), title));
            }
            continue;
        }

        if skip_section {
            continue;
        }

        if let Some(caps) = WIKI_BULLET_RE.captures(trimmed) {
            let depth = caps[1].len().saturating_sub(1);
            let text = strip_mediawiki_markup(&caps[2]);
            if !text.is_empty() {
                lines.push(format!("{}- {}", "  ".repeat(depth), text));
            }
            continue;
        }

        if let Some(caps) = WIKI_ORDERED_RE.captures(trimmed) {
            let depth = caps[1].len().saturating_sub(1);
            let text = strip_mediawiki_markup(&caps[2]);
            if !text.is_empty() {
                lines.push(format!("{}1. {}", "  ".repeat(depth), text));
            }
            continue;
        }

        let plain = strip_mediawiki_markup(trimmed);
        if !plain.is_empty() {
            lines.push(plain);
        }
    }

    lines.join("\n").trim().to_string()
}

pub fn extract_changelog_items(body_markdown: &str) -> Vec<PatchChangelogItemInput> {
    let mut section = "General".to_string();
    let mut items = Vec::new();
    for line in body_markdown.lines() {
        let trimmed = line.trim();
        if let Some(caps) = MD_HEADING_RE.captures(trimmed) {
            let heading = caps[1].trim();
            if !heading.is_empty() {
                section = heading.to_string();
            }
            continue;
        }
        if let Some(caps) = MD_ITEM_RE.captures(line) {
            let entry_text = caps[1].trim();
            if !entry_text.is_empty() {
                items.push(PatchChangelogItemInput {
                    section: section.clone(),
                    entry_text: entry_text.to_string(),
                    linked_entity_type: None,
                    linked_entity_id: None,
                });
            }
        }
    }
    items
}

pub fn parse_ea_forum_threads(html: &str, fetched_at: Option<String>) -> Vec<PatchChangelogInput> {
    let mut seen_versions = HashSet::new();
    let mut results = Vec::new();

    for caps in FORUM_THREAD_RE.captures_iter(html) {
        let href = &caps[1];
        let raw_title = HTML_STRIP_RE.replace_all(&caps[3], "");
        let title = decode_html_entities(&raw_title)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if title.is_empty() {
            continue;
        }
        let lower = title.to_ascii_lowercase();
        if !lower.contains("patch") && !lower.contains("hotfix") && !lower.contains("restart") {
            continue;
        }
        let Some(ver_caps) = VERSION_TOKEN_RE.captures(&title) else {
            continue;
        };
        let patch_version = normalize_forum_version(&ver_caps[1]);
        if !seen_versions.insert(patch_version.clone()) {
            continue;
        }
        let source_url = format!("https://www.pathofexile.com{href}");
        let body_markdown = format!("## {title}\n\n- Official thread: {source_url}");
        let items = extract_changelog_items(&body_markdown);
        results.push(PatchChangelogInput {
            patch_version,
            title,
            released_at: None,
            source: "ggg_forum".to_string(),
            source_url,
            body_markdown,
            fetched_at: fetched_at.clone(),
            items,
        });
    }

    results
}

fn normalize_forum_version(raw: &str) -> String {
    let compact = raw.split_whitespace().collect::<Vec<_>>().join("-");
    compact.to_ascii_lowercase()
}

pub struct EntityLinker {
    index: HashMap<String, (EntityType, String, u8)>,
    stopwords: HashSet<&'static str>,
}

impl EntityLinker {
    pub fn from_transaction(tx: &Transaction<'_>) -> Result<Self> {
        let mut index = HashMap::new();
        let stopwords: HashSet<&'static str> = GENERIC_SINGLE_WORDS.iter().copied().collect();

        Self::load_table(
            tx,
            "SELECT id, name FROM uniques WHERE is_active = 1",
            EntityType::Unique,
            6,
            &mut index,
            &stopwords,
        )?;
        Self::load_table(
            tx,
            "SELECT id, display_name FROM skill_gems WHERE is_active = 1",
            EntityType::SkillGem,
            5,
            &mut index,
            &stopwords,
        )?;
        Self::load_table(
            tx,
            "SELECT id, name FROM base_items WHERE is_active = 1",
            EntityType::BaseItem,
            4,
            &mut index,
            &stopwords,
        )?;
        Self::load_table(
            tx,
            "SELECT id, name FROM mods WHERE is_active = 1 AND name != ''",
            EntityType::Mod,
            3,
            &mut index,
            &stopwords,
        )?;
        Self::load_table(
            tx,
            "SELECT id, name FROM buffs WHERE is_active = 1 AND name != ''",
            EntityType::Buff,
            2,
            &mut index,
            &stopwords,
        )?;
        Self::load_table(
            tx,
            "SELECT id, name FROM item_classes WHERE is_active = 1 AND name != ''",
            EntityType::ItemClass,
            1,
            &mut index,
            &stopwords,
        )?;

        Ok(Self { index, stopwords })
    }

    fn load_table(
        tx: &Transaction<'_>,
        sql: &str,
        entity_type: EntityType,
        priority: u8,
        index: &mut HashMap<String, (EntityType, String, u8)>,
        stopwords: &HashSet<&'static str>,
    ) -> Result<()> {
        let mut stmt = tx.prepare(sql)?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, name) = row?;
            let tokens = tokenize_words(&name);
            if tokens.is_empty() || tokens.len() > 6 {
                continue;
            }
            if tokens.len() == 1 && (tokens[0].len() < 3 || stopwords.contains(tokens[0].as_str()))
            {
                continue;
            }
            let key = tokens.join(" ");
            match index.get(&key) {
                Some((_, _, existing_prio)) if *existing_prio >= priority => {}
                _ => {
                    index.insert(key, (entity_type, id, priority));
                }
            }
        }
        Ok(())
    }

    pub fn match_text(&self, text: &str) -> Option<(EntityType, String)> {
        let tokens = tokenize_words(text);
        if tokens.is_empty() {
            return None;
        }
        let max_n = tokens.len().min(6);
        let mut best: Option<(usize, u8, EntityType, String)> = None;

        for n in (1..=max_n).rev() {
            for window in tokens.windows(n) {
                if n == 1 && (window[0].len() < 3 || self.stopwords.contains(window[0].as_str())) {
                    continue;
                }
                let candidate = window.join(" ");
                if let Some((entity_type, entity_id, priority)) = self.index.get(&candidate) {
                    let is_better = match &best {
                        None => true,
                        Some((best_len, best_prio, _, _)) => {
                            n > *best_len || (n == *best_len && *priority > *best_prio)
                        }
                    };
                    if is_better {
                        best = Some((n, *priority, *entity_type, entity_id.clone()));
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }

        best.map(|(_, _, entity_type, entity_id)| (entity_type, entity_id))
    }
}

fn tokenize_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '\'' || ch == '’' || ch == '-' {
            current.push(ch);
        } else if !current.is_empty() {
            if let Some(normalized) = normalize_token(&current) {
                words.push(normalized);
            }
            current.clear();
        }
    }
    if !current.is_empty() {
        if let Some(normalized) = normalize_token(&current) {
            words.push(normalized);
        }
    }
    words
}

fn normalize_token(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim_matches(|c: char| !c.is_alphanumeric())
        .replace('’', "'");
    let stripped = trimmed
        .strip_suffix("'s")
        .or_else(|| trimmed.strip_suffix("'S"))
        .unwrap_or(&trimmed);
    let cleaned = stripped.trim_matches(|c: char| !c.is_alphanumeric());
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_ascii_lowercase())
    }
}

pub fn upsert_changelog(
    conn: &mut Connection,
    input: &PatchChangelogInput,
) -> Result<ChangelogUpsertReport> {
    let tx = conn.transaction()?;
    let linker = EntityLinker::from_transaction(&tx)?;
    let report = upsert_changelog_in_tx(&tx, input, &linker)?;
    tx.commit()?;
    Ok(report)
}

pub fn upsert_changelogs(
    conn: &mut Connection,
    inputs: &[PatchChangelogInput],
) -> Result<Vec<ChangelogUpsertReport>> {
    let tx = conn.transaction()?;
    let linker = EntityLinker::from_transaction(&tx)?;
    let mut reports = Vec::with_capacity(inputs.len());
    for input in inputs {
        reports.push(upsert_changelog_in_tx(&tx, input, &linker)?);
    }
    tx.commit()?;
    Ok(reports)
}

fn upsert_changelog_in_tx(
    tx: &Transaction<'_>,
    input: &PatchChangelogInput,
    linker: &EntityLinker,
) -> Result<ChangelogUpsertReport> {
    let existing: Option<(String, String)> = tx
        .query_row(
            "SELECT source, content_hash FROM patch_changelogs WHERE patch_version = ?1",
            [&input.patch_version],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;

    let content_hash = input.content_hash();
    if let Some((existing_source, existing_hash)) = &existing {
        if existing_source == "poe2wiki" && input.source == "ggg_forum" {
            return Ok(ChangelogUpsertReport {
                patch_version: input.patch_version.clone(),
                content_hash: existing_hash.clone(),
                revision_added: false,
                skipped_lower_priority: true,
                items_stored: 0,
                items_linked: 0,
            });
        }
    }

    let fetched_at = input
        .fetched_at
        .clone()
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    tx.execute(
        "INSERT INTO patch_changelogs (
            patch_version, title, released_at, source, source_url,
            body_markdown, content_hash, fetched_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(patch_version) DO UPDATE SET
            title = excluded.title,
            released_at = COALESCE(excluded.released_at, patch_changelogs.released_at),
            source = excluded.source,
            source_url = excluded.source_url,
            body_markdown = excluded.body_markdown,
            content_hash = excluded.content_hash,
            fetched_at = excluded.fetched_at",
        params![
            input.patch_version,
            input.title,
            input.released_at,
            input.source,
            input.source_url,
            input.body_markdown,
            content_hash,
            fetched_at,
        ],
    )?;

    let inserted_revisions = tx.execute(
        "INSERT OR IGNORE INTO patch_changelog_history (
            patch_version, content_hash, body_markdown, recorded_at
         ) VALUES (?1, ?2, ?3, ?4)",
        params![
            input.patch_version,
            content_hash,
            input.body_markdown,
            fetched_at,
        ],
    )?;

    let items = if input.items.is_empty() {
        extract_changelog_items(&input.body_markdown)
    } else {
        input.items.clone()
    };

    tx.execute(
        "DELETE FROM patch_changelog_items WHERE patch_version = ?1",
        [&input.patch_version],
    )?;

    let mut stmt = tx.prepare_cached(
        "INSERT INTO patch_changelog_items (
            patch_version, section, entry_text, linked_entity_type, linked_entity_id
         ) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    let mut items_linked = 0usize;
    for item in &items {
        let (linked_type, linked_id) = match (&item.linked_entity_type, &item.linked_entity_id) {
            (Some(t), Some(id)) => (Some(t.clone()), Some(id.clone())),
            _ => match linker.match_text(&item.entry_text) {
                Some((et, id)) => (Some(et.as_str().to_string()), Some(id)),
                None => (None, None),
            },
        };
        if linked_type.is_some() {
            items_linked += 1;
        }
        stmt.execute(params![
            input.patch_version,
            item.section,
            item.entry_text,
            linked_type,
            linked_id,
        ])?;
    }

    Ok(ChangelogUpsertReport {
        patch_version: input.patch_version.clone(),
        content_hash,
        revision_added: inserted_revisions > 0,
        skipped_lower_priority: false,
        items_stored: items.len(),
        items_linked,
    })
}

pub fn compare_patch_versions_desc(a: &str, b: &str) -> Ordering {
    compare_version_keys(b, a).then_with(|| b.cmp(a))
}

fn compare_version_keys(a: &str, b: &str) -> Ordering {
    let a_parts = parse_version_segments(a);
    let b_parts = parse_version_segments(b);
    for (left, right) in a_parts.iter().zip(b_parts.iter()) {
        let ord = left.cmp(right);
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a_parts.len().cmp(&b_parts.len())
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum VersionSeg {
    Num(u64),
    Text(String),
}

fn parse_version_segments(v: &str) -> Vec<VersionSeg> {
    let mut segs = Vec::new();
    let mut chars = v.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_digit() {
            let mut num = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() {
                    num.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            if let Ok(parsed) = num.parse::<u64>() {
                segs.push(VersionSeg::Num(parsed));
            }
        } else if ch.is_ascii_alphabetic() {
            let mut txt = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_alphabetic() {
                    txt.push(c.to_ascii_lowercase());
                    chars.next();
                } else {
                    break;
                }
            }
            segs.push(VersionSeg::Text(txt));
        } else {
            chars.next();
        }
    }
    segs
}

#[cfg(feature = "sync")]
pub async fn fetch_poe2wiki_changelogs(
    client: &reqwest::Client,
) -> Result<Vec<PatchChangelogInput>> {
    use crate::error::BackendError;
    use serde_json::Value;

    let mut titles = Vec::new();
    let mut apcontinue: Option<String> = None;

    for _ in 0..20 {
        let mut query = vec![
            ("action", "query".to_string()),
            ("list", "allpages".to_string()),
            ("apprefix", "Version_1.".to_string()),
            ("aplimit", "50".to_string()),
            ("format", "json".to_string()),
        ];
        if let Some(token) = &apcontinue {
            query.push(("apcontinue", token.clone()));
        }

        let resp = client.get(POE2WIKI_API_URL).query(&query).send().await?;
        if !resp.status().is_success() {
            return Err(BackendError::Upstream {
                source_name: "poe2wiki",
                detail: format!("allpages query failed with HTTP {}", resp.status()),
            });
        }
        let body: Value = resp.json().await?;
        if let Some(pages) = body.pointer("/query/allpages").and_then(Value::as_array) {
            for page in pages {
                if let Some(title) = page.get("title").and_then(Value::as_str) {
                    if !title.contains('/') {
                        titles.push(title.to_string());
                    }
                }
            }
        }
        apcontinue = body
            .pointer("/continue/apcontinue")
            .and_then(Value::as_str)
            .map(str::to_string);
        if apcontinue.is_none() {
            break;
        }
    }

    let mut changelogs = Vec::new();
    for chunk in titles.chunks(20) {
        let joined = chunk.join("|");
        let resp = client
            .get(POE2WIKI_API_URL)
            .query(&[
                ("action", "query"),
                ("titles", joined.as_str()),
                ("prop", "revisions"),
                ("rvprop", "timestamp|content"),
                ("rvslots", "main"),
                ("format", "json"),
            ])
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(BackendError::Upstream {
                source_name: "poe2wiki",
                detail: format!("revisions query failed with HTTP {}", resp.status()),
            });
        }
        let body: Value = resp.json().await?;
        if let Some(pages) = body.pointer("/query/pages").and_then(Value::as_object) {
            for page in pages.values() {
                let Some(title) = page.get("title").and_then(Value::as_str) else {
                    continue;
                };
                let Some(content) = page
                    .pointer("/revisions/0/slots/main/*")
                    .or_else(|| page.pointer("/revisions/0/slots/main/content"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                if let Some(parsed) = parse_wiki_patch_page(title, content, None) {
                    changelogs.push(parsed);
                }
            }
        }
    }

    changelogs.sort_by(|a, b| compare_patch_versions_desc(&a.patch_version, &b.patch_version));
    Ok(changelogs)
}

#[cfg(feature = "sync")]
pub async fn fetch_ea_forum_changelogs(
    client: &reqwest::Client,
) -> Result<Vec<PatchChangelogInput>> {
    use crate::error::BackendError;

    let resp = client.get(GGG_EA_FORUM_URL).send().await?;
    if !resp.status().is_success() {
        return Err(BackendError::Upstream {
            source_name: "ggg_forum",
            detail: format!("GET {GGG_EA_FORUM_URL} failed with HTTP {}", resp.status()),
        });
    }
    let html = resp.text().await?;
    Ok(parse_ea_forum_threads(&html, None))
}
