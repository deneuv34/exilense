import type { Profile } from "./types";

export const DUELIST_DEMO_PROFILE: Profile = {
  id: "demo-duelist",
  revision: 1,
  name: "Duelist Bleed (Demo)",
  life: 3200,
  energyShield: 0,
  armour: 8500,
  res: {
    fire: { total: 75, cap: 75 },
    cold: { total: 70, cap: 75 },
    lightning: { total: 60, cap: 75 },
    chaos: { total: 10, cap: 75 }
  },
  usesArmour: true,
  needsCooldown: false,
  usesElementalDamage: false,
  modelSupported: true,
  avoid: [],
  updatedAt: "2026-12-24T00:00:00.000Z"
};

export interface DemoSample {
  id: string;
  label: string;
  expectedBadge: string;
  text: string;
}

export const DEMO_SAMPLES: DemoSample[] = [
  {
    id: "high",
    label: "HIGH (60)",
    expectedBadge: "HIGH",
    text: [
      "Item Class: Waystones",
      "Rarity: Rare",
      "Blood Conduit",
      "Waystone (Tier 15)",
      "--------",
      "Waystone Tier: 15",
      "Waystone Drop Chance: +120% (augmented)",
      "Item Rarity: +45% (augmented)",
      "--------",
      "Monsters deal 20% of Damage as Extra Chaos",
      "Players have 36% less Recovery Rate of Life and Energy Shield"
    ].join("\n")
  },
  {
    id: "caution",
    label: "CAUTION (30)",
    expectedBadge: "CAUTION",
    text: [
      "Item Class: Waystones",
      "Rarity: Magic",
      "Hollow Waystone",
      "--------",
      "Waystone Tier: 14",
      "Revives Available: 2",
      "--------",
      "-8% maximum Player Resistances"
    ].join("\n")
  },
  {
    id: "review",
    label: "REVIEW (Unknown Mod)",
    expectedBadge: "REVIEW",
    text: [
      "Item Class: Waystones",
      "Rarity: Rare",
      "Shattered Passage",
      "--------",
      "Waystone Tier: 15",
      "--------",
      "Monsters deal 20% of Damage as Extra Chaos",
      "Players have 36% less Recovery Rate of Life and Energy Shield",
      "22% increased Monster Damage",
      "Area has patches of Shocked Ground"
    ].join("\n")
  },
  {
    id: "low",
    label: "LOW (0)",
    expectedBadge: "LOW",
    text: [
      "Item Class: Waystones",
      "Rarity: Magic",
      "Warded Waystone",
      "--------",
      "Waystone Tier: 10",
      "--------",
      "+35% Monster Elemental Resistances"
    ].join("\n")
  },
  {
    id: "avoid",
    label: "AVOID Trigger",
    expectedBadge: "W8 Sample",
    text: [
      "Item Class: Waystones",
      "Rarity: Magic",
      "Elemental Guard Waystone",
      "--------",
      "Waystone Tier: 12",
      "--------",
      "+35% Monster Elemental Resistances",
      "Players have 25% less Cooldown Recovery Rate"
    ].join("\n")
  },
  {
    id: "error",
    label: "ERROR (Non-Waystone)",
    expectedBadge: "ERROR",
    text: [
      "Item Class: Helmets",
      "Rarity: Rare",
      "Iron Crest",
      "--------",
      "Armour: 240",
      "--------",
      "+40 to maximum Life"
    ].join("\n")
  }
];
