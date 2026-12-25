import { describe, expect, it } from "vitest";
import {
  formatBatchReport,
  verifySampleBatch,
  type SampleAnnotation
} from "../../scripts/verify-samples";
import { DEMO_SAMPLES } from "../../src/domain/demoSamples";

describe("EX-15/QA-22 sanitized sample verifier", () => {
  it("verifies demo samples with annotations and never leaks raw text or item names", () => {
    const annotations: Record<string, SampleAnnotation> = {
      high: {
        expectedVerdict: "HIGH",
        expectedTier: 15,
        expectedModIds: ["W2", "W3"],
        expectedIssues: []
      },
      caution: {
        expectedVerdict: "CAUTION",
        expectedTier: 14,
        expectedModIds: ["W1"],
        expectedIssues: []
      },
      review: {
        expectedVerdict: "REVIEW",
        expectedTier: 15,
        expectedModIds: ["W2", "W3", "W5"],
        expectedIssues: ["UNKNOWN_MOD"]
      },
      low: {
        expectedVerdict: "LOW",
        expectedTier: 10,
        expectedModIds: ["W8"],
        expectedIssues: []
      },
      avoid: {
        expectedVerdict: "LOW",
        expectedTier: 12,
        expectedModIds: ["W7", "W8"],
        expectedIssues: []
      },
      error: {
        expectedVerdict: "ERROR",
        expectedRejectionCode: "NOT_WAYSTONE",
        expectedTier: null,
        expectedModIds: [],
        expectedIssues: []
      }
    };

    const report = verifySampleBatch(
      DEMO_SAMPLES.map((sample) => ({ id: sample.id, text: sample.text })),
      annotations
    );

    expect(report.total).toBe(6);
    expect(report.completeCount).toBe(4);
    expect(report.reviewCount).toBe(1);
    expect(report.errorCount).toBe(1);
    expect(report.unsafeLowOnIncompleteCount).toBe(0);
    expect(report.mismatchCount).toBe(0);

    const output = formatBatchReport(report);
    expect(output).not.toContain("Blood Conduit");
    expect(output).not.toContain("Iron Crest");
    expect(output).not.toContain("Monsters deal");
    expect(output).not.toContain("Hollow Waystone");
    expect(JSON.stringify(report)).not.toContain("Blood Conduit");
    expect(JSON.stringify(report)).not.toContain("Iron Crest");
  });

  it("records annotation mismatches for wrong expected verdict or mod IDs", () => {
    const report = verifySampleBatch(
      DEMO_SAMPLES.filter((sample) => sample.id === "high").map((sample) => ({
        id: sample.id,
        text: sample.text
      })),
      {
        high: {
          expectedVerdict: "LOW",
          expectedModIds: ["W5"]
        }
      }
    );

    expect(report.mismatchCount).toBe(1);
    expect(report.rows[0]?.ok).toBe(false);
    expect(report.rows[0]?.failures).toEqual([
      "verdict expected=LOW actual=HIGH",
      "modIds expected=[W5] actual=[W2,W3]"
    ]);
  });

  it("evaluates an augmented revives Ctrl+Alt+C sample as complete", () => {
    const sampleText = [
      "Item Class: Waystones",
      "Rarity: Rare",
      "Ashen Vault",
      "--------",
      "Waystone Tier: 15",
      "Revives Available: 2 (augmented)",
      "--------",
      '{ Prefix Modifier "Fierce" (Tier: 2) }',
      "22(20-25)% increased Monster Damage"
    ].join("\n");

    const report = verifySampleBatch([{ id: "D01", text: sampleText }]);
    expect(report.completeCount).toBe(1);
    expect(report.reviewCount).toBe(0);
    expect(report.errorCount).toBe(0);
    expect(report.unsafeLowOnIncompleteCount).toBe(0);
    expect(report.rows[0]).toMatchObject({
      id: "D01",
      ok: true,
      verdict: "LOW",
      score: 20,
      tier: 15,
      modIds: ["W5"],
      issues: [],
      recognizedUnique: 1,
      totalCandidates: 1
    });
  });
});
