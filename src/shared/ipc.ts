import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { DEFAULT_PATCH_ID } from "../domain/rulesLoader";
import type {
  DisplayMode,
  OverlayCorner,
  OverlayDurationSec,
  OverlaySummary,
  Profile
} from "../domain/types";

export interface AppSettings {
  activeProfileId: string | null;
  gamePatch: string;
  displayMode: DisplayMode;
  shortcut: string;
  corner: OverlayCorner;
  durationSec: OverlayDurationSec;
  onboardingDismissed: boolean;
}

export interface DbStatus {
  mode: "persistent" | "ephemeral";
  schemaVersion: number;
  reason: string | null;
}

export interface BackupEntry {
  filename: string;
  schemaVersion: number | null;
  createdAt: string;
  sizeBytes: number;
}

export interface HotkeyStatus {
  enabled: boolean;
  consentVersion: string | null;
  shortcut: string;
  isBusy: boolean;
  lastError: string | null;
}

export interface HotkeyPayloadEvent {
  requestId: string;
  text: string;
}

export interface HotkeyErrorEvent {
  requestId: string;
  code: string;
  message: string;
}

export interface SaveProfilePayload {
  id?: string;
  name: string;
  life: number;
  energyShield: number | null;
  armour: number | null;
  res: Profile["res"];
  usesArmour: boolean;
  needsCooldown: boolean;
  usesElementalDamage: boolean;
  modelSupported: boolean;
  avoid: Profile["avoid"];
}

export interface GameDataStatus {
  schemaVersion: number;
  gameVersion: string | null;
  sourceCommit: string | null;
  sourceRepo: string | null;
  lastSyncedAt: string | null;
  snapshotCount: number;
  changelogCount: number;
  activeItemClasses: number;
  activeMods: number;
  activeWaystoneMods: number;
  activeBaseItems: number;
  activeUniques: number;
  activeSkillGems: number;
  activeBuffs: number;
  statTranslationCount: number;
  historyEventCount: number;
}

export interface GameDataSummaryResponse {
  available: boolean;
  dbPath: string | null;
  error: string | null;
  status: GameDataStatus | null;
}

export interface ModStatRange {
  statId: string;
  min: number;
  max: number;
  templatePlain: string | null;
}

export interface WaystoneModRecord {
  id: string;
  name: string;
  generationType: string;
  requiredLevel: number;
  groups: string[];
  stats: ModStatRange[];
  firstSeenVersion: string;
  lastSeenVersion: string;
}

export interface CatalogItemRecord {
  entityType: string;
  id: string;
  name: string;
  category: string;
  summary: string;
  firstSeenVersion: string;
  lastSeenVersion: string;
  isActive: boolean;
}

export interface SnapshotRecord {
  id: number;
  gameVersion: string;
  sourceCommit: string;
  syncedAt: string;
  summary: Record<string, unknown>;
}

export interface HistoryEventRecord {
  id: number;
  snapshotId: number;
  gameVersion: string;
  entityType: string;
  entityId: string;
  entityName: string;
  changeType: string;
  oldHash: string | null;
  newHash: string | null;
  diff: Record<string, unknown>;
  recordedAt: string;
}

export interface PatchChangelogSummary {
  patchVersion: string;
  title: string;
  releasedAt: string | null;
  source: string;
  sourceUrl: string;
  contentHash: string;
  fetchedAt: string;
  itemCount: number;
  revisionCount: number;
}

export interface PatchChangelogItemRecord {
  id: number;
  patchVersion: string;
  section: string;
  entryText: string;
  linkedEntityType: string | null;
  linkedEntityId: string | null;
}

export interface PatchRevisionRecord {
  id: number;
  patchVersion: string;
  contentHash: string;
  bodyMarkdown: string;
  recordedAt: string;
}

export interface PatchChangelogDetail {
  summary: PatchChangelogSummary;
  bodyMarkdown: string;
  items: PatchChangelogItemRecord[];
  revisions: PatchRevisionRecord[];
}

export const CONSENT_VERSION = "2026-12-24.v1";

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

interface MockState {
  profiles: Profile[];
  settings: AppSettings;
  hotkey: HotkeyStatus;
  gameDataAvailable: boolean;
  overlayListeners: Set<(summary: OverlaySummary) => void>;
  overlayCornerListeners: Set<(corner: OverlayCorner) => void>;
  overlayClearListeners: Set<() => void>;
}

const MOCK_GAMEDATA_STATUS: GameDataStatus = {
  schemaVersion: 1,
  gameVersion: "1.0.1.2.2",
  sourceCommit: "a81cb43314612d1f577f0ad08f413cc8a6f92f64",
  sourceRepo: "repoe-fork/poe2",
  lastSyncedAt: "2026-12-25T15:58:25Z",
  snapshotCount: 3,
  changelogCount: 2,
  activeItemClasses: 124,
  activeMods: 16058,
  activeWaystoneMods: 108,
  activeBaseItems: 5536,
  activeUniques: 510,
  activeSkillGems: 1494,
  activeBuffs: 3677,
  statTranslationCount: 2660,
  historyEventCount: 3
};

const MOCK_WAYSTONE_MODS: WaystoneModRecord[] = [
  {
    id: "MapMonsterExtraChaos",
    name: "of Chaos",
    generationType: "prefix",
    requiredLevel: 65,
    groups: ["MapMonsterAddedDamage"],
    stats: [
      {
        statId: "map_monsters_damage_to_add_as_chaos_%",
        min: 25,
        max: 35,
        templatePlain: "Monsters gain #% of Damage as Extra Chaos Damage"
      }
    ],
    firstSeenVersion: "1.0.0",
    lastSeenVersion: "1.0.1.2.2"
  },
  {
    id: "MapMonsterElementalAilment",
    name: "of Overpowering",
    generationType: "suffix",
    requiredLevel: 71,
    groups: ["MapMonsterElementalAilment"],
    stats: [
      {
        statId: "map_monsters_elemental_ailment_chance_+%",
        min: 70,
        max: 100,
        templatePlain: "Monsters have #% increased Elemental Ailment Application"
      }
    ],
    firstSeenVersion: "1.0.0",
    lastSeenVersion: "1.0.1.2.2"
  },
  {
    id: "MapPlayerLessRecovery",
    name: "Smothering",
    generationType: "prefix",
    requiredLevel: 75,
    groups: ["MapPlayerLessRecovery"],
    stats: [
      {
        statId: "map_player_life_and_es_recovery_rate_+%",
        min: -40,
        max: -40,
        templatePlain: "Players have #% less Recovery Rate of Life and Energy Shield"
      }
    ],
    firstSeenVersion: "1.0.1.1.2",
    lastSeenVersion: "1.0.1.2.2"
  }
];

const MOCK_CATALOG: CatalogItemRecord[] = [
  {
    entityType: "unique",
    id: "UniqueAstramentis",
    name: "Astramentis",
    category: "Amulet",
    summary: "Unique",
    firstSeenVersion: "1.0.0",
    lastSeenVersion: "1.0.1.2.2",
    isActive: true
  },
  {
    entityType: "base_item",
    id: "Metadata/Items/Maps/WaystoneT15",
    name: "Waystone (Tier 15)",
    category: "Waystone",
    summary: "item (drop lvl 79, released)",
    firstSeenVersion: "1.0.0",
    lastSeenVersion: "1.0.1.2.2",
    isActive: true
  },
  {
    entityType: "skill_gem",
    id: "Metadata/Items/Gem/SkillGemShadowIllusion",
    name: "Shadow Illusion",
    category: "Active",
    summary: "Intelligence (lvl 14, released)",
    firstSeenVersion: "1.0.0",
    lastSeenVersion: "1.0.1.2.2",
    isActive: true
  },
  {
    entityType: "mod",
    id: "MapMonsterExtraChaos",
    name: "of Chaos",
    category: "area",
    summary: "prefix (req lvl 65)",
    firstSeenVersion: "1.0.0",
    lastSeenVersion: "1.0.1.2.2",
    isActive: true
  },
  {
    entityType: "buff",
    id: "vampiric_gargoyle_gaze",
    name: "Compulsive Glare",
    category: "Debuff",
    summary: "You are slower and deal reduced damage.",
    firstSeenVersion: "1.0.1.1.2",
    lastSeenVersion: "1.0.1.2.2",
    isActive: true
  },
  {
    entityType: "item_class",
    id: "Waystone",
    name: "Waystones",
    category: "Endgame",
    summary: "Waystone",
    firstSeenVersion: "1.0.0",
    lastSeenVersion: "1.0.1.2.2",
    isActive: true
  }
];

const MOCK_SNAPSHOTS: SnapshotRecord[] = [
  {
    id: 3,
    gameVersion: "1.0.1.2.2",
    sourceCommit: "a81cb43314612d1f577f0ad08f413cc8a6f92f64",
    syncedAt: "2026-12-25T15:58:25Z",
    summary: {
      isInitialBaseline: false,
      changes: { added: 0, modified: 1, removed: 0 }
    }
  },
  {
    id: 2,
    gameVersion: "1.0.1.1.2",
    sourceCommit: "7b4e1190c82e1234567890abcdef1234567890ab",
    syncedAt: "2026-12-24T12:00:00Z",
    summary: {
      isInitialBaseline: false,
      changes: { added: 1, modified: 0, removed: 1 }
    }
  },
  {
    id: 1,
    gameVersion: "1.0.0",
    sourceCommit: "11223344556677889900aabbccddeeff00112233",
    syncedAt: "2026-12-10T08:00:00Z",
    summary: {
      isInitialBaseline: true,
      changes: { added: 0, modified: 0, removed: 0 }
    }
  }
];

const MOCK_HISTORY: HistoryEventRecord[] = [
  {
    id: 3,
    snapshotId: 3,
    gameVersion: "1.0.1.2.2",
    entityType: "skill_gem",
    entityId: "Metadata/Items/Gem/SkillGemShadowIllusion",
    entityName: "Shadow Illusion",
    changeType: "modified",
    oldHash: "8fb3c9d6a957bcbcedbc427846d6a231",
    newHash: "61460d4d4095aa83252d48ab2fdd5f46",
    diff: {
      grants_skills: {
        before: ["ShadowIllusionPlayer", "ExplodeShadowIllusionSprintingPlayer"],
        after: ["ShadowIllusionPlayer", "ExplodeShadowIllusionPlayer"]
      }
    },
    recordedAt: "2026-12-25T15:58:25Z"
  },
  {
    id: 2,
    snapshotId: 2,
    gameVersion: "1.0.1.1.2",
    entityType: "buff",
    entityId: "vampiric_gargoyle_gaze",
    entityName: "Compulsive Glare",
    changeType: "added",
    oldHash: null,
    newHash: "bef76d1414f6b0efc36ce09536c0f82d",
    diff: {
      before: null,
      after: {
        category: "Debuff",
        description_plain: "You are slower and deal reduced damage."
      }
    },
    recordedAt: "2026-12-24T12:00:00Z"
  },
  {
    id: 1,
    snapshotId: 2,
    gameVersion: "1.0.1.1.2",
    entityType: "mod",
    entityId: "MapLegacyBurningGround",
    entityName: "of Conflagration",
    changeType: "removed",
    oldHash: "deadbeef1234567890abcdef12345678",
    newHash: null,
    diff: {
      before: {
        generation_type: "suffix",
        required_level: 68
      },
      after: null
    },
    recordedAt: "2026-12-24T12:00:00Z"
  }
];

const MOCK_CHANGELOG_DETAILS: Record<string, PatchChangelogDetail> = {
  "1.0.1": {
    summary: {
      patchVersion: "1.0.1",
      title: "Path of Exile 2 Patch 1.0.1",
      releasedAt: "December 23, 2026",
      source: "poe2wiki",
      sourceUrl: "https://pathofexile2.com/community/post/24252",
      contentHash: "696892617a398aaa2f66b5c418c10a08511757e9318c262e4141b941de7f0e99",
      fetchedAt: "2026-12-25T15:58:28Z",
      itemCount: 2,
      revisionCount: 1
    },
    bodyMarkdown:
      "## Endgame & Waystones\n- Adjusted Waystone (Tier 15) modifier weighting.\n## Unique Items\n- Updated Astramentis attribute roll display.",
    items: [
      {
        id: 1,
        patchVersion: "1.0.1",
        section: "Endgame & Waystones",
        entryText: "Adjusted Waystone (Tier 15) modifier weighting.",
        linkedEntityType: "base_item",
        linkedEntityId: "Metadata/Items/Maps/WaystoneT15"
      },
      {
        id: 2,
        patchVersion: "1.0.1",
        section: "Unique Items",
        entryText: "Updated Astramentis attribute roll display.",
        linkedEntityType: "unique",
        linkedEntityId: "UniqueAstramentis"
      }
    ],
    revisions: [
      {
        id: 1,
        patchVersion: "1.0.1",
        contentHash: "696892617a398aaa2f66b5c418c10a08511757e9318c262e4141b941de7f0e99",
        bodyMarkdown:
          "## Endgame & Waystones\n- Adjusted Waystone (Tier 15) modifier weighting.\n## Unique Items\n- Updated Astramentis attribute roll display.",
        recordedAt: "2026-12-25T15:58:28Z"
      }
    ]
  },
  "1.0.0c": {
    summary: {
      patchVersion: "1.0.0c",
      title: "Path of Exile 2 Patch 1.0.0c",
      releasedAt: "December 16, 2026",
      source: "poe2wiki",
      sourceUrl: "https://pathofexile2.com/community/post/12865",
      contentHash: "4a7fe8fcfb1a8d31c5ad2f48592464ac40dc81638dd2d1b4af40fec2a54c3bbc",
      fetchedAt: "2026-12-25T15:58:28Z",
      itemCount: 1,
      revisionCount: 2
    },
    bodyMarkdown: "## Skills\n- Fixed Shadow Illusion detonation timing.",
    items: [
      {
        id: 3,
        patchVersion: "1.0.0c",
        section: "Skills",
        entryText: "Fixed Shadow Illusion detonation timing.",
        linkedEntityType: "skill_gem",
        linkedEntityId: "Metadata/Items/Gem/SkillGemShadowIllusion"
      }
    ],
    revisions: [
      {
        id: 2,
        patchVersion: "1.0.0c",
        contentHash: "1111111111111111111111111111111111111111111111111111111111111111",
        bodyMarkdown: "## Skills\n- Fixed Shadow Illusion crash.",
        recordedAt: "2026-12-16T18:00:00Z"
      },
      {
        id: 3,
        patchVersion: "1.0.0c",
        contentHash: "4a7fe8fcfb1a8d31c5ad2f48592464ac40dc81638dd2d1b4af40fec2a54c3bbc",
        bodyMarkdown: "## Skills\n- Fixed Shadow Illusion detonation timing.",
        recordedAt: "2026-12-25T15:58:28Z"
      }
    ]
  }
};

const DEFAULT_SETTINGS: AppSettings = {
  activeProfileId: null,
  gamePatch: DEFAULT_PATCH_ID,
  displayMode: "overlay",
  shortcut: "Alt+D",
  corner: "top-right",
  durationSec: 8,
  onboardingDismissed: false
};

const mockState: MockState = {
  profiles: [],
  settings: { ...DEFAULT_SETTINGS },
  hotkey: {
    enabled: false,
    consentVersion: null,
    shortcut: DEFAULT_SETTINGS.shortcut,
    isBusy: false,
    lastError: null
  },
  gameDataAvailable: true,
  overlayListeners: new Set(),
  overlayCornerListeners: new Set(),
  overlayClearListeners: new Set()
};

function makeId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `p-${Date.now()}-${Math.floor(Math.random() * 100000)}`;
}

export function resetMockIpcState(): void {
  mockState.profiles = [];
  mockState.settings = { ...DEFAULT_SETTINGS };
  mockState.hotkey = {
    enabled: false,
    consentVersion: null,
    shortcut: DEFAULT_SETTINGS.shortcut,
    isBusy: false,
    lastError: null
  };
  mockState.gameDataAvailable = true;
  mockState.overlayListeners.clear();
  mockState.overlayCornerListeners.clear();
  mockState.overlayClearListeners.clear();
}

export function setMockGameDataAvailable(available: boolean): void {
  mockState.gameDataAvailable = available;
}

export async function listProfiles(): Promise<Profile[]> {
  if (isTauriRuntime()) {
    return invoke<Profile[]>("list_profiles");
  }
  return mockState.profiles.map((p) => structuredClone(p));
}

export async function saveProfile(payload: SaveProfilePayload): Promise<Profile> {
  if (isTauriRuntime()) {
    return invoke<Profile>("save_profile", { payload });
  }
  const now = new Date().toISOString();
  const normalizedName = payload.name.trim().toLowerCase();
  const conflict = mockState.profiles.find(
    (p) => p.id !== payload.id && p.name.trim().toLowerCase() === normalizedName
  );
  if (conflict) {
    throw new Error("DUPLICATE_PROFILE_NAME");
  }

  if (payload.id) {
    const idx = mockState.profiles.findIndex((p) => p.id === payload.id);
    if (idx >= 0) {
      const existing = mockState.profiles[idx]!;
      const updated: Profile = {
        ...payload,
        id: existing.id,
        name: payload.name.trim(),
        revision: existing.revision + 1,
        updatedAt: now
      };
      mockState.profiles[idx] = updated;
      return structuredClone(updated);
    }
  }

  const created: Profile = {
    ...payload,
    id: payload.id ?? makeId(),
    name: payload.name.trim(),
    revision: 1,
    updatedAt: now
  };
  mockState.profiles.push(created);
  return structuredClone(created);
}

export async function deleteProfile(id: string): Promise<void> {
  if (isTauriRuntime()) {
    await invoke("delete_profile", { id });
    return;
  }
  mockState.profiles = mockState.profiles.filter((p) => p.id !== id);
  if (mockState.settings.activeProfileId === id) {
    mockState.settings.activeProfileId = null;
  }
}

export async function setActiveProfile(id: string | null): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("set_active_profile", { id });
  }
  mockState.settings.activeProfileId = id;
  return { ...mockState.settings };
}

export async function getSettings(): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("get_settings");
  }
  return { ...mockState.settings };
}

export async function updateSettings(patch: Partial<AppSettings>): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("update_settings", { patch });
  }
  mockState.settings = { ...mockState.settings, ...patch };
  return { ...mockState.settings };
}

export async function getDbStatus(): Promise<DbStatus> {
  if (isTauriRuntime()) {
    return invoke<DbStatus>("get_db_status");
  }
  return {
    mode: "ephemeral",
    schemaVersion: 1,
    reason: "Browser preview mode (run via Tauri desktop app for SQLite persistence)."
  };
}

export async function listBackups(): Promise<BackupEntry[]> {
  if (isTauriRuntime()) {
    return invoke<BackupEntry[]>("list_backups");
  }
  return [];
}

export async function restoreBackup(filename: string): Promise<DbStatus> {
  if (isTauriRuntime()) {
    return invoke<DbStatus>("restore_backup", { filename });
  }
  throw new Error("Backups are only available in the desktop app.");
}

export async function factoryReset(): Promise<void> {
  if (isTauriRuntime()) {
    await invoke("factory_reset");
    return;
  }
  resetMockIpcState();
}

export async function getHotkeyStatus(): Promise<HotkeyStatus> {
  if (isTauriRuntime()) {
    return invoke<HotkeyStatus>("get_hotkey_status");
  }
  return { ...mockState.hotkey };
}

export async function enableHotkeySession(
  shortcut: string,
  consentVersion: string
): Promise<HotkeyStatus> {
  if (isTauriRuntime()) {
    return invoke<HotkeyStatus>("enable_hotkey_session", { shortcut, consentVersion });
  }
  mockState.hotkey = {
    enabled: false,
    consentVersion: null,
    shortcut,
    isBusy: false,
    lastError: "Global OS hotkey requires the Tauri desktop app. Use Paste mode in browser preview."
  };
  return { ...mockState.hotkey };
}

export async function disableHotkeySession(): Promise<HotkeyStatus> {
  if (isTauriRuntime()) {
    return invoke<HotkeyStatus>("disable_hotkey_session");
  }
  mockState.hotkey = {
    ...mockState.hotkey,
    enabled: false,
    consentVersion: null,
    isBusy: false,
    lastError: null
  };
  return { ...mockState.hotkey };
}

export async function updateHotkeyShortcut(shortcut: string): Promise<HotkeyStatus> {
  if (isTauriRuntime()) {
    return invoke<HotkeyStatus>("update_hotkey_shortcut", { shortcut });
  }
  mockState.hotkey = { ...mockState.hotkey, shortcut, lastError: null };
  mockState.settings.shortcut = shortcut;
  return { ...mockState.hotkey };
}

export async function completeHotkeyRequest(requestId: string): Promise<void> {
  if (isTauriRuntime()) {
    await invoke("complete_hotkey_request", { requestId });
  }
}

export async function showOverlaySummary(
  summary: OverlaySummary,
  corner: OverlayCorner
): Promise<void> {
  if (isTauriRuntime()) {
    await invoke("show_overlay_summary", { summary, corner });
    return;
  }
  for (const fn of mockState.overlayCornerListeners) {
    fn(corner);
  }
  for (const fn of mockState.overlayListeners) {
    fn(summary);
  }
}

export async function hideOverlay(): Promise<void> {
  if (isTauriRuntime()) {
    await invoke("hide_overlay");
    return;
  }
  for (const fn of mockState.overlayClearListeners) {
    fn();
  }
}

export async function listenHotkeyPayload(
  handler: (event: HotkeyPayloadEvent) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<HotkeyPayloadEvent>("hotkey-payload", (evt) => handler(evt.payload));
  }
  return () => {};
}

export async function listenHotkeyError(
  handler: (event: HotkeyErrorEvent) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    const unlisteners = await Promise.all([
      listen<HotkeyErrorEvent>("hotkey-read-failed", (evt) => handler(evt.payload)),
      listen<HotkeyErrorEvent>("hotkey-oversize", (evt) => handler(evt.payload)),
      listen<HotkeyErrorEvent>("hotkey-rejected-busy", (evt) => handler(evt.payload))
    ]);
    return () => {
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }
  return () => {};
}

export async function listenOverlaySummary(
  handler: (summary: OverlaySummary) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<OverlaySummary>("overlay-summary", (evt) => handler(evt.payload));
  }
  mockState.overlayListeners.add(handler);
  return () => {
    mockState.overlayListeners.delete(handler);
  };
}

export async function listenOverlayCorner(
  handler: (corner: OverlayCorner) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<OverlayCorner>("overlay-corner", (evt) => handler(evt.payload));
  }
  mockState.overlayCornerListeners.add(handler);
  return () => {
    mockState.overlayCornerListeners.delete(handler);
  };
}

export async function listenOverlayClear(handler: () => void): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen("overlay-clear", () => handler());
  }
  mockState.overlayClearListeners.add(handler);
  return () => {
    mockState.overlayClearListeners.delete(handler);
  };
}

function buildMockGameDataSummary(): GameDataSummaryResponse {
  if (!mockState.gameDataAvailable) {
    return {
      available: false,
      dbPath: null,
      error:
        "No local gamedata.db found. Run `bun run gamedata:sync` to sync RePoE PoE 2 data and GGG changelogs.",
      status: null
    };
  }
  return {
    available: true,
    dbPath: "data/gamedata.db (browser preview)",
    error: null,
    status: { ...MOCK_GAMEDATA_STATUS }
  };
}

export async function getGameDataStatus(): Promise<GameDataSummaryResponse> {
  if (isTauriRuntime()) {
    return invoke<GameDataSummaryResponse>("get_gamedata_status");
  }
  return buildMockGameDataSummary();
}

export async function reloadGameData(): Promise<GameDataSummaryResponse> {
  if (isTauriRuntime()) {
    return invoke<GameDataSummaryResponse>("reload_gamedata");
  }
  return buildMockGameDataSummary();
}

export async function listGameDataWaystoneMods(options?: {
  search?: string;
  limit?: number;
}): Promise<WaystoneModRecord[]> {
  if (isTauriRuntime()) {
    return invoke<WaystoneModRecord[]>("list_gamedata_waystone_mods", {
      search: options?.search ?? null,
      limit: options?.limit ?? null
    });
  }
  if (!mockState.gameDataAvailable) {
    return [];
  }
  const needle = options?.search?.trim().toLowerCase() ?? "";
  const limit = Math.max(1, Math.min(200, options?.limit ?? 200));
  return MOCK_WAYSTONE_MODS.filter((mod) => {
    if (!needle) {
      return true;
    }
    return (
      mod.id.toLowerCase().includes(needle) ||
      mod.name.toLowerCase().includes(needle) ||
      mod.generationType.toLowerCase().includes(needle) ||
      mod.stats.some(
        (s) =>
          s.statId.toLowerCase().includes(needle) ||
          (s.templatePlain?.toLowerCase().includes(needle) ?? false)
      )
    );
  })
    .slice(0, limit)
    .map((m) => structuredClone(m));
}

export async function searchGameDataCatalog(options?: {
  entityType?: string;
  query?: string;
  limit?: number;
}): Promise<CatalogItemRecord[]> {
  if (isTauriRuntime()) {
    return invoke<CatalogItemRecord[]>("search_gamedata_catalog", {
      entityType: options?.entityType ?? null,
      query: options?.query ?? null,
      limit: options?.limit ?? null
    });
  }
  if (!mockState.gameDataAvailable) {
    return [];
  }
  const typeFilter = options?.entityType?.trim().toLowerCase() ?? "";
  const needle = options?.query?.trim().toLowerCase() ?? "";
  const limit = Math.max(1, Math.min(200, options?.limit ?? 50));
  return MOCK_CATALOG.filter((item) => {
    if (typeFilter && item.entityType !== typeFilter) {
      return false;
    }
    if (!needle) {
      return true;
    }
    return (
      item.name.toLowerCase().includes(needle) ||
      item.id.toLowerCase().includes(needle) ||
      item.category.toLowerCase().includes(needle) ||
      item.summary.toLowerCase().includes(needle)
    );
  })
    .slice(0, limit)
    .map((item) => structuredClone(item));
}

export async function listGameDataSnapshots(): Promise<SnapshotRecord[]> {
  if (isTauriRuntime()) {
    return invoke<SnapshotRecord[]>("list_gamedata_snapshots");
  }
  if (!mockState.gameDataAvailable) {
    return [];
  }
  return MOCK_SNAPSHOTS.map((s) => structuredClone(s));
}

export async function listGameDataHistory(options?: {
  gameVersion?: string;
  entityType?: string;
  changeType?: string;
  limit?: number;
}): Promise<HistoryEventRecord[]> {
  if (isTauriRuntime()) {
    return invoke<HistoryEventRecord[]>("list_gamedata_history", {
      gameVersion: options?.gameVersion ?? null,
      entityType: options?.entityType ?? null,
      changeType: options?.changeType ?? null,
      limit: options?.limit ?? null
    });
  }
  if (!mockState.gameDataAvailable) {
    return [];
  }
  const versionFilter = options?.gameVersion?.trim() ?? "";
  const typeFilter = options?.entityType?.trim().toLowerCase() ?? "";
  const changeFilter = options?.changeType?.trim().toLowerCase() ?? "";
  const limit = Math.max(1, Math.min(200, options?.limit ?? 100));
  return MOCK_HISTORY.filter((evt) => {
    if (versionFilter && evt.gameVersion !== versionFilter) {
      return false;
    }
    if (typeFilter && evt.entityType !== typeFilter) {
      return false;
    }
    if (changeFilter && evt.changeType !== changeFilter) {
      return false;
    }
    return true;
  })
    .slice(0, limit)
    .map((evt) => structuredClone(evt));
}

export async function listPatchChangelogs(): Promise<PatchChangelogSummary[]> {
  if (isTauriRuntime()) {
    return invoke<PatchChangelogSummary[]>("list_patch_changelogs");
  }
  if (!mockState.gameDataAvailable) {
    return [];
  }
  return Object.values(MOCK_CHANGELOG_DETAILS).map((detail) => structuredClone(detail.summary));
}

export async function getPatchChangelog(
  patchVersion: string
): Promise<PatchChangelogDetail | null> {
  if (isTauriRuntime()) {
    return invoke<PatchChangelogDetail | null>("get_patch_changelog", { patchVersion });
  }
  if (!mockState.gameDataAvailable) {
    return null;
  }
  const found = MOCK_CHANGELOG_DETAILS[patchVersion];
  return found ? structuredClone(found) : null;
}
