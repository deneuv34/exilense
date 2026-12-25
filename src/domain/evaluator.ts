import { computeDefenceGaps } from "./profile";
import { DEMO_RULE_PACK } from "./rulesLoader";
import { simulateW1 } from "./simulator";
import {
  CONTRIBUTION_LABELS,
  MOD_LABELS,
  type AnalysisInput,
  type AnalysisResult,
  type ContributionId,
  type CoverageInfo,
  type IssueCode,
  type LineIssueRef,
  type ModId,
  type OverlayDurationSec,
  type OverlaySummary,
  type ReasonItem,
  type RulePack,
  type ScoreVerdict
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

export function evaluate(input: AnalysisInput, pack: RulePack = DEMO_RULE_PACK): AnalysisResult {
  const issueSet = new Set<IssueCode>(input.issues);
  const lineRefs = input.lineRefs ?? [];

  if (!input.profile.modelSupported) {
    issueSet.add("MODEL_UNSUPPORTED");
  }

  if (input.ruleVersion !== pack.ruleVersion) {
    issueSet.add("PATCH_MISMATCH");
  }

  if (input.mods.length === 0) {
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

  const w1Value = uniqueMods.get("W1");
  const w1Simulation = w1Value !== undefined ? simulateW1(input.profile.res, w1Value) : null;

  const contributions: Partial<Record<ContributionId, number>> = {};

  for (const [id, value] of uniqueMods.entries()) {
    switch (id) {
      case "W1": {
        if (w1Simulation?.meetsHighThreshold) {
          contributions.W1 = pack.weights.W1.high;
        } else if (w1Simulation?.hasPositiveIncrease) {
          contributions.W1 = pack.weights.W1.low;
        } else {
          contributions.W1 = pack.weights.W1.none;
        }
        break;
      }
      case "W2": {
        const effectiveChaos = Math.min(input.profile.res.chaos.total, input.profile.res.chaos.cap);
        contributions.W2 =
          effectiveChaos < pack.thresholds.w2ChaosEffectiveLow
            ? pack.weights.W2.high
            : pack.weights.W2.low;
        break;
      }
      case "W3": {
        contributions.W3 =
          value >= pack.thresholds.w3RecoveryHigh ? pack.weights.W3.high : pack.weights.W3.low;
        break;
      }
      case "W4": {
        contributions.W4 =
          value >= pack.thresholds.w4SpeedHigh ? pack.weights.W4.high : pack.weights.W4.low;
        break;
      }
      case "W5": {
        contributions.W5 =
          value >= pack.thresholds.w5DamageHigh ? pack.weights.W5.high : pack.weights.W5.low;
        break;
      }
      case "W6": {
        contributions.W6 = input.profile.usesArmour
          ? pack.weights.W6.dependent
          : pack.weights.W6.independent;
        break;
      }
      case "W7": {
        contributions.W7 = input.profile.needsCooldown
          ? pack.weights.W7.dependent
          : pack.weights.W7.independent;
        break;
      }
      case "W8": {
        contributions.W8 = input.profile.usesElementalDamage
          ? pack.weights.W8.dependent
          : pack.weights.W8.independent;
        break;
      }
    }
  }

  if (
    uniqueMods.has("W1") &&
    (contributions.W1 ?? 0) > 0 &&
    uniqueMods.has("W5")
  ) {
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
  const rawScore = Object.values(contributions).reduce((sum, pts) => sum + (pts ?? 0), 0);

  let verdict: Exclude<AnalysisResult["verdict"], never>;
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

  const contributionEntries = (Object.entries(contributions) as Array<[ContributionId, number]>).sort(
    ([idA, ptsA], [idB, ptsB]) => {
      if (ptsB !== ptsA) {
        return ptsB - ptsA;
      }
      return idA.localeCompare(idB);
    }
  );

  for (const [id, points] of contributionEntries) {
    reasons.push({
      kind: "contribution",
      code: id,
      points,
      text: `${id}: ${CONTRIBUTION_LABELS[id]} (+${points})`
    });
  }

  const recognizedUnique = input.recognizedUniqueModCount ?? uniqueMods.size;
  const totalCandidates = input.totalCandidateLines ?? uniqueMods.size;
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
