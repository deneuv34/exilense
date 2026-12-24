import { describe, expect, it } from "vitest";
import vectors from "../../devkit/tests/risk-vectors.json";
import { classifyScore, evaluate } from "../../src/domain/evaluator";
import type { AnalysisInput, ContributionId, IssueCode, ModId } from "../../src/domain/types";

interface VectorCase {
  id: string;
  title: string;
  input: {
    profile: AnalysisInput["profile"];
    mods: Array<{ id: string; value: number }>;
    issues: string[];
    ruleVersion: string;
  };
  expected: {
    score: number | null;
    verdict: string;
    contributions?: Record<string, number>;
    fire?: { before: number; after: number; deltaPct: number };
  };
}

describe("devkit/tests/risk-vectors.json", () => {
  it.each((vectors.cases as VectorCase[]).map((tc) => [tc.id, tc.title, tc] as const))(
    "%s: %s",
    (_id, _title, tc) => {
      const input: AnalysisInput = {
        profile: tc.input.profile,
        mods: tc.input.mods.map((mod) => ({ id: mod.id as ModId, value: mod.value })),
        issues: tc.input.issues as IssueCode[],
        ruleVersion: tc.input.ruleVersion
      };

      const result = evaluate(input);
      expect(result.verdict).toBe(tc.expected.verdict);
      expect(result.score).toBe(tc.expected.score);

      if (tc.expected.contributions !== undefined) {
        const expectedEntries = Object.entries(tc.expected.contributions).sort(([a], [b]) =>
          a.localeCompare(b)
        );
        const actualEntries = Object.entries(
          result.contributions as Record<ContributionId, number>
        ).sort(([a], [b]) => a.localeCompare(b));
        expect(actualEntries).toEqual(expectedEntries);
      }

      if (tc.expected.fire !== undefined) {
        expect(result.w1Simulation).not.toBeNull();
        expect(result.w1Simulation?.fire.before).toBe(tc.expected.fire.before);
        expect(result.w1Simulation?.fire.after).toBe(tc.expected.fire.after);
        expect(result.w1Simulation?.fire.deltaPct).toBeCloseTo(tc.expected.fire.deltaPct, 6);
      }
    }
  );

  it("verifies Cold and Lightning simulations alongside Fire for V01 (W1=8)", () => {
    const v01 = (vectors.cases as VectorCase[]).find((c) => c.id === "V01")!;
    const result = evaluate({
      profile: v01.input.profile,
      mods: v01.input.mods.map((mod) => ({ id: mod.id as ModId, value: mod.value })),
      issues: v01.input.issues as IssueCode[],
      ruleVersion: v01.input.ruleVersion
    });

    expect(result.w1Simulation?.fire).toMatchObject({ before: 250, after: 330, deltaPct: 32 });
    expect(result.w1Simulation?.cold).toMatchObject({ before: 300, after: 330, deltaPct: 10 });
    expect(result.w1Simulation?.lightning).toMatchObject({ before: 400, after: 400, deltaPct: 0 });
    expect(result.w1Simulation?.worstElement).toBe("fire");
  });

  it.each(vectors.classification)(
    "classifyScore($raw) returns score=$score verdict=$verdict",
    ({ raw, score, verdict }) => {
      expect(classifyScore(raw)).toEqual({ score, verdict });
    }
  );
});
