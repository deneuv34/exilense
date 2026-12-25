import rawDemoPack from "../../rules/poe2-0.1-demo.en.json";
import rawPoe2_1_0_1Pack from "../../rules/poe2-1.0.1.en.json";
import {
  ELEMENT_KEYS,
  MOD_IDS,
  type AppPatchOption,
  type ElementKey,
  type ModId,
  type ModSignMode,
  type RulePack,
  type RulePackStatus,
  type RulePattern,
  type RuleScoring,
  type RuleThresholds,
  type RuleWeights,
  type ValueDomain
} from "./types";

const PROFILE_FLAGS = ["usesArmour", "needsCooldown", "usesElementalDamage"] as const;
const RULE_PACK_STATUSES: readonly RulePackStatus[] = [
  "unverified_demo",
  "provisional",
  "verified"
];
const SIGN_MODES: readonly ModSignMode[] = ["negative_magnitude", "positive", "presence"];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function assertString(value: unknown, field: string): string {
  if (typeof value !== "string" || value.trim().length === 0) {
    throw new Error(`Rule pack field "${field}" must be a non-empty string.`);
  }
  return value;
}

function assertNumber(value: unknown, field: string): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    throw new Error(`Rule pack field "${field}" must be a finite number.`);
  }
  return value;
}

function assertModId(value: unknown, field: string): ModId {
  if (typeof value !== "string" || !(MOD_IDS as readonly string[]).includes(value)) {
    throw new Error(`Rule pack field "${field}" must be a valid mod ID (W1-W8).`);
  }
  return value as ModId;
}

function assertValidRegex(pattern: string, field: string): void {
  try {
    new RegExp(pattern);
  } catch (err) {
    const detail = err instanceof Error ? err.message : String(err);
    throw new Error(`Rule pack regex "${field}" is invalid: ${detail}`);
  }
}

function parseValueDomain(raw: unknown, field: string): ValueDomain {
  if (!isRecord(raw)) {
    throw new Error(`Rule pack field "${field}" must be an object.`);
  }
  const min = assertNumber(raw.min, `${field}.min`);
  const max = assertNumber(raw.max, `${field}.max`);
  if (min > max) {
    throw new Error(`Rule pack valueDomain "${field}" has min > max.`);
  }
  return { min, max };
}

function parseRuleScoring(raw: unknown, field: string): RuleScoring {
  if (!isRecord(raw)) {
    throw new Error(`Rule pack field "${field}" must be an object.`);
  }
  const kind = assertString(raw.kind, `${field}.kind`);
  switch (kind) {
    case "w1_max_res_sim":
      return {
        kind,
        high: assertNumber(raw.high, `${field}.high`),
        low: assertNumber(raw.low, `${field}.low`),
        none: assertNumber(raw.none, `${field}.none`)
      };
    case "chaos_res_low":
      return {
        kind,
        threshold: assertNumber(raw.threshold, `${field}.threshold`),
        high: assertNumber(raw.high, `${field}.high`),
        low: assertNumber(raw.low, `${field}.low`)
      };
    case "elemental_res_gap": {
      const element = assertString(raw.element, `${field}.element`);
      if (element !== "any" && !(ELEMENT_KEYS as readonly string[]).includes(element)) {
        throw new Error(`Rule pack field "${field}.element" is invalid: "${element}".`);
      }
      return {
        kind,
        element: element as ElementKey | "any",
        high: assertNumber(raw.high, `${field}.high`),
        low: assertNumber(raw.low, `${field}.low`)
      };
    }
    case "elemental_overcap_gap":
      return {
        kind,
        minOvercap: assertNumber(raw.minOvercap, `${field}.minOvercap`),
        high: assertNumber(raw.high, `${field}.high`),
        low: assertNumber(raw.low, `${field}.low`)
      };
    case "value_threshold":
      return {
        kind,
        threshold: assertNumber(raw.threshold, `${field}.threshold`),
        high: assertNumber(raw.high, `${field}.high`),
        low: assertNumber(raw.low, `${field}.low`)
      };
    case "profile_flag": {
      const flag = assertString(raw.flag, `${field}.flag`);
      if (!(PROFILE_FLAGS as readonly string[]).includes(flag)) {
        throw new Error(`Rule pack field "${field}.flag" is invalid: "${flag}".`);
      }
      return {
        kind,
        flag: flag as (typeof PROFILE_FLAGS)[number],
        dependent: assertNumber(raw.dependent, `${field}.dependent`),
        independent: assertNumber(raw.independent, `${field}.independent`)
      };
    }
    case "fixed":
      return {
        kind,
        points: assertNumber(raw.points, `${field}.points`)
      };
    default:
      throw new Error(`Rule pack field "${field}.kind" is unsupported: "${kind}".`);
  }
}

function synthesizeV1Scoring(
  id: ModId,
  thresholds: RuleThresholds,
  weights: RuleWeights
): RuleScoring {
  switch (id) {
    case "W1":
      return {
        kind: "w1_max_res_sim",
        high: weights.W1.high,
        low: weights.W1.low,
        none: weights.W1.none
      };
    case "W2":
      return {
        kind: "chaos_res_low",
        threshold: thresholds.w2ChaosEffectiveLow,
        high: weights.W2.high,
        low: weights.W2.low
      };
    case "W3":
      return {
        kind: "value_threshold",
        threshold: thresholds.w3RecoveryHigh,
        high: weights.W3.high,
        low: weights.W3.low
      };
    case "W4":
      return {
        kind: "value_threshold",
        threshold: thresholds.w4SpeedHigh,
        high: weights.W4.high,
        low: weights.W4.low
      };
    case "W5":
      return {
        kind: "value_threshold",
        threshold: thresholds.w5DamageHigh,
        high: weights.W5.high,
        low: weights.W5.low
      };
    case "W6":
      return {
        kind: "profile_flag",
        flag: "usesArmour",
        dependent: weights.W6.dependent,
        independent: weights.W6.independent
      };
    case "W7":
      return {
        kind: "profile_flag",
        flag: "needsCooldown",
        dependent: weights.W7.dependent,
        independent: weights.W7.independent
      };
    case "W8":
      return {
        kind: "profile_flag",
        flag: "usesElementalDamage",
        dependent: weights.W8.dependent,
        independent: weights.W8.independent
      };
  }
}

export function parseRulePack(raw: unknown): RulePack {
  if (!isRecord(raw)) {
    throw new Error("Rule pack must be a JSON object.");
  }

  const schemaVersion = assertNumber(raw.schemaVersion, "schemaVersion");
  if (schemaVersion !== 1 && schemaVersion !== 2) {
    throw new Error(`Unsupported rule pack schemaVersion: ${schemaVersion}.`);
  }

  const ruleVersion = assertString(raw.ruleVersion, "ruleVersion");
  const patch = assertString(raw.patch, "patch");
  const locale = assertString(raw.locale, "locale");
  const sourceNote = assertString(raw.sourceNote, "sourceNote");

  if (
    typeof raw.status !== "string" ||
    !(RULE_PACK_STATUSES as readonly string[]).includes(raw.status)
  ) {
    throw new Error(
      'Rule pack field "status" must be "unverified_demo", "provisional", or "verified".'
    );
  }
  const status = raw.status as RulePackStatus;

  if (!Array.isArray(raw.supportedRarities) || raw.supportedRarities.length === 0) {
    throw new Error('Rule pack field "supportedRarities" must be a non-empty string array.');
  }
  const supportedRarities = raw.supportedRarities.map((item, idx) =>
    assertString(item, `supportedRarities[${idx}]`)
  );

  if (!Array.isArray(raw.supportedTiers) || raw.supportedTiers.length === 0) {
    throw new Error('Rule pack field "supportedTiers" must be a non-empty number array.');
  }
  const supportedTiers = raw.supportedTiers.map((item, idx) => {
    const num = assertNumber(item, `supportedTiers[${idx}]`);
    if (!Number.isInteger(num) || num < 1) {
      throw new Error(`Rule pack field "supportedTiers[${idx}]" must be a positive integer.`);
    }
    return num;
  });

  if (!Array.isArray(raw.metadataPatterns)) {
    throw new Error('Rule pack field "metadataPatterns" must be an array.');
  }
  const metadataPatterns = raw.metadataPatterns.map((item, idx) => {
    const regex = assertString(item, `metadataPatterns[${idx}]`);
    assertValidRegex(regex, `metadataPatterns[${idx}]`);
    return regex;
  });

  let neutralPatterns: string[] = [];
  if (schemaVersion === 2 || raw.neutralPatterns !== undefined) {
    if (!Array.isArray(raw.neutralPatterns)) {
      throw new Error('Rule pack field "neutralPatterns" must be an array.');
    }
    neutralPatterns = raw.neutralPatterns.map((item, idx) => {
      const regex = assertString(item, `neutralPatterns[${idx}]`);
      assertValidRegex(regex, `neutralPatterns[${idx}]`);
      return regex;
    });
  }

  if (!isRecord(raw.thresholds)) {
    throw new Error('Rule pack field "thresholds" must be an object.');
  }
  const thresholds: RuleThresholds = {
    w1DeltaPctHigh: assertNumber(raw.thresholds.w1DeltaPctHigh, "thresholds.w1DeltaPctHigh"),
    w2ChaosEffectiveLow: assertNumber(
      raw.thresholds.w2ChaosEffectiveLow,
      "thresholds.w2ChaosEffectiveLow"
    ),
    w3RecoveryHigh: assertNumber(raw.thresholds.w3RecoveryHigh, "thresholds.w3RecoveryHigh"),
    w4SpeedHigh: assertNumber(raw.thresholds.w4SpeedHigh, "thresholds.w4SpeedHigh"),
    w5DamageHigh: assertNumber(raw.thresholds.w5DamageHigh, "thresholds.w5DamageHigh"),
    cautionMinScore: assertNumber(raw.thresholds.cautionMinScore, "thresholds.cautionMinScore"),
    highMinScore: assertNumber(raw.thresholds.highMinScore, "thresholds.highMinScore"),
    maxScore: assertNumber(raw.thresholds.maxScore, "thresholds.maxScore")
  };

  if (!isRecord(raw.weights)) {
    throw new Error('Rule pack field "weights" must be an object.');
  }
  const requireObj = (val: unknown, name: string): Record<string, unknown> => {
    if (!isRecord(val)) {
      throw new Error(`Rule pack field "weights.${name}" must be an object.`);
    }
    return val;
  };
  const w1 = requireObj(raw.weights.W1, "W1");
  const w2 = requireObj(raw.weights.W2, "W2");
  const w3 = requireObj(raw.weights.W3, "W3");
  const w4 = requireObj(raw.weights.W4, "W4");
  const w5 = requireObj(raw.weights.W5, "W5");
  const w6 = requireObj(raw.weights.W6, "W6");
  const w7 = requireObj(raw.weights.W7, "W7");
  const w8 = requireObj(raw.weights.W8, "W8");

  const weights: RuleWeights = {
    W1: {
      high: assertNumber(w1.high, "weights.W1.high"),
      low: assertNumber(w1.low, "weights.W1.low"),
      none: assertNumber(w1.none, "weights.W1.none")
    },
    W2: {
      high: assertNumber(w2.high, "weights.W2.high"),
      low: assertNumber(w2.low, "weights.W2.low")
    },
    W3: {
      high: assertNumber(w3.high, "weights.W3.high"),
      low: assertNumber(w3.low, "weights.W3.low")
    },
    W4: {
      high: assertNumber(w4.high, "weights.W4.high"),
      low: assertNumber(w4.low, "weights.W4.low")
    },
    W5: {
      high: assertNumber(w5.high, "weights.W5.high"),
      low: assertNumber(w5.low, "weights.W5.low")
    },
    W6: {
      dependent: assertNumber(w6.dependent, "weights.W6.dependent"),
      independent: assertNumber(w6.independent, "weights.W6.independent")
    },
    W7: {
      dependent: assertNumber(w7.dependent, "weights.W7.dependent"),
      independent: assertNumber(w7.independent, "weights.W7.independent")
    },
    W8: {
      dependent: assertNumber(w8.dependent, "weights.W8.dependent"),
      independent: assertNumber(w8.independent, "weights.W8.independent")
    },
    B1: assertNumber(raw.weights.B1, "weights.B1"),
    B2: assertNumber(raw.weights.B2, "weights.B2")
  };

  const valueDomains: Record<string, ValueDomain> = {};
  if (schemaVersion === 1) {
    if (!isRecord(raw.valueDomains)) {
      throw new Error('Rule pack field "valueDomains" must be an object.');
    }
    for (const modId of MOD_IDS) {
      valueDomains[modId] = parseValueDomain(raw.valueDomains[modId], `valueDomains.${modId}`);
    }
  } else if (raw.valueDomains !== undefined) {
    if (!isRecord(raw.valueDomains)) {
      throw new Error('Rule pack field "valueDomains" must be an object.');
    }
    for (const [id, rawDomain] of Object.entries(raw.valueDomains)) {
      valueDomains[id] = parseValueDomain(rawDomain, `valueDomains.${id}`);
    }
  }

  if (!Array.isArray(raw.patterns) || raw.patterns.length === 0) {
    throw new Error('Rule pack field "patterns" must be a non-empty array.');
  }
  const seenPatternIds = new Set<string>();
  const patterns: RulePattern[] = raw.patterns.map((entry, idx) => {
    if (!isRecord(entry)) {
      throw new Error(`Rule pack field "patterns[${idx}]" must be an object.`);
    }
    const id =
      schemaVersion === 1
        ? assertModId(entry.id, `patterns[${idx}].id`)
        : assertString(entry.id, `patterns[${idx}].id`);
    if (seenPatternIds.has(id)) {
      throw new Error(`Rule pack contains duplicate pattern ID "${id}".`);
    }
    seenPatternIds.add(id);

    const label = assertString(entry.label, `patterns[${idx}].label`);
    const regex = assertString(entry.regex, `patterns[${idx}].regex`);
    assertValidRegex(regex, `patterns[${idx}].regex`);

    if (schemaVersion === 1) {
      if (entry.signMode !== "negative_magnitude" && entry.signMode !== "positive") {
        throw new Error(`Rule pack field "patterns[${idx}].signMode" is invalid.`);
      }
      const modId = id as ModId;
      return {
        id: modId,
        label,
        regex,
        signMode: entry.signMode,
        valueDomain: valueDomains[modId],
        scoring: synthesizeV1Scoring(modId, thresholds, weights)
      };
    }

    if (
      typeof entry.signMode !== "string" ||
      !(SIGN_MODES as readonly string[]).includes(entry.signMode)
    ) {
      throw new Error(`Rule pack field "patterns[${idx}].signMode" is invalid.`);
    }
    const signMode = entry.signMode as ModSignMode;
    const scoring = parseRuleScoring(entry.scoring, `patterns[${idx}].scoring`);

    let valueDomain: ValueDomain | undefined;
    if (entry.valueDomain !== undefined) {
      valueDomain = parseValueDomain(entry.valueDomain, `patterns[${idx}].valueDomain`);
      valueDomains[id] = valueDomain;
    } else if (valueDomains[id] !== undefined) {
      valueDomain = valueDomains[id];
    }

    if (signMode !== "presence" && !valueDomain) {
      throw new Error(
        `Rule pack pattern "${id}" requires a valueDomain when signMode is "${signMode}".`
      );
    }

    return { id, label, regex, signMode, valueDomain, scoring };
  });

  return {
    schemaVersion,
    ruleVersion,
    patch,
    locale,
    status,
    sourceNote,
    supportedRarities,
    supportedTiers,
    metadataPatterns,
    neutralPatterns,
    patterns,
    valueDomains,
    thresholds,
    weights
  };
}

export const DEMO_RULE_PACK: RulePack = parseRulePack(rawDemoPack);
export const POE2_1_0_1_RULE_PACK: RulePack = parseRulePack(rawPoe2_1_0_1Pack);

export const DEFAULT_PATCH_ID = POE2_1_0_1_RULE_PACK.patch;

export const RULE_PACKS_BY_PATCH: Readonly<Record<string, RulePack>> = {
  [POE2_1_0_1_RULE_PACK.patch]: POE2_1_0_1_RULE_PACK,
  [DEMO_RULE_PACK.patch]: DEMO_RULE_PACK
};

export function getRulePackForPatch(patchId: string): RulePack | null {
  return Object.prototype.hasOwnProperty.call(RULE_PACKS_BY_PATCH, patchId)
    ? RULE_PACKS_BY_PATCH[patchId]!
    : null;
}

export const PATCH_OPTIONS: AppPatchOption[] = [
  {
    id: POE2_1_0_1_RULE_PACK.patch,
    label: "PoE 2 1.0.1 EN (Beta)",
    packStatus: POE2_1_0_1_RULE_PACK.status,
    ruleVersion: POE2_1_0_1_RULE_PACK.ruleVersion,
    description:
      "Scores real Path of Exile 2 1.0.1 EN Waystones from client stat strings while EX-02 holdout validation is pending. Unknown modifier lines still route to REVIEW."
  },
  {
    id: DEMO_RULE_PACK.patch,
    label: "0.1-demo (Synthetic Spec Preview)",
    packStatus: DEMO_RULE_PACK.status,
    ruleVersion: DEMO_RULE_PACK.ruleVersion,
    description: "Synthetic rules matching spec sections 07-09. Not verified on live PoE 2 copies."
  },
  {
    id: "poe2-next-unverified",
    label: "PoE 2 Next Patch (Unverified)",
    packStatus: "unverified_demo",
    ruleVersion: "unverified",
    description:
      "F13 fallback for unverified future game patches. All Waystone analysis is routed to REVIEW without a score."
  }
];
