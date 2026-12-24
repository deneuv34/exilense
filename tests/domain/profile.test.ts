import { describe, expect, it } from "vitest";
import { computeDefenceGaps, validateProfileInput } from "../../src/domain/profile";
import type { ProfileInput } from "../../src/domain/types";

function makeValidInput(overrides: Partial<ProfileInput> = {}): ProfileInput {
  return {
    name: "Duelist Bleed",
    life: 3200,
    energyShield: null,
    armour: 8500,
    res: {
      fire: { total: 95, cap: 75 },
      cold: { total: 62, cap: 75 },
      lightning: { total: 75, cap: 75 },
      chaos: { total: -10, cap: 75 }
    },
    usesArmour: true,
    needsCooldown: false,
    usesElementalDamage: false,
    modelSupported: true,
    avoid: [],
    ...overrides
  };
}

describe("profile validation and defence gap analyzer (QA-06, QA-08)", () => {
  it("distinguishes empty (null) from valid zero for optional ES and Armour", () => {
    const emptyResult = validateProfileInput(
      makeValidInput({ energyShield: "", armour: null }),
      []
    );
    expect(emptyResult.valid).toBe(true);
    expect(emptyResult.value?.energyShield).toBeNull();
    expect(emptyResult.value?.armour).toBeNull();

    const zeroResult = validateProfileInput(
      makeValidInput({ energyShield: "0", armour: 0 }),
      []
    );
    expect(zeroResult.valid).toBe(true);
    expect(zeroResult.value?.energyShield).toBe(0);
    expect(zeroResult.value?.armour).toBe(0);
  });

  it("rejects blank name, duplicate name case-insensitively, NaN, and out-of-range stats", () => {
    const invalid = validateProfileInput(
      makeValidInput({
        name: "   ",
        life: 0,
        energyShield: -5,
        armour: Number.NaN,
        res: {
          fire: { total: -201, cap: 91 },
          cold: { total: 501, cap: 0 },
          lightning: { total: "", cap: "75.5" },
          chaos: { total: 10, cap: 75 }
        }
      }),
      []
    );

    expect(invalid.valid).toBe(false);
    expect(invalid.errors.name).toBeDefined();
    expect(invalid.errors.life).toBeDefined();
    expect(invalid.errors.energyShield).toBeDefined();
    expect(invalid.errors.armour).toBeDefined();
    expect(invalid.errors["res.fire.total"]).toBeDefined();
    expect(invalid.errors["res.fire.cap"]).toBeDefined();
    expect(invalid.errors["res.cold.total"]).toBeDefined();
    expect(invalid.errors["res.cold.cap"]).toBeDefined();
    expect(invalid.errors["res.lightning.total"]).toBeDefined();
    expect(invalid.errors["res.lightning.cap"]).toBeDefined();

    const dup = validateProfileInput(
      makeValidInput({ name: "duelist bleed" }),
      [{ id: "p1", name: "Duelist Bleed" }]
    );
    expect(dup.valid).toBe(false);
    expect(dup.errors.name).toBeDefined();

    const editingSame = validateProfileInput(
      makeValidInput({ name: "duelist bleed" }),
      [{ id: "p1", name: "Duelist Bleed" }],
      "p1"
    );
    expect(editingSame.valid).toBe(true);
  });

  it("computes defence gaps with negative values preserved and sorted by deficit descending (QA-08)", () => {
    const gaps = computeDefenceGaps({
      fire: { total: 95, cap: 75 },
      cold: { total: 62, cap: 75 },
      lightning: { total: 75, cap: 75 },
      chaos: { total: -10, cap: 75 }
    });

    expect(gaps.map((g) => g.key)).toEqual(["chaos", "cold", "fire", "lightning"]);
    expect(gaps[0]).toMatchObject({ total: -10, cap: 75, effective: -10, deficit: 85, overcap: 0 });
    expect(gaps[1]).toMatchObject({ total: 62, cap: 75, effective: 62, deficit: 13, overcap: 0 });
    expect(gaps[2]).toMatchObject({ total: 95, cap: 75, effective: 75, deficit: 0, overcap: 20 });
    expect(gaps[3]).toMatchObject({ total: 75, cap: 75, effective: 75, deficit: 0, overcap: 0 });
  });

  it("breaks equal-deficit ties in Fire, Cold, Lightning, Chaos order", () => {
    const gaps = computeDefenceGaps({
      fire: { total: 65, cap: 75 },
      cold: { total: 65, cap: 75 },
      lightning: { total: 65, cap: 75 },
      chaos: { total: 65, cap: 75 }
    });
    expect(gaps.map((g) => g.key)).toEqual(["fire", "cold", "lightning", "chaos"]);
  });
});
