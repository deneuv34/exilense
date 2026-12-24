import { describe, expect, it } from "vitest";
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
  it("rejects empty, NUL, oversize, non-Waystone, multiple items, rarity, tier, locale, and advanced format", () => {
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
        "Item Class: Maps\nRarity: Rare\nStrand Map\n--------\nMap Tier: 16",
        DEMO_RULE_PACK
      )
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
    expect(
      parseWaystoneText(
        [
          ...BASE_HEADER,
          "{ Prefix Modifier \"Burning\" }",
          "20% increased Monster Damage"
        ].join("\n"),
        DEMO_RULE_PACK
      )
    ).toMatchObject({ ok: false, code: "UNSUPPORTED_FORMAT" });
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
          signMode: "positive"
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
});
