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

export const CONSENT_VERSION = "2026-12-24.v1";

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

interface MockState {
  profiles: Profile[];
  settings: AppSettings;
  hotkey: HotkeyStatus;
  overlayListeners: Set<(summary: OverlaySummary) => void>;
  overlayCornerListeners: Set<(corner: OverlayCorner) => void>;
  overlayClearListeners: Set<() => void>;
}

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
  mockState.overlayListeners.clear();
  mockState.overlayCornerListeners.clear();
  mockState.overlayClearListeners.clear();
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
