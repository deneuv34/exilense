import { describe, expect, it } from "vitest";
import rawPoe2Pack from "../../rules/poe2-1.0.1.en.json";
import {
  DEFAULT_PATCH_ID,
  DEMO_RULE_PACK,
  PATCH_OPTIONS,
  POE2_1_0_1_RULE_PACK,
  RULE_PACKS_BY_PATCH,
  getRulePackForPatch,
  parseRulePack
} from "../../src/domain/rulesLoader";

describe("rule pack loader and patch registry", () => {
  it("loads schema v1 demo pack with synthesized W1-W8 scoring and empty neutralPatterns", () => {
    expect(DEMO_RULE_PACK.schemaVersion).toBe(1);
    expect(DEMO_RULE_PACK.ruleVersion).toBe("0.1-demo");
    expect(DEMO_RULE_PACK.status).toBe("unverified_demo");
    expect(DEMO_RULE_PACK.neutralPatterns).toEqual([]);
    expect(DEMO_RULE_PACK.patterns).toHaveLength(8);
    expect(DEMO_RULE_PACK.patterns.find((p) => p.id === "W1")?.scoring).toEqual({
      kind: "w1_max_res_sim",
      high: 30,
      low: 15,
      none: 0
    });
    expect(DEMO_RULE_PACK.patterns.find((p) => p.id === "W6")?.scoring).toEqual({
      kind: "profile_flag",
      flag: "usesArmour",
      dependent: 20,
      independent: 5
    });
  });

  it("loads schema v2 PoE 2 1.0.1 EN pack and validates every numeric valueDomain", () => {
    expect(POE2_1_0_1_RULE_PACK.schemaVersion).toBe(2);
    expect(POE2_1_0_1_RULE_PACK.patch).toBe("poe2-1.0.1-en");
    expect(POE2_1_0_1_RULE_PACK.ruleVersion).toBe("1.0.1-beta.1");
    expect(POE2_1_0_1_RULE_PACK.status).toBe("provisional");
    expect(POE2_1_0_1_RULE_PACK.neutralPatterns.length).toBeGreaterThan(20);
    expect(POE2_1_0_1_RULE_PACK.patterns.length).toBeGreaterThanOrEqual(50);

    for (const pattern of POE2_1_0_1_RULE_PACK.patterns) {
      if (pattern.signMode !== "presence") {
        expect(POE2_1_0_1_RULE_PACK.valueDomains[pattern.id]).toBeDefined();
        expect(pattern.valueDomain).toEqual(POE2_1_0_1_RULE_PACK.valueDomains[pattern.id]);
      }
    }
  });

  it("resolves registered patches and keeps PATCH_OPTIONS synced with RULE_PACKS_BY_PATCH", () => {
    expect(DEFAULT_PATCH_ID).toBe("poe2-1.0.1-en");
    expect(getRulePackForPatch("poe2-1.0.1-en")).toBe(POE2_1_0_1_RULE_PACK);
    expect(getRulePackForPatch("0.1-demo")).toBe(DEMO_RULE_PACK);
    expect(getRulePackForPatch("poe2-next-unverified")).toBeNull();
    expect(getRulePackForPatch("toString")).toBeNull();

    for (const option of PATCH_OPTIONS) {
      const pack = RULE_PACKS_BY_PATCH[option.id];
      if (pack) {
        expect(option.packStatus).toBe(pack.status);
        expect(option.ruleVersion).toBe(pack.ruleVersion);
      } else {
        expect(option.id).toBe("poe2-next-unverified");
      }
    }
  });

  it("rejects malformed v2 rule packs at load boundary", () => {
    const missingDomain = structuredClone(rawPoe2Pack) as Record<string, unknown>;
    const patterns = (missingDomain.patterns as Array<Record<string, unknown>>).slice(0, 1);
    delete patterns[0]!.valueDomain;
    missingDomain.patterns = patterns;
    expect(() => parseRulePack(missingDomain)).toThrow(/valueDomain/i);

    const badScoring = structuredClone(rawPoe2Pack) as Record<string, unknown>;
    const badPatterns = (badScoring.patterns as Array<Record<string, unknown>>).slice(0, 1);
    badPatterns[0]!.scoring = { kind: "unknown_kind" };
    badScoring.patterns = badPatterns;
    expect(() => parseRulePack(badScoring)).toThrow(/unsupported/i);

    const duplicateId = structuredClone(rawPoe2Pack) as Record<string, unknown>;
    const first = (duplicateId.patterns as Array<Record<string, unknown>>)[0]!;
    duplicateId.patterns = [first, structuredClone(first)];
    expect(() => parseRulePack(duplicateId)).toThrow(/duplicate pattern ID/i);
  });
});
