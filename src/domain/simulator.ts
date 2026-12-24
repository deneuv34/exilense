import { ELEMENT_KEYS, type ElementHitSimulation, type ElementKey, type Profile, type W1Simulation } from "./types";

const BASE_HIT_DAMAGE = 1000;

const ELEMENT_LABELS: Record<ElementKey, string> = {
  fire: "Fire",
  cold: "Cold",
  lightning: "Lightning"
};

interface RationalDelta {
  num: number;
  den: number;
}

function compareRational(a: RationalDelta, b: RationalDelta): number {
  if (a.den === 0 && b.den === 0) {
    return 0;
  }
  if (a.den === 0) {
    return 1;
  }
  if (b.den === 0) {
    return -1;
  }
  return a.num * b.den - b.num * a.den;
}

export function simulateW1(res: Profile["res"], penaltyMagnitude: number): W1Simulation {
  const m = Math.max(0, penaltyMagnitude);
  const perElement = {} as Record<ElementKey, ElementHitSimulation>;

  let worstElement: ElementKey = "fire";
  let worstRatio: RationalDelta = { num: 0, den: 1 };
  let hasPositiveIncrease = false;
  let meetsHighThreshold = false;

  for (const element of ELEMENT_KEYS) {
    const stat = res[element];
    const r0 = Math.min(stat.total, stat.cap);
    const newCap = stat.cap - m;
    const r1 = Math.min(stat.total, newCap);

    const before = (BASE_HIT_DAMAGE * (100 - r0)) / 100;
    const after = (BASE_HIT_DAMAGE * (100 - r1)) / 100;
    const num = r0 - r1;
    const den = 100 - r0;

    const isPositive = num > 0;
    const isAtLeast25Pct = den > 0 ? 4 * num >= den : isPositive;
    const deltaPct = den > 0 ? (100 * num) / den : isPositive ? Number.POSITIVE_INFINITY : 0;

    if (isPositive) {
      hasPositiveIncrease = true;
    }
    if (isAtLeast25Pct) {
      meetsHighThreshold = true;
    }

    const ratio: RationalDelta = { num, den };
    if (compareRational(ratio, worstRatio) > 0) {
      worstRatio = ratio;
      worstElement = element;
    }

    perElement[element] = {
      element,
      label: ELEMENT_LABELS[element],
      total: stat.total,
      cap: stat.cap,
      newCap,
      r0,
      r1,
      before,
      after,
      deltaPct,
      isPositive,
      isAtLeast25Pct
    };
  }

  return {
    penaltyMagnitude: m,
    fire: perElement.fire,
    cold: perElement.cold,
    lightning: perElement.lightning,
    worstElement,
    maxDeltaPct: perElement[worstElement].deltaPct,
    hasPositiveIncrease,
    meetsHighThreshold
  };
}
