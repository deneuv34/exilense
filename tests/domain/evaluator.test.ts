import { describe, expect, it } from "vitest";
import { DUELIST_DEMO_PROFILE } from "../../src/domain/demoSamples";
import { evaluate } from "../../src/domain/evaluator";
import type { ModEntry, ModId } from "../../src/domain/types";

describe("evaluator invariants and boundaries (EX-07, EX-09, QA-13..QA-16)", () => {
  it("uses exact rational cross-multiplication for W1 25% threshold", () => {
    // r=80, cap=80, m=5 => r0=80 (D0=200), r1=75 (D1=250) => exactly +25% => W1=30
    const exact25 = evaluate({
      profile: {
        ...DUELIST_DEMO_PROFILE,
        res: {
          ...DUELIST_DEMO_PROFILE.res,
          fire: { total: 80, cap: 80 }
        }
      },
      mods: [{ id: "W1", value: 5 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(exact25.w1Simulation?.fire.deltaPct).toBe(25);
    expect(exact25.contributions.W1).toBe(30);

    // r=75, cap=75, m=6 => r0=75 (D0=250), r1=69 (D1=310) => +24% => W1=15
    const below25 = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [{ id: "W1", value: 6 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(below25.w1Simulation?.fire.deltaPct).toBe(24);
    expect(below25.contributions.W1).toBe(15);
  });

  it("does not grant B1 when W1 contributes zero points alongside W5", () => {
    const res = evaluate({
      profile: {
        ...DUELIST_DEMO_PROFILE,
        res: {
          fire: { total: 60, cap: 75 },
          cold: { total: 60, cap: 75 },
          lightning: { total: 60, cap: 75 },
          chaos: { total: 10, cap: 75 }
        }
      },
      mods: [
        { id: "W1", value: 8 },
        { id: "W5", value: 20 }
      ],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(res.contributions.W1).toBe(0);
    expect(res.contributions.B1).toBeUndefined();
    expect(res.score).toBe(20);
    expect(res.verdict).toBe("LOW");
  });

  it("respects threshold boundaries 29/30 for Chaos & W3, 11/12 for W4, and 19/20 for W5", () => {
    const chaos29 = evaluate({
      profile: {
        ...DUELIST_DEMO_PROFILE,
        res: { ...DUELIST_DEMO_PROFILE.res, chaos: { total: 29, cap: 75 } }
      },
      mods: [{ id: "W2", value: 10 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    const chaos30 = evaluate({
      profile: {
        ...DUELIST_DEMO_PROFILE,
        res: { ...DUELIST_DEMO_PROFILE.res, chaos: { total: 30, cap: 75 } }
      },
      mods: [{ id: "W2", value: 10 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(chaos29.contributions.W2).toBe(30);
    expect(chaos30.contributions.W2).toBe(15);

    const w3_29 = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [{ id: "W3", value: 29 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    const w3_30 = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [{ id: "W3", value: 30 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(w3_29.contributions.W3).toBe(15);
    expect(w3_30.contributions.W3).toBe(20);

    const w4_11 = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [{ id: "W4", value: 11 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    const w4_12 = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [{ id: "W4", value: 12 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(w4_11.contributions.W4).toBe(10);
    expect(w4_12.contributions.W4).toBe(15);

    const w5_19 = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [{ id: "W5", value: 19 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    const w5_20 = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [{ id: "W5", value: 20 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(w5_19.contributions.W5).toBe(10);
    expect(w5_20.contributions.W5).toBe(20);
  });

  it("keeps avoid warnings visible under REVIEW and is invariant to modifier order", () => {
    const profile = { ...DUELIST_DEMO_PROFILE, avoid: ["W8" as ModId] };
    const forward: ModEntry[] = [
      { id: "W1", value: 8 },
      { id: "W5", value: 25 },
      { id: "W8", value: 35 }
    ];
    const reversed = [...forward].reverse();

    const r1 = evaluate({ profile, mods: forward, issues: [], ruleVersion: "0.1-demo" });
    const r2 = evaluate({ profile, mods: reversed, issues: [], ruleVersion: "0.1-demo" });
    expect(r1.score).toBe(r2.score);
    expect(r1.verdict).toBe("AVOID");
    expect(r2.verdict).toBe("AVOID");
    expect(r1.reasons.map((r) => r.code)).toEqual(r2.reasons.map((r) => r.code));

    const reviewWithAvoid = evaluate({
      profile,
      mods: forward,
      issues: ["UNKNOWN_MOD"],
      ruleVersion: "0.1-demo"
    });
    expect(reviewWithAvoid.verdict).toBe("REVIEW");
    expect(reviewWithAvoid.score).toBeNull();
    expect(reviewWithAvoid.matchedAvoid).toEqual(["W8"]);
    expect(reviewWithAvoid.reasons[0]?.kind).toBe("issue");
    expect(reviewWithAvoid.reasons[1]?.kind).toBe("avoid");
  });

  it("forces REVIEW when modelSupported is false and passes bounded seeded fuzz checks", () => {
    const unsupported = evaluate({
      profile: { ...DUELIST_DEMO_PROFILE, modelSupported: false },
      mods: [{ id: "W5", value: 20 }],
      issues: [],
      ruleVersion: "0.1-demo"
    });
    expect(unsupported.verdict).toBe("REVIEW");
    expect(unsupported.score).toBeNull();
    expect(unsupported.issues).toContain("MODEL_UNSUPPORTED");

    let seed = 42;
    const rand = (): number => {
      seed = (seed * 1664525 + 1013904223) >>> 0;
      return seed / 0xffffffff;
    };
    const allIds: ModId[] = ["W1", "W2", "W3", "W4", "W5", "W6", "W7", "W8"];

    for (let i = 0; i < 60; i++) {
      const picked: ModId[] = allIds.filter(() => rand() > 0.5);
      const selected: ModId[] = picked.length > 0 ? picked : ["W5"];
      const mods: ModEntry[] = selected.map((id) => ({
        id,
        value: Math.floor(rand() * 40) + 1
      }));
      const result = evaluate({
        profile: DUELIST_DEMO_PROFILE,
        mods,
        issues: [],
        ruleVersion: "0.1-demo"
      });
      expect(result.score).not.toBeNull();
      expect(result.score!).toBeGreaterThanOrEqual(0);
      expect(result.score!).toBeLessThanOrEqual(100);
    }
  });
});
