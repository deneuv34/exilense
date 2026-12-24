import { describe, expect, it } from "vitest";
import { DUELIST_DEMO_PROFILE } from "../../src/domain/demoSamples";
import { evaluate, mapSummary } from "../../src/domain/evaluator";

describe("mapSummary overlay whitelist projection", () => {
  it("projects only allowed fields, caps reasons to 2, and reports remainder count", () => {
    const result = evaluate({
      profile: DUELIST_DEMO_PROFILE,
      mods: [
        { id: "W1", value: 8 },
        { id: "W2", value: 20 },
        { id: "W3", value: 36 },
        { id: "W5", value: 22 }
      ],
      issues: [],
      ruleVersion: "0.1-demo"
    });

    const summary = mapSummary(result, {
      requestId: "req-1",
      profileName: DUELIST_DEMO_PROFILE.name,
      tier: 15,
      itemName: "Blood Conduit",
      isDemo: true,
      isUnverifiedPack: true,
      durationSec: 8
    });

    expect(Object.keys(summary).sort()).toEqual([
      "coverageLabel",
      "durationSec",
      "isDemo",
      "isUnverifiedPack",
      "itemName",
      "moreReasonsCount",
      "profileName",
      "requestId",
      "score",
      "tier",
      "topReasons",
      "verdict"
    ]);
    expect(summary.verdict).toBe("HIGH");
    expect(summary.score).toBe(100);
    expect(summary.topReasons).toHaveLength(2);
    expect(summary.moreReasonsCount).toBe(result.reasons.length - 2);
  });
});
