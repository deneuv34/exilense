import { describe, expect, it } from "vitest";
import { evaluate } from "../../src/domain/evaluator";
import { parseWaystoneText } from "../../src/domain/parser";
import { POE2_1_0_1_RULE_PACK } from "../../src/domain/rulesLoader";
import type { Profile } from "../../src/domain/types";

const BRIZLEROCK_PROFILE: Profile = {
  id: "brizlerock",
  revision: 1,
  name: "brizlerock",
  life: 2400,
  energyShield: 400,
  armour: 1200,
  res: {
    fire: { total: 56, cap: 75 },
    cold: { total: 89, cap: 75 },
    lightning: { total: 46, cap: 75 },
    chaos: { total: 7, cap: 75 }
  },
  usesArmour: false,
  needsCooldown: false,
  usesElementalDamage: true,
  modelSupported: true,
  avoid: []
};

const OVERCAPPED_PROFILE: Profile = {
  id: "overcapped",
  revision: 1,
  name: "Overcapped Tank",
  life: 4500,
  energyShield: 1200,
  armour: 12000,
  res: {
    fire: { total: 100, cap: 75 },
    cold: { total: 100, cap: 75 },
    lightning: { total: 100, cap: 75 },
    chaos: { total: 50, cap: 75 }
  },
  usesArmour: true,
  needsCooldown: true,
  usesElementalDamage: true,
  modelSupported: true,
  avoid: []
};

function wrapWaystone(lines: string[], header = ["Waystone (Tier 15)"]): string {
  return [
    "Item Class: Waystones",
    "Rarity: Rare",
    "Shattered Expanse",
    ...header,
    "--------",
    "Monster Level: 79",
    "--------",
    ...lines
  ].join("\n");
}

const ALL_POE2_101_MOD_SAMPLES: Array<{ line: string; expected: "scored" | "neutral"; id?: string }> = [
  // Core W1-W8 (including client wording variations)
  { line: "-10% maximum Player Resistances", expected: "scored", id: "W1" },
  { line: "Monsters deal 25% of Damage as Extra Chaos", expected: "scored", id: "W2" },
  { line: "Players have 40% less Recovery Rate of Life and Energy Shield", expected: "scored", id: "W3" },
  { line: "Players have 40% less Recovery Rate of Life, Mana and Energy Shield", expected: "scored", id: "W3" },
  { line: "Monsters have 20% increased Attack, Cast and Movement Speed", expected: "scored", id: "W4" },
  { line: "Monsters have 20% increased Attack, Cast, and Movement Speed", expected: "scored", id: "W4" },
  { line: "30% increased Monster Damage", expected: "scored", id: "W5" },
  { line: "Monsters Break Armour equal to 40% of Physical Damage dealt", expected: "scored", id: "W6" },
  { line: "Monsters break Armour equal to 40% of Physical Damage dealt", expected: "scored", id: "W6" },
  { line: "Players have 30% less Cooldown Recovery Rate", expected: "scored", id: "W7" },
  { line: "+35% Monster Elemental Resistances", expected: "scored", id: "W8" },
  { line: "35% Monster Elemental Resistances", expected: "scored", id: "W8" },

  // Elemental hazards E1-E8
  { line: "Monsters deal 25% of Damage as Extra Fire", expected: "scored", id: "E1" },
  { line: "Monsters deal 25% of Damage as Extra Cold", expected: "scored", id: "E2" },
  { line: "Monsters deal 25% of Damage as Extra Lightning", expected: "scored", id: "E3" },
  { line: "Monster Damage Penetrates 15% Elemental Resistances", expected: "scored", id: "E4" },
  { line: "Players are periodically Cursed with Elemental Weakness", expected: "scored", id: "E5" },
  { line: "Players are Cursed with Elemental Weakness", expected: "scored", id: "E5" },
  { line: "Monster have 92% increased Elemental Ailment Application", expected: "scored", id: "E6" },
  { line: "Monsters have 92% increased Elemental Ailment Application", expected: "scored", id: "E6" },
  { line: "Monsters have 80% increased Freeze Buildup", expected: "scored", id: "E7" },
  { line: "Monsters have 80% increased Shock Chance", expected: "scored", id: "E8" },

  // Monster offense M1-M13
  { line: "Monsters have 260% increased Critical Hit Chance", expected: "scored", id: "M1" },
  { line: "Monsters have 35% Critical Damage Bonus", expected: "scored", id: "M2" },
  { line: "Monsters have +35% Critical Damage Bonus", expected: "scored", id: "M2" },
  { line: "Monsters fire 2 additional Projectiles", expected: "scored", id: "M3" },
  { line: "Players and Monsters fire 2 additional Projectiles", expected: "scored", id: "M3" },
  { line: "Monsters have 50% increased Area of Effect", expected: "scored", id: "M4" },
  { line: "Monsters have 50% increased Accuracy Rating", expected: "scored", id: "M5" },
  { line: "Monsters have 60% increased Stun Buildup", expected: "scored", id: "M6" },
  { line: "Monsters have 40% chance to Poison on Hit", expected: "scored", id: "M7" },
  { line: "Monsters have 40% chance to inflict Bleeding on Hit", expected: "scored", id: "M8" },
  { line: "Monsters inflict 2 Grasping Vines on Hit", expected: "scored", id: "M9" },
  { line: "Monsters inflict 1 Grasping Vine on Hit", expected: "scored", id: "M9" },
  { line: "Monsters have 25% chance to steal Power, Frenzy and Endurance charges on Hit", expected: "scored", id: "M10" },
  { line: "Monsters steal Power, Frenzy and Endurance charges on Hit", expected: "scored", id: "M10" },
  { line: "Rare Monsters deal 35% increased Damage", expected: "scored", id: "M11" },
  { line: "Rare Monsters have 1 additional Modifier", expected: "scored", id: "M12" },
  { line: "Rare Monsters have 2 additional Modifiers", expected: "scored", id: "M12" },
  { line: "Rare Monsters in your Maps have 1 additional Modifier", expected: "scored", id: "M12" },
  { line: "Rare Monsters in your Maps have 2 additional Modifiers", expected: "scored", id: "M12" },
  { line: "Unique Monsters have 1 additional Rare Modifier", expected: "scored", id: "M13" },
  { line: "Unique Monsters have 2 additional Rare Modifiers", expected: "scored", id: "M13" },
  { line: "Unique Monsters in your Maps have 1 additional Rare Modifier", expected: "scored", id: "M13" },
  { line: "Unique Monsters in your Maps have 2 additional Rare Modifiers", expected: "scored", id: "M13" },

  // Monster tankiness T1-T8
  { line: "45% more Monster Life", expected: "scored", id: "T1" },
  { line: "Monsters gain 35% of maximum Life as Extra maximum Energy Shield", expected: "scored", id: "T2" },
  { line: "Monsters are Armoured", expected: "scored", id: "T3" },
  { line: "Monsters are Evasive", expected: "scored", id: "T4" },
  { line: "Monsters take 50% reduced Extra Damage from Critical Hits", expected: "scored", id: "T5" },
  { line: "60% less effect of Curses on Monsters", expected: "scored", id: "T6" },
  { line: "Monsters have 75% increased Ailment Threshold", expected: "scored", id: "T7" },
  { line: "Monsters have 75% increased Stun Threshold", expected: "scored", id: "T8" },

  // Player debuffs / curses / ground / area hazards P1-P12
  { line: "Players gain 40% reduced Flask Charges", expected: "scored", id: "P1" },
  { line: "Players are periodically Cursed with Temporal Chains", expected: "scored", id: "P2" },
  { line: "Players are Cursed with Temporal Chains", expected: "scored", id: "P2" },
  { line: "Players are periodically Cursed with Enfeeble", expected: "scored", id: "P3" },
  { line: "Players are Cursed with Enfeeble", expected: "scored", id: "P3" },
  { line: "Area has patches of Ignited Ground", expected: "scored", id: "P4" },
  { line: "Area has patches of Chilled Ground", expected: "scored", id: "P5" },
  { line: "Area has patches of Shocked Ground", expected: "scored", id: "P6" },
  { line: "Area has patches of Mana Siphoning Ground", expected: "scored", id: "P7" },
  { line: "Players in Area are 42% Delirious", expected: "scored", id: "P8" },
  { line: "Players are 18% Delirious", expected: "scored", id: "P8" },
  { line: "Players and their Minions deal no damage for 3 out of every 10 seconds", expected: "scored", id: "P9" },
  { line: "Players are Marked for Death for 10 seconds\nafter killing a Rare or Unique monster", expected: "scored", id: "P10" },
  { line: "Players are Marked for Death for 1 second\nafter killing a Rare or Unique monster", expected: "scored", id: "P10" },
  { line: "Players have 3% less Movement and Skill Speed for each time they've used a Skill Recently", expected: "scored", id: "P11" },
  { line: "Players have 25% less maximum Life and Energy Shield", expected: "scored", id: "P12" },

  // Abyssal hazards A1-A4
  { line: "Natural Rare Monsters in Area Eat the Souls of slain Monsters in their Presence", expected: "scored", id: "A1" },
  { line: "Natural Rare Monsters in Area have 1 extra Abyssal Modifier", expected: "scored", id: "A2" },
  { line: "Natural Rare Monsters in Area have 2 extra Abyssal Modifiers", expected: "scored", id: "A2" },
  { line: "Abyssal Monsters have increased Difficulty and Reward for each closed Pit", expected: "scored", id: "A3" },
  { line: "Abyssal Monsters in Map have increased Difficulty and Reward for each closed Pit", expected: "scored", id: "A3" },
  { line: "Map is overrun by the Abyssal", expected: "scored", id: "A4" },
  { line: "Area is overrun by the Abyssal", expected: "scored", id: "A4" },

  // All neutral / content / reward / upside fromAreaMods matchers
  { line: "2 additional Rare Monsters are spawned from Abysses", expected: "neutral" },
  { line: "2 additional Rare Monsters are spawned from Abysses in Map", expected: "neutral" },
  { line: "25% increased Magic Pack Size", expected: "neutral" },
  { line: "15% reduced Magic Pack Size", expected: "neutral" },
  { line: "20% increased Pack Size", expected: "neutral" },
  { line: "10% reduced Pack Size", expected: "neutral" },
  { line: "20% increased Pack Size in Map", expected: "neutral" },
  { line: "10% reduced Pack Size in Map", expected: "neutral" },
  { line: "30% increased Quantity of Items found", expected: "neutral" },
  { line: "30% increased Quantity of Items found in Map", expected: "neutral" },
  { line: "15% reduced Quantity of Items found", expected: "neutral" },
  { line: "15% reduced Quantity of Items found in Map", expected: "neutral" },
  { line: "40% increased Quantity of Waystones found", expected: "neutral" },
  { line: "40% increased Quantity of Waystones found in Map", expected: "neutral" },
  { line: "50% increased amount of Magic Chests", expected: "neutral" },
  { line: "20% reduced amount of Magic Chests", expected: "neutral" },
  { line: "50% increased amount of Rare Chests", expected: "neutral" },
  { line: "20% reduced amount of Rare Chests", expected: "neutral" },
  { line: "25% increased number of Monster Packs", expected: "neutral" },
  { line: "25% increased number of Monster Packs in your Maps", expected: "neutral" },
  { line: "15% reduced number of Monster Packs", expected: "neutral" },
  { line: "15% reduced number of Monster Packs in your Maps", expected: "neutral" },
  { line: "25% more effect of Curses on Monsters", expected: "neutral" },
  { line: "25% less Monster Life", expected: "neutral" },
  { line: "Abyss Cracks have 50% chance to spawn all Monsters as at least Magic", expected: "neutral" },
  { line: "Abyss Cracks spawn all Monsters as at least Magic", expected: "neutral" },
  { line: "Abyss Pits have 50% chance to spawn all Monsters as at least Magic", expected: "neutral" },
  { line: "Abyss Pits spawn all Monsters as at least Magic", expected: "neutral" },
  { line: "Abyss Pits in Map are 50% less likely to have no Rewards", expected: "neutral" },
  { line: "Abyss Pits in Area are 50% less likely to have no Rewards", expected: "neutral" },
  { line: "Abyss Pits in Map always have Rewards", expected: "neutral" },
  { line: "Abyss Pits in Area always have Rewards", expected: "neutral" },
  { line: "Abyss Pits in Map are twice as likely to have Rewards", expected: "neutral" },
  { line: "Abyss Pits in Area are twice as likely to have Rewards", expected: "neutral" },
  { line: "Abyssal Monsters grant 35% increased Experience", expected: "neutral" },
  { line: "Abyss Monsters in your Maps grant 35% increased Experience", expected: "neutral" },
  { line: "Abyssal Monsters grant 15% reduced Experience", expected: "neutral" },
  { line: "Abyss monsters in your Maps grant 15% reduced Experience", expected: "neutral" },
  { line: "Abysses spawn 40% increased Monsters", expected: "neutral" },
  { line: "Abysses in Map spawn 40% increased Monsters", expected: "neutral" },
  { line: "Abysses spawn 20% reduced Monsters", expected: "neutral" },
  { line: "Abysses in Map spawn 20% reduced Monsters", expected: "neutral" },
  { line: "Abysses lead to an Abyssal Boss", expected: "neutral" },
  { line: "Abysses lead to an Abyssal Depths", expected: "neutral" },
  { line: "Area contains 4 additional packs of Beasts", expected: "neutral" },
  { line: "Area contains 4 additional packs of Bramble Monsters", expected: "neutral" },
  { line: "Area contains 4 additional packs of Ezomyte Monsters", expected: "neutral" },
  { line: "Area contains 4 additional packs of Faridun Monsters", expected: "neutral" },
  { line: "Area contains 4 additional packs of Iron Guards", expected: "neutral" },
  { line: "Area contains 4 additional packs of Plagued Monsters", expected: "neutral" },
  { line: "Area contains 4 additional packs of Transcended Monsters", expected: "neutral" },
  { line: "Area contains 4 additional packs of Undead", expected: "neutral" },
  { line: "Area contains 4 additional packs of Vaal Monsters", expected: "neutral" },
  { line: "Area contains 2 additional Incubator Queens", expected: "neutral" },
  { line: "Area contains an additional Incubator Queen", expected: "neutral" },
  { line: "Area contains 2 additional Magic Chests", expected: "neutral" },
  { line: "Area contains an additional Magic Chest", expected: "neutral" },
  { line: "Map contains 2 additional Rare Chests", expected: "neutral" },
  { line: "Area contains 2 additional Rare Chests", expected: "neutral" },
  { line: "Your Maps contain 2 additional Rare Chests", expected: "neutral" },
  { line: "Map contains an additional Rare Chest", expected: "neutral" },
  { line: "Area contains an additional Rare Chest", expected: "neutral" },
  { line: "Your Maps contain an additional Rare Chest", expected: "neutral" },
  { line: "40% increased Magic Monsters", expected: "neutral" },
  { line: "Map has 40% increased Magic Monsters", expected: "neutral" },
  { line: "40% increased Rare Monsters", expected: "neutral" },
  { line: "Map has 40% increased number of Rare Monsters", expected: "neutral" },
  { line: "Monster have 30% reduced Elemental Ailment Application", expected: "neutral" },
  { line: "Players fire 2 additional Projectiles", expected: "neutral" },
  { line: "Monsters have 25% reduced Accuracy Rating", expected: "neutral" },
  { line: "Monsters have 25% reduced Area of Effect", expected: "neutral" },
  { line: "Monsters have 15% reduced Attack, Cast and Movement Speed", expected: "neutral" },
  { line: "Monsters have 50% reduced Critical Hit Chance", expected: "neutral" },
  { line: "Monsters take 25% increased Extra Damage from Critical Hits", expected: "neutral" },
  { line: "Players gain 30% increased Flask Charges", expected: "neutral" },
  { line: "Players have 25% more Recovery Rate of Life and Energy Shield", expected: "neutral" },
  { line: "Players have 25% more Recovery Rate of Life, Mana and Energy Shield", expected: "neutral" },
  { line: "Players have 25% more Cooldown Recovery Rate", expected: "neutral" },
  { line: "Players have 3% more Movement and Skill Speed for each time they've used a Skill Recently", expected: "neutral" },
  { line: "Players have 20% more maximum Life and Energy Shield", expected: "neutral" },
  { line: "Players steal the Eaten Souls of Slain Rare Monsters in Area", expected: "neutral" },
  { line: "Rare Monsters deal 20% reduced Damage", expected: "neutral" }
];

describe("PoE 2 1.0.1 EN Waystone parser & declarative evaluator", () => {
  it("scores the user's real Tier 7 Magic Waystone against brizlerock without REVIEW", () => {
    const screenshotSample = [
      "Item Class: Waystones",
      "Rarity: Magic",
      "Waystone (Tier 7) of Overpowering",
      "--------",
      "Monster Level: 71",
      "--------",
      "Monster have 92% increased Elemental Ailment Application",
      "--------",
      "Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once."
    ].join("\n");

    const parsed = parseWaystoneText(screenshotSample, POE2_1_0_1_RULE_PACK);
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;

    expect(parsed.tier).toBe(7);
    expect(parsed.issues).toEqual([]);
    expect(parsed.mods).toEqual([{ id: "E6", value: 92, sourceLine: 7 }]);
    expect(parsed.totalCandidateLines).toBe(1);
    expect(parsed.recognizedUniqueModCount).toBe(1);
    expect(parsed.recognizedNeutralCount).toBe(0);

    const evaluated = evaluate(
      {
        profile: BRIZLEROCK_PROFILE,
        mods: parsed.mods,
        issues: parsed.issues,
        ruleVersion: parsed.ruleVersion,
        lineRefs: parsed.lineRefs,
        totalCandidateLines: parsed.totalCandidateLines,
        recognizedUniqueModCount: parsed.recognizedUniqueModCount,
        recognizedNeutralCount: parsed.recognizedNeutralCount
      },
      POE2_1_0_1_RULE_PACK
    );

    expect(evaluated.verdict).not.toBe("REVIEW");
    expect(evaluated.verdict).toBe("CAUTION");
    expect(evaluated.score).toBe(25);
    expect(evaluated.coverage.label).toBe("1 of 1 modifier line recognized");
    expect(evaluated.contributionDetails).toEqual([
      { id: "E6", label: "Increased monster Elemental Ailment Application", points: 25 }
    ]);

    const cappedEval = evaluate(
      {
        profile: OVERCAPPED_PROFILE,
        mods: parsed.mods,
        issues: parsed.issues,
        ruleVersion: parsed.ruleVersion,
        totalCandidateLines: parsed.totalCandidateLines,
        recognizedUniqueModCount: parsed.recognizedUniqueModCount,
        recognizedNeutralCount: parsed.recognizedNeutralCount
      },
      POE2_1_0_1_RULE_PACK
    );
    expect(cappedEval.verdict).toBe("LOW");
    expect(cappedEval.score).toBe(10);
  });

  it("recognizes every PoE 2 1.0.1 fromAreaMods and extra Waystone matcher with zero UNKNOWN_MOD and zero AMBIGUOUS_MOD", () => {
    const matchedPatternIds = new Set<string>();

    for (const sample of ALL_POE2_101_MOD_SAMPLES) {
      const parsed = parseWaystoneText(wrapWaystone([sample.line]), POE2_1_0_1_RULE_PACK);
      expect(parsed.ok, `failed to parse: ${sample.line}`).toBe(true);
      if (!parsed.ok) continue;

      expect(parsed.issues, `unexpected issues for: ${sample.line}`).toEqual([]);
      expect(parsed.totalCandidateLines, `candidate count for: ${sample.line}`).toBe(1);
      expect(parsed.recognizedUniqueModCount, `recognized count for: ${sample.line}`).toBe(1);

      if (sample.expected === "scored") {
        expect(parsed.mods, `expected scored mod for: ${sample.line}`).toHaveLength(1);
        expect(parsed.mods[0]?.id).toBe(sample.id);
        expect(parsed.recognizedNeutralCount).toBe(0);
        matchedPatternIds.add(parsed.mods[0]!.id);
      } else {
        expect(parsed.mods, `expected neutral mod for: ${sample.line}`).toHaveLength(0);
        expect(parsed.recognizedNeutralCount).toBe(1);
      }
    }

    const definedIds = POE2_1_0_1_RULE_PACK.patterns.map((p) => p.id).sort();
    expect(Array.from(matchedPatternIds).sort()).toEqual(definedIds);
  });

  it("handles PoE 2 metadata prefixes, tier extraction/derivation, and unidentified tier lines", () => {
    const fullMeta = [
      "Item Class: Waystones",
      "Rarity: Rare",
      "Corrupted Crucible",
      "Waystone (Tier 14)",
      "--------",
      "Waystone Tier: 16 (augmented)",
      "Monster Level: 80 (augmented)",
      "Area Level: 80",
      "Revives Available: 2",
      "Pack Size: +24% (augmented)",
      "Monster Pack Size: +24% (augmented)",
      "Magic Monsters: +50% (augmented)",
      "Rare Monsters: +40% (augmented)",
      "Waystone Drop Chance: +180% (augmented)",
      "Item Rarity: +60% (augmented)",
      "Item Quantity: +20% (augmented)",
      "Monster Rarity: +45% (augmented)",
      "Monster Effectiveness: +10% (augmented)",
      "Quality: +20% (augmented)",
      "Item Level: 82",
      "--------",
      "Monsters have 18% increased Attack, Cast and Movement Speed",
      "Monsters Break Armour equal to 35% of Physical Damage dealt",
      "--------",
      "Corrupted",
      "Twice Corrupted",
      "Mirrored",
      "Sanctified",
      "Split",
      "Note: ~price 10 chaos",
      "Can be used in a personal Map Device, allowing you to enter a Map."
    ].join("\n");

    const parsed = parseWaystoneText(fullMeta, POE2_1_0_1_RULE_PACK);
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;
    expect(parsed.tier).toBe(16);
    expect(parsed.issues).toEqual([]);
    expect(parsed.mods.map((m) => [m.id, m.value])).toEqual([
      ["W4", 18],
      ["W6", 35]
    ]);

    const derivedFromMonsterLevel = parseWaystoneText(
      [
        "Item Class: Waystones",
        "Rarity: Magic",
        "Plain Waystone",
        "--------",
        "Monster Level: 71",
        "--------",
        "25% increased Monster Damage"
      ].join("\n"),
      POE2_1_0_1_RULE_PACK
    );
    expect(derivedFromMonsterLevel.ok).toBe(true);
    if (derivedFromMonsterLevel.ok) {
      expect(derivedFromMonsterLevel.tier).toBe(7);
      expect(derivedFromMonsterLevel.issues).toEqual([]);
    }

    const unidWithTier = parseWaystoneText(
      [
        "Item Class: Waystones",
        "Rarity: Rare",
        "Unknown Waystone",
        "--------",
        "Unidentified (Tier 12)"
      ].join("\n"),
      POE2_1_0_1_RULE_PACK
    );
    expect(unidWithTier.ok).toBe(true);
    if (unidWithTier.ok) {
      expect(unidWithTier.tier).toBe(12);
      expect(unidWithTier.issues).toContain("UNIDENTIFIED");
    }

    expect(
      parseWaystoneText(
        [
          "Item Class: Waystones",
          "Rarity: Magic",
          "Waystone (Tier 17)",
          "--------",
          "25% increased Monster Damage"
        ].join("\n"),
        POE2_1_0_1_RULE_PACK
      )
    ).toMatchObject({ ok: false, code: "UNSUPPORTED_TIER" });
  });

  it("joins 2-line Marked for Death in plain and Ctrl+Alt+C copies, and rejects half-copied lines", () => {
    const advanced = parseWaystoneText(
      [
        "Item Class: Waystones",
        "Rarity: Rare",
        "Grim Crossing",
        "Waystone (Tier 15)",
        "--------",
        "Monster Level: 79",
        "--------",
        "{ Prefix Modifier \"Fierce\" (Tier: 1) }",
        "32(25-35)% increased Monster Damage",
        "{ Suffix Modifier \"of Marking\" (Tier: 1) }",
        "Players are Marked for Death for 10(8-12) seconds",
        "after killing a Rare or Unique monster (desecrated)",
        "{ Prefix Modifier \"Brimming\" (Tier: 1) }",
        "Map has 40(30-45)% increased Magic Monsters (augmented)"
      ].join("\n"),
      POE2_1_0_1_RULE_PACK
    );
    expect(advanced.ok).toBe(true);
    if (!advanced.ok) return;

    expect(advanced.issues).toEqual([]);
    expect(advanced.totalCandidateLines).toBe(3);
    expect(advanced.recognizedUniqueModCount).toBe(3);
    expect(advanced.recognizedNeutralCount).toBe(1);
    expect(advanced.mods).toEqual([
      { id: "W5", value: 32, sourceLine: 9 },
      { id: "P10", value: 10, sourceLine: 11 }
    ]);

    const evaluated = evaluate(
      {
        profile: BRIZLEROCK_PROFILE,
        mods: advanced.mods,
        issues: advanced.issues,
        ruleVersion: advanced.ruleVersion,
        totalCandidateLines: advanced.totalCandidateLines,
        recognizedUniqueModCount: advanced.recognizedUniqueModCount,
        recognizedNeutralCount: advanced.recognizedNeutralCount
      },
      POE2_1_0_1_RULE_PACK
    );
    expect(evaluated.verdict).toBe("CAUTION");
    expect(evaluated.score).toBe(45);
    expect(evaluated.contributionDetails).toEqual([
      { id: "P10", label: "Marked for Death after killing Rare or Unique", points: 25 },
      { id: "W5", label: "Increased monster damage", points: 20 }
    ]);

    const truncatedHalf = parseWaystoneText(
      wrapWaystone(["Players are Marked for Death for 10 seconds"]),
      POE2_1_0_1_RULE_PACK
    );
    expect(truncatedHalf.ok).toBe(true);
    if (truncatedHalf.ok) {
      expect(truncatedHalf.issues).toContain("UNKNOWN_MOD");
    }
  });

  it("evaluates neutral-only Waystones as LOW (0 / 100) with clear explanation and no DUPLICATE_MOD", () => {
    const neutralOnly = parseWaystoneText(
      wrapWaystone([
        "Area contains 4 additional packs of Undead",
        "Area contains 4 additional packs of Beasts",
        "Map has 45% increased Magic Monsters"
      ]),
      POE2_1_0_1_RULE_PACK
    );
    expect(neutralOnly.ok).toBe(true);
    if (!neutralOnly.ok) return;

    expect(neutralOnly.issues).toEqual([]);
    expect(neutralOnly.mods).toEqual([]);
    expect(neutralOnly.recognizedNeutralCount).toBe(3);
    expect(neutralOnly.recognizedUniqueModCount).toBe(3);

    const evaluated = evaluate(
      {
        profile: BRIZLEROCK_PROFILE,
        mods: neutralOnly.mods,
        issues: neutralOnly.issues,
        ruleVersion: neutralOnly.ruleVersion,
        totalCandidateLines: neutralOnly.totalCandidateLines,
        recognizedUniqueModCount: neutralOnly.recognizedUniqueModCount,
        recognizedNeutralCount: neutralOnly.recognizedNeutralCount
      },
      POE2_1_0_1_RULE_PACK
    );

    expect(evaluated.verdict).toBe("LOW");
    expect(evaluated.score).toBe(0);
    expect(evaluated.contributionDetails).toEqual([]);
    expect(evaluated.coverage.label).toBe("3 of 3 modifier lines recognized");
    expect(evaluated.reasons).toEqual([
      {
        kind: "contribution",
        code: "NEUTRAL",
        points: 0,
        text: "Recognized neutral/content modifiers only (+0)"
      }
    ]);
  });

  it("scores elemental_res_gap and elemental_overcap_gap rules dynamically by profile resistances", () => {
    const extraColdParsed = parseWaystoneText(
      wrapWaystone([
        "Monsters deal 30% of Damage as Extra Fire",
        "Monsters deal 30% of Damage as Extra Cold",
        "Players are periodically Cursed with Elemental Weakness"
      ]),
      POE2_1_0_1_RULE_PACK
    );
    expect(extraColdParsed.ok).toBe(true);
    if (!extraColdParsed.ok) return;

    // brizlerock: Fire 56/75 (gap -> E1=25), Cold 89/75 (capped -> E2=12),
    // Fire/Lightning overcap < 20 (E5=25) => total 62 (HIGH)
    const brizEval = evaluate(
      {
        profile: BRIZLEROCK_PROFILE,
        mods: extraColdParsed.mods,
        issues: extraColdParsed.issues,
        ruleVersion: extraColdParsed.ruleVersion
      },
      POE2_1_0_1_RULE_PACK
    );
    expect(brizEval.contributions).toEqual({ E1: 25, E2: 12, E5: 25 });
    expect(brizEval.score).toBe(62);
    expect(brizEval.verdict).toBe("HIGH");

    // overcapped: all 100/75 (+25 overcap) => E1=12, E2=12, E5=10 => total 34 (CAUTION)
    const tankEval = evaluate(
      {
        profile: OVERCAPPED_PROFILE,
        mods: extraColdParsed.mods,
        issues: extraColdParsed.issues,
        ruleVersion: extraColdParsed.ruleVersion
      },
      POE2_1_0_1_RULE_PACK
    );
    expect(tankEval.contributions).toEqual({ E1: 12, E2: 12, E5: 10 });
    expect(tankEval.score).toBe(34);
    expect(tankEval.verdict).toBe("CAUTION");
  });

  it("still routes genuinely unknown modifiers to REVIEW with NO SCORE", () => {
    const parsed = parseWaystoneText(
      wrapWaystone([
        "Monster have 92% increased Elemental Ailment Application",
        "Area has Uncharted Void Storms"
      ]),
      POE2_1_0_1_RULE_PACK
    );
    expect(parsed.ok).toBe(true);
    if (!parsed.ok) return;

    expect(parsed.issues).toEqual(["UNKNOWN_MOD"]);
    expect(parsed.lineRefs).toEqual([{ lineNumber: 9, code: "UNKNOWN_MOD" }]);

    const evaluated = evaluate(
      {
        profile: BRIZLEROCK_PROFILE,
        mods: parsed.mods,
        issues: parsed.issues,
        ruleVersion: parsed.ruleVersion,
        lineRefs: parsed.lineRefs,
        totalCandidateLines: parsed.totalCandidateLines,
        recognizedUniqueModCount: parsed.recognizedUniqueModCount,
        recognizedNeutralCount: parsed.recognizedNeutralCount
      },
      POE2_1_0_1_RULE_PACK
    );
    expect(evaluated.verdict).toBe("REVIEW");
    expect(evaluated.score).toBeNull();
    expect(evaluated.coverage.label).toBe("1 of 2 modifier lines recognized");
  });
});
