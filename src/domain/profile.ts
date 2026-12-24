import {
  MOD_IDS,
  RESISTANCE_KEYS,
  type DefenceRow,
  type ModId,
  type Profile,
  type ProfileDraftValidation,
  type ProfileInput,
  type ResistanceKey
} from "./types";

const MAX_STAT_VALUE = 10_000_000;
const MIN_RES_TOTAL = -200;
const MAX_RES_TOTAL = 500;
const MIN_RES_CAP = 1;
const MAX_RES_CAP = 90;
const MAX_NAME_LEN = 48;

const RESISTANCE_LABELS: Record<ResistanceKey, string> = {
  fire: "Fire",
  cold: "Cold",
  lightning: "Lightning",
  chaos: "Chaos"
};

function parseStrictInteger(raw: number | string | null | undefined): number | null {
  if (raw === null || raw === undefined) {
    return null;
  }
  if (typeof raw === "number") {
    if (!Number.isFinite(raw) || !Number.isInteger(raw)) {
      return null;
    }
    return raw;
  }
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return null;
  }
  if (!/^-?\d+$/.test(trimmed)) {
    return null;
  }
  const parsed = Number(trimmed);
  if (!Number.isSafeInteger(parsed)) {
    return null;
  }
  return parsed;
}

function isEmptyRaw(raw: number | string | null | undefined): boolean {
  if (raw === null || raw === undefined) {
    return true;
  }
  if (typeof raw === "string") {
    return raw.trim().length === 0;
  }
  return false;
}

export function validateProfileInput(
  input: ProfileInput,
  existingNames: Array<{ id: string; name: string }>,
  editingId?: string
): ProfileDraftValidation {
  const errors: Record<string, string> = {};

  const trimmedName = typeof input.name === "string" ? input.name.trim() : "";
  if (trimmedName.length < 1 || trimmedName.length > MAX_NAME_LEN) {
    errors.name = `Profile name must be 1-${MAX_NAME_LEN} characters.`;
  } else {
    const normalized = trimmedName.toLowerCase();
    const conflict = existingNames.some(
      (entry) => entry.id !== editingId && entry.name.trim().toLowerCase() === normalized
    );
    if (conflict) {
      errors.name = "A profile with this name already exists (case-insensitive).";
    }
  }

  let life: number | null = null;
  if (isEmptyRaw(input.life)) {
    errors.life = "Life is required.";
  } else {
    const parsedLife = parseStrictInteger(input.life);
    if (parsedLife === null || parsedLife < 1 || parsedLife > MAX_STAT_VALUE) {
      errors.life = `Life must be a whole number between 1 and ${MAX_STAT_VALUE.toLocaleString("en-US")}.`;
    } else {
      life = parsedLife;
    }
  }

  let energyShield: number | null = null;
  if (!isEmptyRaw(input.energyShield)) {
    const parsedEs = parseStrictInteger(input.energyShield);
    if (parsedEs === null || parsedEs < 0 || parsedEs > MAX_STAT_VALUE) {
      errors.energyShield = `Energy Shield must be empty or a whole number between 0 and ${MAX_STAT_VALUE.toLocaleString("en-US")}.`;
    } else {
      energyShield = parsedEs;
    }
  }

  let armour: number | null = null;
  if (!isEmptyRaw(input.armour)) {
    const parsedArmour = parseStrictInteger(input.armour);
    if (parsedArmour === null || parsedArmour < 0 || parsedArmour > MAX_STAT_VALUE) {
      errors.armour = `Armour must be empty or a whole number between 0 and ${MAX_STAT_VALUE.toLocaleString("en-US")}.`;
    } else {
      armour = parsedArmour;
    }
  }

  const parsedRes = {} as Record<ResistanceKey, { total: number; cap: number }>;
  for (const key of RESISTANCE_KEYS) {
    const resInput = input.res[key];
    const totalField = `res.${key}.total`;
    const capField = `res.${key}.cap`;

    if (isEmptyRaw(resInput?.total)) {
      errors[totalField] = `${RESISTANCE_LABELS[key]} total resistance is required.`;
    } else {
      const parsedTotal = parseStrictInteger(resInput.total);
      if (parsedTotal === null || parsedTotal < MIN_RES_TOTAL || parsedTotal > MAX_RES_TOTAL) {
        errors[totalField] = `${RESISTANCE_LABELS[key]} total must be an integer between ${MIN_RES_TOTAL} and ${MAX_RES_TOTAL}.`;
      } else {
        parsedRes[key] = {
          total: parsedTotal,
          cap: parsedRes[key]?.cap ?? 0
        };
      }
    }

    if (isEmptyRaw(resInput?.cap)) {
      errors[capField] = `${RESISTANCE_LABELS[key]} resistance cap is required.`;
    } else {
      const parsedCap = parseStrictInteger(resInput.cap);
      if (parsedCap === null || parsedCap < MIN_RES_CAP || parsedCap > MAX_RES_CAP) {
        errors[capField] = `${RESISTANCE_LABELS[key]} cap must be an integer between ${MIN_RES_CAP} and ${MAX_RES_CAP}.`;
      } else {
        parsedRes[key] = {
          total: parsedRes[key]?.total ?? 0,
          cap: parsedCap
        };
      }
    }
  }

  if (typeof input.usesArmour !== "boolean") {
    errors.usesArmour = "Select whether this build relies on Armour.";
  }
  if (typeof input.needsCooldown !== "boolean") {
    errors.needsCooldown = "Select whether this build depends on Cooldown Recovery.";
  }
  if (typeof input.usesElementalDamage !== "boolean") {
    errors.usesElementalDamage = "Select whether Elemental Damage matters for this build.";
  }
  if (typeof input.modelSupported !== "boolean") {
    errors.modelSupported = "Confirm whether this build uses standard resistance mechanics.";
  }

  const avoidSet = new Set<ModId>();
  if (Array.isArray(input.avoid)) {
    for (const rawId of input.avoid) {
      if ((MOD_IDS as readonly string[]).includes(rawId)) {
        avoidSet.add(rawId as ModId);
      } else {
        errors.avoid = `Unknown modifier ID in avoid list: ${String(rawId)}.`;
      }
    }
  }

  if (Object.keys(errors).length > 0 || life === null) {
    return { valid: false, errors, value: null };
  }

  return {
    valid: true,
    errors: {},
    value: {
      name: trimmedName,
      life,
      energyShield,
      armour,
      res: parsedRes,
      usesArmour: input.usesArmour as boolean,
      needsCooldown: input.needsCooldown as boolean,
      usesElementalDamage: input.usesElementalDamage as boolean,
      modelSupported: input.modelSupported as boolean,
      avoid: Array.from(avoidSet).sort()
    }
  };
}

export function computeDefenceGaps(res: Profile["res"]): DefenceRow[] {
  const rows: DefenceRow[] = RESISTANCE_KEYS.map((key) => {
    const stat = res[key];
    const effective = Math.min(stat.total, stat.cap);
    const deficit = Math.max(0, stat.cap - stat.total);
    const overcap = Math.max(0, stat.total - stat.cap);
    return {
      key,
      label: RESISTANCE_LABELS[key],
      total: stat.total,
      cap: stat.cap,
      effective,
      deficit,
      overcap
    };
  });

  const orderIndex = (key: ResistanceKey): number => RESISTANCE_KEYS.indexOf(key);
  rows.sort((a, b) => {
    if (b.deficit !== a.deficit) {
      return b.deficit - a.deficit;
    }
    return orderIndex(a.key) - orderIndex(b.key);
  });

  return rows;
}
