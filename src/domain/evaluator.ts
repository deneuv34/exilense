import { computeDefenceGaps } from "./profile";
import { DEMO_RULE_PACK } from "./rulesLoader";
import { simulateW1 } from "./simulator";
import {
  CONTRIBUTION_LABELS,
  ELEMENT_KEYS,
  MOD_LABELS,
  type AnalysisInput,
  type AnalysisResult,
  type ContributionDetail,
  type ContributionId,
  type CoverageInfo,
  type ElementKey,
  type IssueCode,
  type LineIssueRef,
  type ModId,
  type OverlayDurationSec,
  type OverlaySummary,
  type ReasonItem,
  type RulePack,
  type RulePattern,
  type ScoreVerdict,
  type W1Simulation
} from "./types";

const ISSUE_MESSAGES: Record<IssueCode, string> = {
  UNKNOWN_MOD: "Unrecognized modifier line requires manual review.",
  DUPLICATE_MOD: "Duplicate modifier family detected; double-counting prevented.",
  AMBIGUOUS_MOD: "Modifier line matched multiple patterns; manual review required.",
  OUT_OF_DOMAIN_VALUE: "Modifier value is outside the verified rule pack range.",
  NO_MODS: "No evaluable modifiers found.",
  UNIDENTIFIED: "Waystone is unidentified; identify it before evaluation.",
  TRUNCATED: "Copy appears truncated or incomplete.",
  PATCH_MISMATCH: "Rule pack does not match the selected game patch.",
  PATCH_UNVERIFIED: "Selected patch is not yet verified with real client copies (EX-02 pending).",
  MODEL_UNSUPPORTED: "Profile uses mechanics outside the standard resistance model."
};

export function classifyScore(
  rawScore: number,
  pack: RulePack = DEMO_RULE_PACK
): { score: number; verdict: ScoreVerdict } {
  const clamped = Math.min(pack.thresholds.maxScore, Math.max(0, rawScore));
  if (clamped >= pack.thresholds.highMinScore) {
    return { score: clamped, verdict: "HIGH" };
  }
  if (clamped >= pack.thresholds.cautionMinScore) {
    return { score: clamped, verdict: "CAUTION" };
  }
  return { score: clamped, verdict: "LOW" };
}

function collectLineNumbers(lineRefs: LineIssueRef[], code: IssueCode): number[] | undefined {
  const matching = lineRefs
    .filter((ref) => ref.code === code)
    .map((ref) => ref.lineNumber)
    .sort((a, b) => a - b);
  return matching.length > 0 ? matching : undefined;
}

function scoreMod(
  pattern: RulePattern,
  value: number,
  profile: AnalysisInput["profile"],
  w1Simulation: W1Simulation | null
): number {
  const { scoring } = pattern;
  switch (scoring.kind) {
    case "w1_max_res_sim": {
      if (w1Simulation?.meetsHighThreshold) {
        return scoring.high;
      }
      if (w1Simulation?.hasPositiveIncrease) {
        return scoring.low;
      }
      return scoring.none;
    }
    case "chaos_res_low": {
      const effectiveChaos = Math.min(profile.res.chaos.total, profile.res.chaos.cap);
      return effectiveChaos < scoring.threshold ? scoring.high : scoring.low;
    }
    case "elemental_res_gap": {
      const elements: readonly ElementKey[] =
        scoring.element === "any" ? ELEMENT_KEYS : [scoring.element];
      const hasGap = elements.some((el) => profile.res[el].total < profile.res[el].cap);
      return hasGap ? scoring.high : scoring.low;
    }
    case "elemental_overcap_gap": {
      const lacksOvercap = ELEMENT_KEYS.some(
        (el) => profile.res[el].total - profile.res[el].cap < scoring.minOvercap
      );
      return lacksOvercap ? scoring.high : scoring.low;
    }
    case "value_threshold":
      return value >= scoring.threshold ? scoring.high : scoring.low;
    case "profile_flag":
      return profile[scoring.flag] ? scoring.dependent : scoring.independent;
    case "fixed":
      return scoring.points;
  }
}

function resolveContributionLabel(id: string, patternById: Map<string, RulePattern>): string {
  const pattern = patternById.get(id);
  if (pattern) {
    return pattern.label;
  }
  if (id in CONTRIBUTION_LABELS) {
    return CONTRIBUTION_LABELS[id as ContributionId];
  }
  return id;
}

export function evaluate(input: AnalysisInput, pack: RulePack = DEMO_RULE_PACK): AnalysisResult {
  const issueSet = new Set<IssueCode>(input.issues);
  const lineRefs = input.lineRefs ?? [];
  const recognizedNeutralCount = input.recognizedNeutralCount ?? 0;

  if (!input.profile.modelSupported) {
    issueSet.add("MODEL_UNSUPPORTED");
  }

  if (input.ruleVersion !== pack.ruleVersion) {
    issueSet.add("PATCH_MISMATCH");
  }

  if (input.mods.length === 0 && recognizedNeutralCount === 0) {
    issueSet.add("NO_MODS");
  }

  const uniqueMods = new Map<string, number>();
  for (const mod of input.mods) {
    if (uniqueMods.has(mod.id)) {
      issueSet.add("DUPLICATE_MOD");
      continue;
    }
    uniqueMods.set(mod.id, mod.value);
  }

  const patternById = new Map<string, RulePattern>(
    pack.patterns.map((pattern) => [pattern.id, pattern])
  );

  const w1Value = uniqueMods.get("W1");
  const w1Simulation = w1Value !== undefined ? simulateW1(input.profile.res, w1Value) : null;

  const contributions: Partial<Record<string, number>> = {};

  for (const [id, value] of uniqueMods.entries()) {
    const pattern = patternById.get(id);
    if (!pattern) {
      issueSet.add("UNKNOWN_MOD");
      continue;
    }
    contributions[id] = scoreMod(pattern, value, input.profile, w1Simulation);
  }

  if (uniqueMods.has("W1") && (contributions.W1 ?? 0) > 0 && uniqueMods.has("W5")) {
    contributions.B1 = pack.weights.B1;
  }

  if (uniqueMods.has("W2") && uniqueMods.has("W3")) {
    contributions.B2 = pack.weights.B2;
  }

  const avoidSet = new Set<string>(input.profile.avoid);
  const matchedAvoid: ModId[] = Array.from(uniqueMods.keys())
    .filter((id): id is ModId => avoidSet.has(id))
    .sort();

  const sortedIssues = Array.from(issueSet).sort();
  const rawScore = Object.values(contributions).reduce<number>((sum, pts) => sum + (pts ?? 0), 0);

  let verdict: AnalysisResult["verdict"];
  let score: number | null;
  let reportedRawScore: number | null;

  if (sortedIssues.length > 0) {
    verdict = "REVIEW";
    score = null;
    reportedRawScore = null;
  } else {
    const classified = classifyScore(rawScore, pack);
    score = classified.score;
    reportedRawScore = rawScore;
    verdict = matchedAvoid.length > 0 ? "AVOID" : classified.verdict;
  }

  const reasons: ReasonItem[] = [];

  for (const code of sortedIssues) {
    const lineNumbers = collectLineNumbers(lineRefs, code);
    const suffix =
      lineNumbers && lineNumbers.length > 0
        ? ` (line${lineNumbers.length > 1 ? "s" : ""} ${lineNumbers.join(", ")})`
        : "";
    reasons.push({
      kind: "issue",
      code,
      points: null,
      text: `${ISSUE_MESSAGES[code]}${suffix}`,
      lineNumbers
    });
  }

  for (const modId of matchedAvoid) {
    reasons.push({
      kind: "avoid",
      code: `AVOID:${modId}`,
      points: contributions[modId] ?? 0,
      text: `Avoid preference matched: ${modId} (${MOD_LABELS[modId]}).`
    });
  }

  const contributionDetails: ContributionDetail[] = Object.entries(contributions)
    .filter((entry): entry is [string, number] => entry[1] !== undefined)
    .sort(([idA, ptsA], [idB, ptsB]) => (ptsB !== ptsA ? ptsB - ptsA : idA.localeCompare(idB)))
    .map(([id, points]) => ({
      id,
      label: resolveContributionLabel(id, patternById),
      points
    }));

  for (const { id, label, points } of contributionDetails) {
    reasons.push({
      kind: "contribution",
      code: id,
      points,
      text: `${id}: ${label} (+${points})`
    });
  }

  if (
    sortedIssues.length === 0 &&
    contributionDetails.length === 0 &&
    recognizedNeutralCount > 0
  ) {
    reasons.push({
      kind: "contribution",
      code: "NEUTRAL",
      points: 0,
      text: "Recognized neutral/content modifiers only (+0)"
    });
  }

  const recognizedUnique =
    input.recognizedUniqueModCount ?? uniqueMods.size + recognizedNeutralCount;
  const totalCandidates = input.totalCandidateLines ?? uniqueMods.size + recognizedNeutralCount;
  const coverage: CoverageInfo = {
    recognizedUnique,
    totalCandidates,
    label:
      totalCandidates === 0
        ? "No evaluable modifiers found."
        : `${recognizedUnique} of ${totalCandidates} modifier line${totalCandidates === 1 ? "" : "s"} recognized`
  };

  return {
    verdict,
    score,
    rawScore: reportedRawScore,
    contributions,
    contributionDetails,
    matchedAvoid,
    issues: sortedIssues,
    reasons,
    w1Simulation,
    defenceGaps: computeDefenceGaps(input.profile.res),
    coverage,
    lineRefs,
    ruleVersion: input.ruleVersion
  };
}

export interface OverlaySummaryMeta {
  requestId: string;
  profileName: string;
  tier: number | null;
  itemName: string | null;
  isDemo: boolean;
  isUnverifiedPack: boolean;
  durationSec: OverlayDurationSec;
}

export function mapSummary(result: AnalysisResult, meta: OverlaySummaryMeta): OverlaySummary {
  const topReasons = result.reasons.slice(0, 2).map((reason) => reason.text.slice(0, 240));
  const moreReasonsCount = Math.max(0, result.reasons.length - 2);

  return {
    requestId: meta.requestId,
    profileName: meta.profileName.slice(0, 48),
    tier: meta.tier,
    itemName: meta.itemName ? meta.itemName.slice(0, 120) : null,
    verdict: result.verdict,
    score: result.score,
    topReasons,
    moreReasonsCount,
    coverageLabel: result.coverage.label,
    isDemo: meta.isDemo,
    isUnverifiedPack: meta.isUnverifiedPack,
    durationSec: meta.durationSec
  };
}
