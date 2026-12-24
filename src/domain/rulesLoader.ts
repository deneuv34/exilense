import rawDemoPack from "../../rules/poe2-0.1-demo.en.json";
import { MOD_IDS, type ModId, type RulePack, type RulePattern, type ValueDomain } from "./types";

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

export function parseRulePack(raw: unknown): RulePack {
  if (!isRecord(raw)) {
    throw new Error("Rule pack must be a JSON object.");
  }

  const schemaVersion = assertNumber(raw.schemaVersion, "schemaVersion");
  if (schemaVersion !== 1) {
    throw new Error(`Unsupported rule pack schemaVersion: ${schemaVersion}.`);
  }

  const ruleVersion = assertString(raw.ruleVersion, "ruleVersion");
  const patch = assertString(raw.patch, "patch");
  const locale = assertString(raw.locale, "locale");
  const sourceNote = assertString(raw.sourceNote, "sourceNote");

  if (raw.status !== "unverified_demo" && raw.status !== "verified") {
    throw new Error('Rule pack field "status" must be "unverified_demo" or "verified".');
  }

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

  if (!Array.isArray(raw.patterns) || raw.patterns.length === 0) {
    throw new Error('Rule pack field "patterns" must be a non-empty array.');
  }
  const patterns: RulePattern[] = raw.patterns.map((entry, idx) => {
    if (!isRecord(entry)) {
      throw new Error(`Rule pack field "patterns[${idx}]" must be an object.`);
    }
    const id = assertModId(entry.id, `patterns[${idx}].id`);
    const label = assertString(entry.label, `patterns[${idx}].label`);
    const regex = assertString(entry.regex, `patterns[${idx}].regex`);
    assertValidRegex(regex, `patterns[${idx}].regex`);
    if (entry.signMode !== "negative_magnitude" && entry.signMode !== "positive") {
      throw new Error(`Rule pack field "patterns[${idx}].signMode" is invalid.`);
    }
    return { id, label, regex, signMode: entry.signMode };
  });

  if (!isRecord(raw.valueDomains)) {
    throw new Error('Rule pack field "valueDomains" must be an object.');
  }
  const valueDomains = {} as Record<ModId, ValueDomain>;
  for (const modId of MOD_IDS) {
    const domain = raw.valueDomains[modId];
    if (!isRecord(domain)) {
      throw new Error(`Rule pack missing valueDomain for "${modId}".`);
    }
    const min = assertNumber(domain.min, `valueDomains.${modId}.min`);
    const max = assertNumber(domain.max, `valueDomains.${modId}.max`);
    if (min > max) {
      throw new Error(`Rule pack valueDomain "${modId}" has min > max.`);
    }
    valueDomains[modId] = { min, max };
  }

  if (!isRecord(raw.thresholds)) {
    throw new Error('Rule pack field "thresholds" must be an object.');
  }
  const thresholds = {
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

  return {
    schemaVersion,
    ruleVersion,
    patch,
    locale,
    status: raw.status,
    sourceNote,
    supportedRarities,
    supportedTiers,
    metadataPatterns,
    patterns,
    valueDomains,
    thresholds,
    weights: {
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
    }
  };
}

export const DEMO_RULE_PACK: RulePack = parseRulePack(rawDemoPack);
