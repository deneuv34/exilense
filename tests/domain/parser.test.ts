import { describe, expect, it } from "vitest";
import { DUELIST_DEMO_PROFILE } from "../../src/domain/demoSamples";
import { evaluate } from "../../src/domain/evaluator";
import { MAX_INPUT_BYTES, parseWaystoneText } from "../../src/domain/parser";
import { DEMO_RULE_PACK } from "../../src/domain/rulesLoader";
import type { RulePack } from "../../src/domain/types";

const BASE_HEADER = [
  "Item Class: Waystones",
  "Rarity: Rare",
  "Shattered Trail",
  "--------",
  "Waystone Tier: 15",
  "Waystone Drop Chance: +110% (augmented)",
  "--------"
];

describe("Waystone EN parser (QA-09, QA-10, QA-11, QA-12)", () => {
  it("rejects empty, NUL, oversize, non-Waystone, multiple items, rarity, tier, and locale", () => {
    expect(parseWaystoneText("   \n\t ", DEMO_RULE_PACK)).toMatchObject({ ok: false, code: "EMPTY" });
    expect(parseWaystoneText("Item Class: Waystones\0", DEMO_RULE_PACK)).toMatchObject({
      ok: false,
      code: "INVALID_NUL"
    });
    expect(parseWaystoneText("a".repeat(MAX_INPUT_BYTES + 1), DEMO_RULE_PACK)).toMatchObject({
      ok: false,
      code: "OVERSIZE"
    });
    expect(
      parseWaystoneText("Item Class: Helmets\nRarity: Rare\nIron Helm", DEMO_RULE_PACK)
    ).toMatchObject({ ok: false, code: "NOT_WAYSTONE" });
    expect(
      parseWaystoneText(
        "Item Class: Waystones\nRarity: Rare\nItem Class: Waystones\nRarity: Magic",
        DEMO_RULE_PACK
      )
    ).toMatchObject({ ok: false, code: "MULTIPLE_ITEMS" });
    expect(
      parseWaystoneText(
        "Item Class: Waystones\nRarity: Normal\n--------\nWaystone Tier: 10",
        DEMO_RULE_PACK
      )
    ).toMatchObject({ ok: false, code: "UNSUPPORTED_RARITY" });
    expect(
      parseWaystoneText(
        [
          "Item Class: Waystones",
          "Rarity: Magic",
          "--------",
          "Waystone Tier: 17",
          "--------",
          "20% increased Monster Damage"
        ].join("\n"),
        DEMO_RULE_PACK
      )
    ).toMatchObject({ ok: false, code: "UNSUPPORTED_TIER" });
    expect(
      parseWaystoneText("Gegenstandsklasse: Wegsteine\nSeltenheit: Selten", DEMO_RULE_PACK)
    ).toMatchObject({ ok: false, code: "UNSUPPORTED_LOCALE" });
  });

  it("normalizes CRLF, double spaces, Unicode minus, and keeps line provenance (QA-10)", () => {
    const lf = [
      ...BASE_HEADER,
      "-8% maximum Player Resistances",
      "22% increased Monster Damage"
    ].join("\n");

    const crlf = [
      "Item Class:  Waystones",
      "Rarity:   Rare",
      "Shattered  Trail",
      "--------",
      "Waystone Tier:  15",
      "Waystone Drop Chance: +110% (augmented)",
      "--------",
      "  22%   increased Monster  Damage  ",
      "\u22128% maximum  Player Resistances"
    ].join("\r\n");

    const a = parseWaystoneText(lf, DEMO_RULE_PACK);
    const b = parseWaystoneText(crlf, DEMO_RULE_PACK);
    expect(a.ok && b.ok).toBe(true);
    if (!a.ok || !b.ok) return;

    expect(a.issues).toEqual([]);
    expect(b.issues).toEqual([]);
    expect(a.mods.map((m) => ({ id: m.id, value: m.value })).sort((x, y) => x.id.localeCompare(y.id))).toEqual(
      b.mods.map((m) => ({ id: m.id, value: m.value })).sort((x, y) => x.id.localeCompare(y.id))
    );
    expect(a.mods.find((m) => m.id === "W1")?.sourceLine).toBe(8);
    expect(b.mods.find((m) => m.id === "W1")?.sourceLine).toBe(9);
  });

  it("flags unknown, duplicate, out-of-domain, unidentified, truncated, no-mod, and ambiguous lines (QA-11, QA-12)", () => {
    const unknown = parseWaystoneText(
      [...BASE_HEADER, "20% increased Monster Damage", "Area has Burning Ground"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(unknown.ok).toBe(true);
    if (unknown.ok) {
      expect(unknown.issues).toContain("UNKNOWN_MOD");
      expect(unknown.totalCandidateLines).toBe(2);
      expect(unknown.recognizedUniqueModCount).toBe(1);
      expect(unknown.lineRefs).toEqual([{ lineNumber: 9, code: "UNKNOWN_MOD" }]);
    }

    const duplicate = parseWaystoneText(
      [...BASE_HEADER, "20% increased Monster Damage", "25% increased Monster Damage"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(duplicate.ok && duplicate.issues.includes("DUPLICATE_MOD")).toBe(true);

    const outOfDomain = parseWaystoneText(
      [...BASE_HEADER, "-45% maximum Player Resistances"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(outOfDomain.ok && outOfDomain.issues.includes("OUT_OF_DOMAIN_VALUE")).toBe(true);

    const unidentified = parseWaystoneText(
      ["Item Class: Waystones", "Rarity: Rare", "--------", "Waystone Tier: 15", "Unidentified"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(unidentified.ok && unidentified.issues.includes("UNIDENTIFIED")).toBe(true);
    expect(unidentified.ok && unidentified.issues.includes("NO_MODS")).toBe(true);

    const headerOnly = parseWaystoneText(
      ["Item Class: Waystones", "Rarity: Magic", "Hollow Waystone"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(headerOnly.ok && headerOnly.issues.includes("TRUNCATED")).toBe(true);
    expect(headerOnly.ok && headerOnly.issues.includes("NO_MODS")).toBe(true);

    const ambiguousPack: RulePack = {
      ...DEMO_RULE_PACK,
      patterns: [
        ...DEMO_RULE_PACK.patterns,
        {
          id: "W5",
          label: "Duplicate damage regex",
          regex: "^(\\d+)% increased Monster Damage$",
          signMode: "positive",
          scoring: { kind: "fixed", points: 10 }
        }
      ]
    };
    const ambiguous = parseWaystoneText(
      [...BASE_HEADER, "20% increased Monster Damage"].join("\n"),
      ambiguousPack
    );
    expect(ambiguous.ok && ambiguous.issues.includes("AMBIGUOUS_MOD")).toBe(true);
  });

  it("checks exact multi-aspect W4 match and does not fuzzy match partial lines", () => {
    const partial = parseWaystoneText(
      [...BASE_HEADER, "Monsters have 15% increased Attack and Movement Speed"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(partial.ok).toBe(true);
    if (partial.ok) {
      expect(partial.issues).toContain("UNKNOWN_MOD");
      expect(partial.mods).toHaveLength(0);
    }

    const full = parseWaystoneText(
      [...BASE_HEADER, "Monsters have 15% increased Attack, Cast, and Movement Speed"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(full.ok).toBe(true);
    if (full.ok) {
      expect(full.issues).toEqual([]);
      expect(full.mods[0]).toMatchObject({ id: "W4", value: 15 });
    }
  });

  it("parses PoE 2 Ctrl+Alt+C advanced modifier format identically to plain Ctrl+C and preserves sourceLine", () => {
    const plain = parseWaystoneText(
      [
        ...BASE_HEADER,
        "22% increased Monster Damage",
        "\u22128% maximum Player Resistances",
        "Monsters deal 20% of Damage as Extra Chaos",
        "Players have 36% less Recovery Rate of Life and Energy Shield",
        "+35% Monster Elemental Resistances"
      ].join("\n"),
      DEMO_RULE_PACK
    );

    const advanced = parseWaystoneText(
      [
        ...BASE_HEADER,
        "{ Prefix Modifier \"Fierce\" (Tier: 2) \u2014 Damage }",
        "22(20-25)% increased Monster Damage",
        "{ Suffix Modifier \"of Vulnerability\" (Tier: 1) \u2014 Resistance }",
        "\u22128(\u221210\u2013\u22126)% maximum Player Resistances",
        "{ Fractured Suffix Modifier \"of Chaos\" (Tier: 1) }",
        "Monsters deal 20(15-25)% of Damage as Extra Chaos (fractured)",
        "{ Desecrated Suffix Modifier \"of Exhaustion\" (Tier: 1) }",
        "Players have 36(30-40)% less Recovery Rate of Life and Energy Shield (desecrated)",
        "{ Suffix Modifier \"of Warding\" (Tier: 1) }",
        "+35(30-40)% Monster Elemental Resistances (implicit)"
      ].join("\n"),
      DEMO_RULE_PACK
    );

    expect(plain.ok && advanced.ok).toBe(true);
    if (!plain.ok || !advanced.ok) return;

    expect(advanced.issues).toEqual([]);
    expect(advanced.totalCandidateLines).toBe(plain.totalCandidateLines);
    expect(advanced.recognizedUniqueModCount).toBe(plain.recognizedUniqueModCount);
    expect(
      advanced.mods.map((m) => ({ id: m.id, value: m.value })).sort((x, y) => x.id.localeCompare(y.id))
    ).toEqual(
      plain.mods.map((m) => ({ id: m.id, value: m.value })).sort((x, y) => x.id.localeCompare(y.id))
    );
    expect(advanced.mods.find((m) => m.id === "W5")?.sourceLine).toBe(9);
    expect(advanced.mods.find((m) => m.id === "W1")?.sourceLine).toBe(11);
    expect(advanced.mods.find((m) => m.id === "W2")?.sourceLine).toBe(13);
    expect(advanced.mods.find((m) => m.id === "W3")?.sourceLine).toBe(15);
    expect(advanced.mods.find((m) => m.id === "W8")?.sourceLine).toBe(17);

    const plainEval = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: plain.mods,
      issues: plain.issues,
      ruleVersion: plain.ruleVersion
    });
    const advancedEval = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: advanced.mods,
      issues: advanced.issues,
      ruleVersion: advanced.ruleVersion
    });
    expect(advancedEval.verdict).toBe(plainEval.verdict);
    expect(advancedEval.score).toBe(plainEval.score);

    const negativeWithPositiveBounds = parseWaystoneText(
      [...BASE_HEADER, "-8(6-10)% maximum Player Resistances"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(negativeWithPositiveBounds.ok).toBe(true);
    if (negativeWithPositiveBounds.ok) {
      expect(negativeWithPositiveBounds.issues).toEqual([]);
      expect(negativeWithPositiveBounds.mods).toEqual([{ id: "W1", value: 8, sourceLine: 8 }]);
    }
  });

  it("parses normal Ctrl+C Waystone lines carrying inline PoE 2 source tags", () => {
    const parsed = parseWaystoneText(
      [
        ...BASE_HEADER,
        "22% increased Monster Damage (fractured)",
        "-8% maximum Player Resistances (desecrated)"
      ].join("\n"),
      DEMO_RULE_PACK
    );
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;

    expect(parsed.issues).toEqual([]);
    expect(parsed.mods).toEqual([
      { id: "W5", value: 22, sourceLine: 8 },
      { id: "W1", value: 8, sourceLine: 9 }
    ]);
  });

  it("flags unknown mods and truncated headers in advanced format for REVIEW without silently dropping lines", () => {
    const unknownWithHeaders = parseWaystoneText(
      [
        ...BASE_HEADER,
        "{ Prefix Modifier \"Abounding\" (Tier: 1) }",
        "Map has 20(15-20)% increased Monster Rarity",
        "{ Enchantment }",
        "Players are 18% Delirious (enchant)"
      ].join("\n"),
      DEMO_RULE_PACK
    );
    expect(unknownWithHeaders.ok).toBe(true);
    if (unknownWithHeaders.ok) {
      expect(unknownWithHeaders.issues).toContain("UNKNOWN_MOD");
      expect(unknownWithHeaders.totalCandidateLines).toBe(2);
      expect(unknownWithHeaders.recognizedUniqueModCount).toBe(0);
      expect(unknownWithHeaders.lineRefs).toEqual([
        { lineNumber: 9, code: "UNKNOWN_MOD" },
        { lineNumber: 11, code: "UNKNOWN_MOD" }
      ]);
    }

    const danglingEof = parseWaystoneText(
      [
        ...BASE_HEADER,
        "{ Prefix Modifier \"Fierce\" (Tier: 2) }",
        "22(20-25)% increased Monster Damage",
        "{ Suffix Modifier \"of Vulnerability\" (Tier: 1) }"
      ].join("\n"),
      DEMO_RULE_PACK
    );
    expect(danglingEof.ok && danglingEof.issues.includes("TRUNCATED")).toBe(true);

    const consecutiveHeaders = parseWaystoneText(
      [
        ...BASE_HEADER,
        "{ Prefix Modifier \"A\" }",
        "{ Suffix Modifier \"B\" }",
        "22(20-25)% increased Monster Damage"
      ].join("\n"),
      DEMO_RULE_PACK
    );
    expect(consecutiveHeaders.ok && consecutiveHeaders.issues.includes("TRUNCATED")).toBe(true);

    const unclosedHeader = parseWaystoneText(
      [
        ...BASE_HEADER,
        "{ Prefix Modifier \"Broken\"",
        "22% increased Monster Damage"
      ].join("\n"),
      DEMO_RULE_PACK
    );
    expect(unclosedHeader.ok && unclosedHeader.issues.includes("UNKNOWN_MOD")).toBe(true);

    const standaloneTag = parseWaystoneText(
      [...BASE_HEADER, "(desecrated)"].join("\n"),
      DEMO_RULE_PACK
    );
    expect(standaloneTag.ok && standaloneTag.issues.includes("UNKNOWN_MOD")).toBe(true);
  });

  it("classifies advanced-format Tablet as NOT_WAYSTONE and doubled paste as MULTIPLE_ITEMS", () => {
    const tabletLines = [
      "Item Class: Tablet",
      "Rarity: Magic",
      "Abounding Overseer Tablet",
      "--------",
      "Item Level: 76",
      "--------",
      "{ Implicit Modifier }",
      "Empowers the Map Boss of a Map",
      "9 uses remaining",
      "--------",
      "{ Prefix Modifier \"Abounding\" (Tier: 1) }",
      "Map has 20(15-20)% increased Monster Rarity",
      "--------",
      "Can be used in a personal Map Device to add modifiers to a Map."
    ];

    const singleTablet = parseWaystoneText(tabletLines.join("\n"), DEMO_RULE_PACK);
    expect(singleTablet).toMatchObject({ ok: false, code: "NOT_WAYSTONE" });
    if (!singleTablet.ok) {
      expect(singleTablet.message).not.toContain("Tablet");
      expect(singleTablet.message).not.toContain("Abounding");
    }

    const doubledTablet = parseWaystoneText(
      [...tabletLines, ...tabletLines].join("\n"),
      DEMO_RULE_PACK
    );
    expect(doubledTablet).toMatchObject({ ok: false, code: "MULTIPLE_ITEMS" });
  });

  it("treats augmented revives as metadata without creating an unknown modifier issue", () => {
    const parsed = parseWaystoneText(
      [
        ...BASE_HEADER.slice(0, 6),
        "Revives Available: 2 (augmented)",
        "--------",
        "22% increased Monster Damage"
      ].join("\n"),
      DEMO_RULE_PACK
    );
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;

    expect(parsed.issues).toEqual([]);
    expect(parsed.totalCandidateLines).toBe(1);
    expect(parsed.recognizedUniqueModCount).toBe(1);
    expect(parsed.mods).toEqual([{ id: "W5", value: 22, sourceLine: 9 }]);
  });

  it("does not treat a merged advanced modifier header with nested braces as metadata", () => {
    const parsed = parseWaystoneText(
      [
        ...BASE_HEADER,
        '{ Prefix Modifier "A" { Suffix Modifier "B" }',
        "22% increased Monster Damage"
      ].join("\n"),
      DEMO_RULE_PACK
    );
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;

    expect(parsed.issues).toContain("UNKNOWN_MOD");
    expect(parsed.lineRefs).toContainEqual({ lineNumber: 8, code: "UNKNOWN_MOD" });
  });
});
