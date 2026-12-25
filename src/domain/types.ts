export const MOD_IDS = ["W1", "W2", "W3", "W4", "W5", "W6", "W7", "W8"] as const;
export type ModId = (typeof MOD_IDS)[number];

export const COMBO_IDS = ["B1", "B2"] as const;
export type ComboId = (typeof COMBO_IDS)[number];

export type ContributionId = ModId | ComboId;

export const ELEMENT_KEYS = ["fire", "cold", "lightning"] as const;
export type ElementKey = (typeof ELEMENT_KEYS)[number];

export const RESISTANCE_KEYS = ["fire", "cold", "lightning", "chaos"] as const;
export type ResistanceKey = (typeof RESISTANCE_KEYS)[number];

export type Verdict = "ERROR" | "REVIEW" | "AVOID" | "HIGH" | "CAUTION" | "LOW";

export type ScoreVerdict = "LOW" | "CAUTION" | "HIGH";

export type RejectionCode =
  | "EMPTY"
  | "OVERSIZE"
  | "INVALID_NUL"
  | "MULTIPLE_ITEMS"
  | "NOT_WAYSTONE"
  | "UNSUPPORTED_RARITY"
  | "UNSUPPORTED_TIER"
  | "UNSUPPORTED_LOCALE"
  | "UNSUPPORTED_FORMAT";

export type IssueCode =
  | "UNKNOWN_MOD"
  | "DUPLICATE_MOD"
  | "AMBIGUOUS_MOD"
  | "OUT_OF_DOMAIN_VALUE"
  | "NO_MODS"
  | "UNIDENTIFIED"
  | "TRUNCATED"
  | "PATCH_MISMATCH"
  | "PATCH_UNVERIFIED"
  | "MODEL_UNSUPPORTED";

export type RulePackStatus = "unverified_demo" | "provisional" | "verified";

export type ModSignMode = "negative_magnitude" | "positive" | "presence";

export type RuleScoring =
  | { kind: "w1_max_res_sim"; high: number; low: number; none: number }
  | { kind: "chaos_res_low"; threshold: number; high: number; low: number }
  | { kind: "elemental_res_gap"; element: ElementKey | "any"; high: number; low: number }
  | { kind: "elemental_overcap_gap"; minOvercap: number; high: number; low: number }
  | { kind: "value_threshold"; threshold: number; high: number; low: number }
  | {
      kind: "profile_flag";
      flag: "usesArmour" | "needsCooldown" | "usesElementalDamage";
      dependent: number;
      independent: number;
    }
  | { kind: "fixed"; points: number };

export interface ResistanceStat {
  total: number;
  cap: number;
}

export interface Profile {
  id: string;
  revision: number;
  name: string;
  life: number;
  energyShield: number | null;
  armour: number | null;
  res: Record<ResistanceKey, ResistanceStat>;
  usesArmour: boolean;
  needsCooldown: boolean;
  usesElementalDamage: boolean;
  modelSupported: boolean;
  avoid: ModId[];
  updatedAt?: string;
}

export interface ProfileResInput {
  total: number | string | null | undefined;
  cap: number | string | null | undefined;
}

export interface ProfileInput {
  name: string;
  life: number | string | null | undefined;
  energyShield: number | string | null | undefined;
  armour: number | string | null | undefined;
  res: Record<ResistanceKey, ProfileResInput>;
  usesArmour: boolean | null | undefined;
  needsCooldown: boolean | null | undefined;
  usesElementalDamage: boolean | null | undefined;
  modelSupported: boolean | null | undefined;
  avoid: string[];
}

export interface ProfileDraftValidation {
  valid: boolean;
  errors: Record<string, string>;
  value: Omit<Profile, "id" | "revision" | "updatedAt"> | null;
}

export interface DefenceRow {
  key: ResistanceKey;
  label: string;
  total: number;
  cap: number;
  effective: number;
  deficit: number;
  overcap: number;
}

export interface ModEntry {
  id: string;
  value: number;
  sourceLine?: number;
}

export interface LineIssueRef {
  lineNumber: number;
  code: "UNKNOWN_MOD" | "AMBIGUOUS_MOD" | "OUT_OF_DOMAIN_VALUE" | "DUPLICATE_MOD";
  modId?: string;
}

export interface ContributionDetail {
  id: string;
  label: string;
  points: number;
}

export interface ParseRejected {
  ok: false;
  code: RejectionCode;
  message: string;
  fixHint: string;
}

export interface ParseAccepted {
  ok: true;
  itemName: string | null;
  rarity: string;
  tier: number | null;
  mods: ModEntry[];
  issues: IssueCode[];
  lineRefs: LineIssueRef[];
  recognizedMetadataCount: number;
  recognizedNeutralCount: number;
  totalCandidateLines: number;
  recognizedUniqueModCount: number;
  ruleVersion: string;
  patch: string;
}

export type ParseResult = ParseRejected | ParseAccepted;

export interface ElementHitSimulation {
  element: ElementKey;
  label: string;
  total: number;
  cap: number;
  newCap: number;
  r0: number;
  r1: number;
  before: number;
  after: number;
  deltaPct: number;
  isPositive: boolean;
  isAtLeast25Pct: boolean;
}

export interface W1Simulation {
  penaltyMagnitude: number;
  fire: ElementHitSimulation;
  cold: ElementHitSimulation;
  lightning: ElementHitSimulation;
  worstElement: ElementKey;
  maxDeltaPct: number;
  hasPositiveIncrease: boolean;
  meetsHighThreshold: boolean;
}

export interface AnalysisInput {
  profile: Omit<Profile, "updatedAt">;
  mods: ModEntry[];
  issues: IssueCode[];
  ruleVersion: string;
  lineRefs?: LineIssueRef[];
  totalCandidateLines?: number;
  recognizedUniqueModCount?: number;
  recognizedNeutralCount?: number;
}

export type ReasonKind = "issue" | "avoid" | "contribution";

export interface ReasonItem {
  kind: ReasonKind;
  code: string;
  points: number | null;
  text: string;
  lineNumbers?: number[];
}

export interface CoverageInfo {
  recognizedUnique: number;
  totalCandidates: number;
  label: string;
}

export interface AnalysisResult {
  verdict: Exclude<Verdict, "ERROR">;
  score: number | null;
  rawScore: number | null;
  contributions: Partial<Record<string, number>>;
  contributionDetails: ContributionDetail[];
  matchedAvoid: ModId[];
  issues: IssueCode[];
  reasons: ReasonItem[];
  w1Simulation: W1Simulation | null;
  defenceGaps: DefenceRow[];
  coverage: CoverageInfo;
  lineRefs: LineIssueRef[];
  ruleVersion: string;
}

export type OverlayCorner = "top-right" | "top-left" | "bottom-right" | "bottom-left";
export type OverlayDurationSec = 4 | 8 | 15;
export type DisplayMode = "overlay" | "window";

export interface OverlaySummary {
  requestId: string;
  profileName: string;
  tier: number | null;
  itemName: string | null;
  verdict: Verdict;
  score: number | null;
  topReasons: string[];
  moreReasonsCount: number;
  coverageLabel: string;
  isDemo: boolean;
  isUnverifiedPack: boolean;
  durationSec: OverlayDurationSec;
}

export interface RulePattern {
  id: string;
  label: string;
  regex: string;
  signMode: ModSignMode;
  valueDomain?: ValueDomain;
  scoring: RuleScoring;
}

export interface ValueDomain {
  min: number;
  max: number;
}

export interface RuleThresholds {
  w1DeltaPctHigh: number;
  w2ChaosEffectiveLow: number;
  w3RecoveryHigh: number;
  w4SpeedHigh: number;
  w5DamageHigh: number;
  cautionMinScore: number;
  highMinScore: number;
  maxScore: number;
}

export interface RuleWeights {
  W1: { high: number; low: number; none: number };
  W2: { high: number; low: number };
  W3: { high: number; low: number };
  W4: { high: number; low: number };
  W5: { high: number; low: number };
  W6: { dependent: number; independent: number };
  W7: { dependent: number; independent: number };
  W8: { dependent: number; independent: number };
  B1: number;
  B2: number;
}

export interface RulePack {
  schemaVersion: number;
  ruleVersion: string;
  patch: string;
  locale: string;
  status: RulePackStatus;
  sourceNote: string;
  supportedRarities: string[];
  supportedTiers: number[];
  metadataPatterns: string[];
  neutralPatterns: string[];
  patterns: RulePattern[];
  valueDomains: Record<string, ValueDomain>;
  thresholds: RuleThresholds;
  weights: RuleWeights;
}

export interface AppPatchOption {
  id: string;
  label: string;
  packStatus: RulePackStatus;
  ruleVersion: string;
  description: string;
}

export const MOD_LABELS: Record<ModId, string> = {
  W1: "Reduced maximum player resistances",
  W2: "Monsters deal extra Chaos damage",
  W3: "Less Life and ES recovery rate",
  W4: "Increased monster attack, cast, and movement speed",
  W5: "Increased monster damage",
  W6: "Monsters break Armour",
  W7: "Less cooldown recovery rate",
  W8: "Increased monster elemental resistances"
};

export const CONTRIBUTION_LABELS: Record<ContributionId, string> = {
  ...MOD_LABELS,
  B1: "Combo bonus: W1 + W5",
  B2: "Combo bonus: W2 + W3"
};
