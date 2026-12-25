import fs from "node:fs";
import path from "node:path";
import { DEMO_SAMPLES, DUELIST_DEMO_PROFILE } from "../src/domain/demoSamples";
import { evaluate } from "../src/domain/evaluator";
import { parseWaystoneText } from "../src/domain/parser";
import {
  DEMO_RULE_PACK,
  POE2_1_0_1_RULE_PACK,
  getRulePackForPatch
} from "../src/domain/rulesLoader";
import type { IssueCode, Profile, RejectionCode, RulePack, Verdict } from "../src/domain/types";

export interface SampleInput { id: string; text: string; }
export interface SampleAnnotation {
  expectedVerdict?: Verdict;
  expectedRejectionCode?: RejectionCode;
  expectedTier?: number | null;
  expectedModIds?: string[];
  expectedIssues?: IssueCode[];
}
export interface SampleCheckRow {
  id: string; ok: boolean; verdict: Verdict; score: number | null;
  rejectionCode: RejectionCode | null; tier: number | null; modIds: string[];
  issues: IssueCode[]; recognizedUnique: number; totalCandidates: number; failures: string[];
}
export interface BatchReport {
  ruleVersion: string; total: number; completeCount: number; reviewCount: number;
  errorCount: number; unsafeLowOnIncompleteCount: number; mismatchCount: number; rows: SampleCheckRow[];
}

const uniqueSorted = <T extends string>(items: T[]): T[] => Array.from(new Set(items)).sort();

function checkList<T extends string>(label: string, actual: T[], expected: T[] | undefined, failures: string[]): void {
  if (expected === undefined) return;
  const sorted = uniqueSorted(expected);
  if (actual.length !== sorted.length || actual.some((item, idx) => item !== sorted[idx])) {
    failures.push(`${label} expected=[${sorted.join(",")}] actual=[${actual.join(",")}]`);
  }
}

function checkAnnotation(row: Omit<SampleCheckRow, "ok" | "failures">, ann?: SampleAnnotation): string[] {
  if (!ann) return [];
  const failures: string[] = [];
  if (ann.expectedVerdict !== undefined && row.verdict !== ann.expectedVerdict)
    failures.push(`verdict expected=${ann.expectedVerdict} actual=${row.verdict}`);
  if (ann.expectedRejectionCode !== undefined && row.rejectionCode !== ann.expectedRejectionCode)
    failures.push(`rejectionCode expected=${ann.expectedRejectionCode} actual=${row.rejectionCode ?? "none"}`);
  if (ann.expectedTier !== undefined && row.tier !== ann.expectedTier)
    failures.push(`tier expected=${String(ann.expectedTier)} actual=${String(row.tier)}`);
  checkList("modIds", row.modIds, ann.expectedModIds, failures);
  checkList("issues", row.issues, ann.expectedIssues, failures);
  return failures;
}

export function verifySampleBatch(
  samples: SampleInput[],
  annotations: Record<string, SampleAnnotation> = {},
  pack: RulePack = DEMO_RULE_PACK,
  profile: Profile = DUELIST_DEMO_PROFILE
): BatchReport {
  const rows: SampleCheckRow[] = [];
  let completeCount = 0, reviewCount = 0, errorCount = 0, unsafeLowOnIncompleteCount = 0, mismatchCount = 0;

  for (const sample of samples) {
    const parsed = parseWaystoneText(sample.text, pack);
    const failures: string[] = [];
    let base: Omit<SampleCheckRow, "ok" | "failures">;
    if (!parsed.ok) {
      errorCount += 1;
      base = {
        id: sample.id, verdict: "ERROR", score: null, rejectionCode: parsed.code,
        tier: null, modIds: [], issues: [], recognizedUnique: 0, totalCandidates: 0
      };
    } else {
      const result = evaluate({
        profile, mods: parsed.mods, issues: parsed.issues, lineRefs: parsed.lineRefs,
        totalCandidateLines: parsed.totalCandidateLines,
        recognizedUniqueModCount: parsed.recognizedUniqueModCount,
        recognizedNeutralCount: parsed.recognizedNeutralCount,
        ruleVersion: parsed.ruleVersion
      }, pack);
      if (result.verdict === "REVIEW") reviewCount += 1;
      else if (result.issues.length === 0) completeCount += 1;
      if (result.issues.length > 0 && result.verdict === "LOW") {
        unsafeLowOnIncompleteCount += 1;
        failures.push("QA-22: incomplete parse produced LOW verdict");
      }
      base = {
        id: sample.id, verdict: result.verdict, score: result.score, rejectionCode: null,
        tier: parsed.tier, modIds: uniqueSorted(parsed.mods.map((m) => m.id)), issues: result.issues,
        recognizedUnique: result.coverage.recognizedUnique, totalCandidates: result.coverage.totalCandidates
      };
    }
    const annotationFailures = checkAnnotation(base, annotations[sample.id]);
    if (annotationFailures.length > 0) mismatchCount += 1;
    failures.push(...annotationFailures);
    rows.push({ ...base, ok: failures.length === 0, failures });
  }
  return {
    ruleVersion: pack.ruleVersion, total: samples.length, completeCount,
    reviewCount, errorCount, unsafeLowOnIncompleteCount, mismatchCount, rows
  };
}

export function formatBatchReport(report: BatchReport): string {
  const header = [
    `ExiLense sample verifier (ruleVersion=${report.ruleVersion})`,
    `total=${report.total} complete=${report.completeCount} review=${report.reviewCount} error=${report.errorCount} unsafeLow=${report.unsafeLowOnIncompleteCount} mismatches=${report.mismatchCount}`
  ];
  const body = report.rows.map((r) => {
    const detail = r.rejectionCode ? `reject=${r.rejectionCode}` : `cov=${r.recognizedUnique}/${r.totalCandidates}`;
    const fail = r.failures.length > 0 ? ` FAIL[${r.failures.join("; ")}]` : "";
    return `${r.ok ? "PASS" : "FAIL"} ${r.id} T${r.tier ?? "?"} ${r.verdict} score=${r.score ?? "-"} ${detail} mods=${r.modIds.join(",") || "-"} issues=${r.issues.join(",") || "-"}${fail}`;
  });
  return [...header, ...body].join("\n");
}

function resolveCliPack(args: string[], fallback: RulePack): RulePack {
  const packArg = args.find((a) => a.startsWith("--pack="));
  if (!packArg) return fallback;
  const patchId = packArg.slice("--pack=".length);
  const resolved = getRulePackForPatch(patchId);
  if (!resolved) {
    throw new Error(`Unknown rule pack "${patchId}".`);
  }
  return resolved;
}

function runCli(): number {
  const args = process.argv.slice(2);
  const strict = args.includes("--strict");
  if (args.includes("--demo")) {
    const pack = resolveCliPack(args, DEMO_RULE_PACK);
    const report = verifySampleBatch(DEMO_SAMPLES.map((s) => ({ id: s.id, text: s.text })), {}, pack);
    console.log(formatBatchReport(report));
    return report.mismatchCount > 0 || report.unsafeLowOnIncompleteCount > 0 ? 1 : 0;
  }
  const targetDir = path.resolve(args.find((a) => !a.startsWith("-")) ?? "local-samples");
  const files = fs.existsSync(targetDir) && fs.statSync(targetDir).isDirectory()
    ? fs.readdirSync(targetDir).filter((n) => n.endsWith(".txt") && !/^README/i.test(n) && fs.statSync(path.join(targetDir, n)).isFile()).sort()
    : [];
  if (files.length === 0) {
    console.log(`No sample .txt files found in ${targetDir}. Place D01.txt..H20.txt in local-samples/ (gitignored) with optional annotations.json.`);
    return strict ? 1 : 0;
  }
  const annPath = path.join(targetDir, "annotations.json");
  const annotations = fs.existsSync(annPath) ? (JSON.parse(fs.readFileSync(annPath, "utf8")) as Record<string, SampleAnnotation>) : {};
  const samples = files.map((n) => ({ id: path.basename(n, ".txt"), text: fs.readFileSync(path.join(targetDir, n), "utf8") }));
  const pack = resolveCliPack(args, POE2_1_0_1_RULE_PACK);
  const report = verifySampleBatch(samples, annotations, pack);
  console.log(formatBatchReport(report));
  return report.mismatchCount > 0 || report.unsafeLowOnIncompleteCount > 0 ? 1 : 0;
}

if (import.meta.main) process.exit(runCli());
