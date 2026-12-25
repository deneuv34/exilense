use regex::Regex;
use std::sync::LazyLock;

static POE2_KEYED_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[[^\[\]\|]*\|([^\[\]]+)\]").expect("valid keyed tag regex"));
static POE2_SIMPLE_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\[\]]+)\]").expect("valid simple tag regex"));

static HTML_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").expect("valid html comment regex"));
static REF_SELF_CLOSING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<ref\b[^>]*/\s*>").expect("valid ref self-closing regex"));
static REF_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<ref(?:\s+(?:[^>/]|/[^>])*)?>.*?</ref>").expect("valid ref block regex")
});
static BR_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").expect("valid br regex"));
static WIKI_CATEGORY_OR_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\[\[(?:Category|File|Image):[^\]]+\]\]").expect("valid wiki file regex")
});
static WIKI_LINK_PIPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[\[[^\[\]\|]+\|([^\[\]]+)\]\]").expect("valid wiki piped link regex")
});
static WIKI_LINK_SIMPLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[([^\[\]]+)\]\]").expect("valid wiki simple link regex"));
static EXT_LINK_LABELED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[https?://[^\s\]]+\s+([^\]]+)\]").expect("valid ext link regex")
});
static EXT_LINK_BARE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(https?://[^\s\]]+)\]").expect("valid bare ext link regex"));
static WIKI_TEMPLATE_INLINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{([^{}]+)\}\}").expect("valid inline wiki template regex"));
static WIKI_BOLD_ITALIC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"'''''([^']+)'''''").expect("valid bold italic regex"));
static WIKI_BOLD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"'''([^']+)'''").expect("valid bold regex"));
static WIKI_ITALIC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"''([^']+)''").expect("valid italic regex"));
static HTML_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?[a-zA-Z][^>]*>").expect("valid html tag regex"));
static MULTI_SPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]{2,}").expect("valid multi-space regex"));

pub fn strip_poe2_markup(input: &str) -> String {
    let normalized = input.replace("\r\n", "\n");
    let step1 = POE2_KEYED_TAG.replace_all(&normalized, "$1");
    POE2_SIMPLE_TAG.replace_all(&step1, "$1").into_owned()
}

pub fn strip_mediawiki_markup(input: &str) -> String {
    let mut text = input.replace("\r\n", "\n");
    text = HTML_COMMENT.replace_all(&text, "").into_owned();
    text = REF_SELF_CLOSING.replace_all(&text, "").into_owned();
    text = REF_BLOCK.replace_all(&text, "").into_owned();
    text = BR_TAG.replace_all(&text, " ").into_owned();
    text = WIKI_CATEGORY_OR_FILE.replace_all(&text, "").into_owned();
    text = expand_inline_templates(&text);
    text = WIKI_LINK_PIPED.replace_all(&text, "$1").into_owned();
    text = WIKI_LINK_SIMPLE.replace_all(&text, "$1").into_owned();
    text = EXT_LINK_LABELED.replace_all(&text, "$1").into_owned();
    text = EXT_LINK_BARE.replace_all(&text, "$1").into_owned();
    text = WIKI_BOLD_ITALIC.replace_all(&text, "$1").into_owned();
    text = WIKI_BOLD.replace_all(&text, "$1").into_owned();
    text = WIKI_ITALIC.replace_all(&text, "$1").into_owned();
    text = HTML_TAG.replace_all(&text, "").into_owned();
    text = decode_html_entities(&text);
    MULTI_SPACE.replace_all(&text, " ").trim().to_string()
}

fn expand_inline_templates(input: &str) -> String {
    let mut current = input.to_string();
    for _ in 0..4 {
        let next = WIKI_TEMPLATE_INLINE
            .replace_all(&current, |caps: &regex::Captures<'_>| {
                render_wiki_template(&caps[1])
            })
            .into_owned();
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn render_wiki_template(inner: &str) -> String {
    let parts: Vec<&str> = inner.split('|').map(str::trim).collect();
    if parts.is_empty() {
        return String::new();
    }
    let name = parts[0].to_ascii_lowercase();
    let positional: Vec<&str> = parts[1..]
        .iter()
        .copied()
        .filter(|part| !part.is_empty() && !part.contains('='))
        .collect();

    match name.as_str() {
        "il" | "sl" | "ml" | "al" | "cl" | "kl" | "pl" => {
            if positional.len() >= 2 {
                positional[1].to_string()
            } else if let Some(first) = positional.first() {
                (*first).to_string()
            } else {
                parts[1..]
                    .iter()
                    .find_map(|part| {
                        let (k, v) = part.split_once('=')?;
                        let key = k.trim().to_ascii_lowercase();
                        if matches!(key.as_str(), "name" | "page" | "text") {
                            Some(v.trim().to_string())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default()
            }
        }
        "c" | "color" => positional
            .get(1)
            .or(positional.first())
            .copied()
            .unwrap_or_default()
            .to_string(),
        "reflist" | "version history" | "toc" | "clear" | "anchor" | "blockquote top"
        | "blockquote bottom" => String::new(),
        _ => {
            if let Some(last) = positional.last() {
                (*last).to_string()
            } else {
                String::new()
            }
        }
    }
}

pub fn decode_html_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&ndash;", "-")
        .replace("&mdash;", "-")
}
