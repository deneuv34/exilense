import type {
  IssueCode,
  LineIssueRef,
  ModEntry,
  ModSignMode,
  ParseRejected,
  ParseResult,
  RejectionCode,
  RulePack
} from "./types";

export const MAX_INPUT_BYTES = 16 * 1024;

const utf8Encoder = new TextEncoder();

interface NormalizedLine {
  sourceLine: number;
  text: string;
}

const SEPARATOR_REGEX = /^-{3,}$/;

const ADVANCED_MOD_HEADER_REGEX =
  /^\{\s*(?:(?:[A-Za-z-]+\s+)*Modifier|Enchantment)\b[^}]*\}$/i;

const ADVANCED_ROLL_RANGE_REGEX =
  /([+-]?\d+(?:\.\d+)?)\(\s*[+-]?\d+(?:\.\d+)?(?:\s*-\s*[+-]?\d+(?:\.\d+)?)?\s*\)/g;

const TRAILING_MOD_TAG_REGEX =
  /(?:\s*\((?:implicit|enchant|fractured|desecrated|crafted|mutated|unscalable)\))+$/i;

const LOCALIZED_HEADER_PATTERNS: RegExp[] = [
  /^(?:Gegenstandsklasse|Seltenheit|Wegstein-Stufe):/i,
  /^(?:Classe d'objet|Rareté|Palier de Pierre de chemin):/i,
  /^(?:Класс предмета|Редкость):/i,
  /^(?:Clase de objeto|Rareza):/i,
  /^(?:Classe de Item|Raridade):/i,
  /^(?:アイテムクラス|レアリティ):/,
  /^(?:아이템 종류|희귀도):/,
  /^(?:物品種類|物品类型|稀有度):/,
  /^(?:ประเภทไอเท็ม|ความหายาก):/
];

function reject(code: RejectionCode, message: string, fixHint: string): ParseRejected {
  return { ok: false, code, message, fixHint };
}

function normalizeLineText(line: string): string {
  return line
    .replace(/[\u2212\u2013\u2014]/g, "-")
    .replace(/[ \t]+/g, " ")
    .trim();
}

function normalizeModifierLine(text: string): string {
  const stripped = text
    .replace(TRAILING_MOD_TAG_REGEX, "")
    .replace(ADVANCED_ROLL_RANGE_REGEX, "$1")
    .replace(/[ \t]+/g, " ")
    .trim();
  return stripped.length > 0 ? stripped : text;
}

function splitSections(lines: NormalizedLine[]): NormalizedLine[][] {
  const sections: NormalizedLine[][] = [[]];
  for (const line of lines) {
    if (SEPARATOR_REGEX.test(line.text)) {
      sections.push([]);
      continue;
    }
    const current = sections[sections.length - 1];
    if (current) {
      current.push(line);
    }
  }
  return sections;
}

function extractModValue(match: RegExpExecArray, signMode: ModSignMode): number | null {
  if (signMode === "presence") {
    return 1;
  }
  const captured = match[1];
  if (captured === undefined) {
    return null;
  }
  const num = Number(captured);
  if (!Number.isSafeInteger(num)) {
    return null;
  }
  return signMode === "negative_magnitude" ? Math.abs(num) : num;
}

export function parseWaystoneText(rawText: string, pack: RulePack): ParseResult {
  const byteLength = utf8Encoder.encode(rawText).byteLength;
  if (byteLength > MAX_INPUT_BYTES) {
    return reject(
      "OVERSIZE",
      `Input exceeds the ${MAX_INPUT_BYTES.toLocaleString("en-US")}-byte UTF-8 limit.`,
      "Copy a single plain Waystone tooltip from Path of Exile 2."
    );
  }

  if (rawText.includes("\0")) {
    return reject(
      "INVALID_NUL",
      "Input contains invalid NUL characters.",
      "Copy plain text directly from the game client without binary data."
    );
  }

  const normalizedLines: NormalizedLine[] = rawText
    .replace(/\r\n/g, "\n")
    .replace(/\r/g, "\n")
    .split("\n")
    .map((line, index) => ({
      sourceLine: index + 1,
      text: normalizeLineText(line)
    }));

  const nonEmptyLines = normalizedLines.filter((line) => line.text.length > 0);
  if (nonEmptyLines.length === 0) {
    return reject(
      "EMPTY",
      "Input is empty.",
      "Hover over a Waystone in Path of Exile 2, press Ctrl+C or Ctrl+Alt+C, then paste it into the input box."
    );
  }

  const itemClassLines = nonEmptyLines.filter((line) => /^Item Class:/i.test(line.text));
  const rarityLines = nonEmptyLines.filter((line) => /^Rarity:/i.test(line.text));
  if (itemClassLines.length > 1 || rarityLines.length > 1) {
    return reject(
      "MULTIPLE_ITEMS",
      "Multiple items detected in a single input.",
      "Paste exactly one Waystone copy at a time."
    );
  }

  if (
    itemClassLines.length === 0 &&
    nonEmptyLines.some((line) => LOCALIZED_HEADER_PATTERNS.some((p) => p.test(line.text)))
  ) {
    return reject(
      "UNSUPPORTED_LOCALE",
      "Only English (EN) Waystone text is supported.",
      "Switch the game client language to English before copying the item."
    );
  }

  const itemClassLine = itemClassLines[0];
  if (!itemClassLine) {
    return reject(
      "NOT_WAYSTONE",
      "Input does not look like a Path of Exile 2 Waystone copy.",
      "Copy an entire Waystone tooltip starting with Item Class: Waystones."
    );
  }

  const itemClassValue = itemClassLine.text.replace(/^Item Class:\s*/i, "").trim();
  if (itemClassValue !== "Waystones") {
    return reject(
      "NOT_WAYSTONE",
      "Only Waystones are supported by this analyzer.",
      "Copy a Magic or Rare Waystone instead of another item class."
    );
  }

  const rarityLine = rarityLines[0];
  if (!rarityLine) {
    return reject(
      "UNSUPPORTED_RARITY",
      "Missing item rarity line.",
      "Copy the full Waystone tooltip including the Rarity line."
    );
  }

  const rarity = rarityLine.text.replace(/^Rarity:\s*/i, "").trim();
  if (!pack.supportedRarities.includes(rarity)) {
    return reject(
      "UNSUPPORTED_RARITY",
      `Rarity "${rarity}" is outside MVP scope (supported: ${pack.supportedRarities.join(", ")}).`,
      "Use a Magic or Rare identified Waystone."
    );
  }

  const sections = splitSections(normalizedLines);
  const headerSection = (sections[0] ?? []).filter((line) => line.text.length > 0);
  const rarityIdxInHeader = headerSection.findIndex((line) => /^Rarity:/i.test(line.text));
  const titleLines =
    rarityIdxInHeader >= 0
      ? headerSection.slice(rarityIdxInHeader + 1).map((line) => line.text)
      : [];
  const itemName = titleLines.length > 0 ? titleLines.join(" ") : null;

  const issues = new Set<IssueCode>();
  const lineRefs: LineIssueRef[] = [];
  const mods: ModEntry[] = [];
  const seenModIds = new Set<string>();
  let recognizedMetadataCount = 0;
  let totalCandidateLines = 0;
  let tier: number | null = null;

  const metadataRegexes = pack.metadataPatterns.map((src) => new RegExp(src));
  const compiledPatterns = pack.patterns.map((pattern) => ({
    ...pattern,
    compiled: new RegExp(pattern.regex)
  }));

  if (sections.length === 1) {
    issues.add("TRUNCATED");
  }

  const lastNonEmpty = nonEmptyLines[nonEmptyLines.length - 1];
  if (lastNonEmpty && SEPARATOR_REGEX.test(lastNonEmpty.text)) {
    issues.add("TRUNCATED");
  }

  for (const section of sections.slice(1)) {
    const sectionLines = section.filter((line) => line.text.length > 0);
    let pendingAdvancedModHeader = false;

    for (const line of sectionLines) {
      if (line.text === "Unidentified") {
        if (pendingAdvancedModHeader) {
          issues.add("TRUNCATED");
          pendingAdvancedModHeader = false;
        }
        issues.add("UNIDENTIFIED");
        recognizedMetadataCount += 1;
        continue;
      }

      if (line.text === "..." || line.text === "\u2026") {
        pendingAdvancedModHeader = false;
        issues.add("TRUNCATED");
        totalCandidateLines += 1;
        lineRefs.push({ lineNumber: line.sourceLine, code: "UNKNOWN_MOD" });
        continue;
      }

      const danglingTier = /^Waystone Tier:\s*$/i.test(line.text);
      if (danglingTier) {
        if (pendingAdvancedModHeader) {
          issues.add("TRUNCATED");
          pendingAdvancedModHeader = false;
        }
        issues.add("TRUNCATED");
        recognizedMetadataCount += 1;
        continue;
      }

      const tierMatch = /^Waystone Tier:\s*(\d+)$/.exec(line.text);
      if (tierMatch && tierMatch[1] !== undefined) {
        if (pendingAdvancedModHeader) {
          issues.add("TRUNCATED");
          pendingAdvancedModHeader = false;
        }
        const parsedTier = Number(tierMatch[1]);
        if (!pack.supportedTiers.includes(parsedTier)) {
          return reject(
            "UNSUPPORTED_TIER",
            `Waystone Tier ${parsedTier} is outside the active rule pack range.`,
            "Check the active rule pack or use a supported tier."
          );
        }
        tier = parsedTier;
        recognizedMetadataCount += 1;
        continue;
      }

      if (ADVANCED_MOD_HEADER_REGEX.test(line.text)) {
        if (pendingAdvancedModHeader) {
          issues.add("TRUNCATED");
        }
        pendingAdvancedModHeader = true;
        recognizedMetadataCount += 1;
        continue;
      }

      if (metadataRegexes.some((regex) => regex.test(line.text))) {
        if (pendingAdvancedModHeader) {
          issues.add("TRUNCATED");
          pendingAdvancedModHeader = false;
        }
        recognizedMetadataCount += 1;
        continue;
      }

      pendingAdvancedModHeader = false;
      totalCandidateLines += 1;
      const candidateText = normalizeModifierLine(line.text);
      const matches: Array<{ id: string; value: number }> = [];
      for (const pattern of compiledPatterns) {
        const match = pattern.compiled.exec(candidateText);
        if (match) {
          const value = extractModValue(match, pattern.signMode);
          if (value !== null) {
            matches.push({ id: pattern.id, value });
          }
        }
      }

      if (matches.length === 0) {
        issues.add("UNKNOWN_MOD");
        lineRefs.push({ lineNumber: line.sourceLine, code: "UNKNOWN_MOD" });
        continue;
      }

      if (matches.length > 1) {
        issues.add("AMBIGUOUS_MOD");
        lineRefs.push({ lineNumber: line.sourceLine, code: "AMBIGUOUS_MOD" });
        continue;
      }

      const matched = matches[0]!;
      const domain = pack.valueDomains[matched.id];
      if (domain && (matched.value < domain.min || matched.value > domain.max)) {
        issues.add("OUT_OF_DOMAIN_VALUE");
        lineRefs.push({
          lineNumber: line.sourceLine,
          code: "OUT_OF_DOMAIN_VALUE",
          modId: matched.id
        });
      }

      if (seenModIds.has(matched.id)) {
        issues.add("DUPLICATE_MOD");
        lineRefs.push({
          lineNumber: line.sourceLine,
          code: "DUPLICATE_MOD",
          modId: matched.id
        });
      } else {
        seenModIds.add(matched.id);
      }

      mods.push({
        id: matched.id,
        value: matched.value,
        sourceLine: line.sourceLine
      });
    }

    if (pendingAdvancedModHeader) {
      issues.add("TRUNCATED");
    }
  }

  if (totalCandidateLines === 0) {
    issues.add("NO_MODS");
  }

  return {
    ok: true,
    itemName,
    rarity,
    tier,
    mods,
    issues: Array.from(issues).sort(),
    lineRefs,
    recognizedMetadataCount,
    totalCandidateLines,
    recognizedUniqueModCount: seenModIds.size,
    ruleVersion: pack.ruleVersion,
    patch: pack.patch
  };
}
