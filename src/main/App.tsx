import { useCallback, useEffect, useRef, useState } from "react";
import { DUELIST_DEMO_PROFILE, type DemoSample } from "../domain/demoSamples";
import { evaluate, mapSummary } from "../domain/evaluator";
import { parseWaystoneText } from "../domain/parser";
import {
  DEFAULT_PATCH_ID,
  POE2_1_0_1_RULE_PACK,
  getRulePackForPatch
} from "../domain/rulesLoader";
import type { Profile, RulePack } from "../domain/types";
import {
  completeHotkeyRequest,
  deleteProfile,
  disableHotkeySession,
  enableHotkeySession,
  factoryReset,
  getDbStatus,
  getGameDataStatus,
  getHotkeyStatus,
  getSettings,
  hideOverlay,
  listBackups,
  listProfiles,
  listenHotkeyError,
  listenHotkeyPayload,
  restoreBackup,
  saveProfile,
  setActiveProfile,
  showOverlaySummary,
  updateHotkeyShortcut,
  updateSettings,
  type AppSettings,
  type BackupEntry,
  type DbStatus,
  type GameDataSummaryResponse,
  type HotkeyStatus,
  type SaveProfilePayload
} from "../shared/ipc";
import { AboutPanel } from "./components/AboutPanel";
import { AnalyzerPanel } from "./components/AnalyzerPanel";
import { GameDataPanel } from "./components/GameDataPanel";
import { OnboardingBanner } from "./components/OnboardingBanner";
import { ProfileManager } from "./components/ProfileManager";
import { ResultDetail, type AnalysisState } from "./components/ResultDetail";
import { SettingsPanel } from "./components/SettingsPanel";

type ActiveTab = "analyze" | "profiles" | "gamedata" | "settings" | "about";

const ANALYSIS_TIMEOUT_MS = 2_000;
const DETAIL_TTL_MS = 15 * 60 * 1_000;

const INITIAL_SETTINGS: AppSettings = {
  activeProfileId: null,
  gamePatch: DEFAULT_PATCH_ID,
  displayMode: "overlay",
  shortcut: "Alt+D",
  corner: "top-right",
  durationSec: 8,
  onboardingDismissed: false
};

function formatPackBadge(pack: RulePack | null): string {
  if (!pack) {
    return "UNVERIFIED PATCH";
  }
  if (pack.status === "provisional") {
    return `BETA ${pack.ruleVersion.toUpperCase()}`;
  }
  if (pack.status === "verified") {
    return `VERIFIED ${pack.ruleVersion.toUpperCase()}`;
  }
  return `UNVERIFIED ${pack.ruleVersion.toUpperCase()}`;
}

export function App() {
  const [tab, setTab] = useState<ActiveTab>("analyze");
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [demoProfile, setDemoProfile] = useState<Profile | null>(null);
  const [settings, setSettings] = useState<AppSettings>(INITIAL_SETTINGS);
  const [dbStatus, setDbStatus] = useState<DbStatus>({
    mode: "ephemeral",
    schemaVersion: 1,
    reason: null
  });
  const [gameDataSummary, setGameDataSummary] = useState<GameDataSummaryResponse | null>(null);
  const [backups, setBackups] = useState<BackupEntry[]>([]);
  const [hotkeyStatus, setHotkeyStatus] = useState<HotkeyStatus>({
    enabled: false,
    consentVersion: null,
    shortcut: INITIAL_SETTINGS.shortcut,
    isBusy: false,
    lastError: null
  });
  const [pasteText, setPasteText] = useState("");
  const [analysis, setAnalysis] = useState<AnalysisState>({ status: "ready" });

  const requestSeqRef = useRef(0);
  const activeRequestIdRef = useRef<string | null>(null);
  const inFlightRef = useRef(false);
  const timeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const detailTtlRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const activeProfile =
    profiles.find((p) => p.id === settings.activeProfileId) ?? null;
  const effectiveProfile = demoProfile ?? activeProfile;
  const activePack = getRulePackForPatch(settings.gamePatch);

  const effectiveProfileRef = useRef<Profile | null>(effectiveProfile);
  const settingsRef = useRef<AppSettings>(settings);

  useEffect(() => {
    effectiveProfileRef.current = effectiveProfile;
  }, [effectiveProfile]);

  useEffect(() => {
    settingsRef.current = settings;
  }, [settings]);

  const clearTimers = useCallback(() => {
    if (timeoutRef.current !== null) {
      clearTimeout(timeoutRef.current);
      timeoutRef.current = null;
    }
    if (detailTtlRef.current !== null) {
      clearTimeout(detailTtlRef.current);
      detailTtlRef.current = null;
    }
  }, []);

  const clearResult = useCallback(() => {
    clearTimers();
    activeRequestIdRef.current = null;
    inFlightRef.current = false;
    setAnalysis({ status: "ready" });
    void hideOverlay();
  }, [clearTimers]);

  const refreshState = useCallback(async () => {
    const [loadedProfiles, loadedSettings, loadedDb, loadedBackups, loadedHotkey, loadedGameData] =
      await Promise.all([
        listProfiles(),
        getSettings(),
        getDbStatus(),
        listBackups(),
        getHotkeyStatus(),
        getGameDataStatus()
      ]);
    setProfiles(loadedProfiles);
    setSettings(loadedSettings);
    setDbStatus(loadedDb);
    setBackups(loadedBackups);
    setHotkeyStatus(loadedHotkey);
    setGameDataSummary(loadedGameData);
  }, []);

  useEffect(() => {
    void refreshState();
    return () => {
      clearTimers();
    };
  }, [refreshState, clearTimers]);

  const runAnalysis = useCallback(
    async (
      rawText: string,
      options: {
        isDemo: boolean;
        profileOverride?: Profile;
        externalRequestId?: string;
      }
    ) => {
      if (inFlightRef.current) {
        return;
      }

      const targetProfile = options.profileOverride ?? effectiveProfileRef.current;
      const currentSettings = settingsRef.current;
      const reqId = options.externalRequestId ?? `req-${++requestSeqRef.current}`;

      setPasteText("");

      if (!targetProfile) {
        setAnalysis({
          status: "error",
          requestId: reqId,
          code: "NO_PROFILE",
          message: "No active profile is available for evaluation.",
          fixHint: "Create or select a profile, or click Try Demo Profile."
        });
        return;
      }

      clearTimers();
      inFlightRef.current = true;
      activeRequestIdRef.current = reqId;
      const snapshotRevision = targetProfile.revision;
      const snapshotPatch = currentSettings.gamePatch;

      setAnalysis({ status: "processing", requestId: reqId, startedAt: Date.now() });

      timeoutRef.current = setTimeout(() => {
        if (activeRequestIdRef.current === reqId) {
          activeRequestIdRef.current = null;
          inFlightRef.current = false;
          setAnalysis({
            status: "error",
            requestId: reqId,
            code: "TIMEOUT",
            message: "Analysis exceeded 2 seconds and was cancelled.",
            fixHint: "Try analyzing again manually."
          });
        }
      }, ANALYSIS_TIMEOUT_MS);

      try {
        const selectedPack = getRulePackForPatch(snapshotPatch);
        const parsePack = selectedPack ?? POE2_1_0_1_RULE_PACK;
        const isUnverifiedPatch = selectedPack === null;
        const isUnverifiedPack = isUnverifiedPatch || parsePack.status !== "verified";
        const parsed = parseWaystoneText(rawText, parsePack);

        if (activeRequestIdRef.current !== reqId) {
          return;
        }
        const currentProfile = options.profileOverride ?? effectiveProfileRef.current;
        if (!currentProfile || currentProfile.revision !== snapshotRevision) {
          return;
        }

        if (!parsed.ok) {
          clearTimers();
          inFlightRef.current = false;
          setAnalysis({
            status: "error",
            requestId: reqId,
            code: parsed.code,
            message: parsed.message,
            fixHint: parsed.fixHint
          });
          if (currentSettings.displayMode === "overlay") {
            await showOverlaySummary(
              {
                requestId: reqId,
                profileName: targetProfile.name.slice(0, 48),
                tier: null,
                itemName: null,
                verdict: "ERROR",
                score: null,
                topReasons: [parsed.message.slice(0, 240)],
                moreReasonsCount: 0,
                coverageLabel: "No evaluable modifiers found.",
                isDemo: options.isDemo,
                isUnverifiedPack,
                durationSec: currentSettings.durationSec
              },
              currentSettings.corner
            );
          }
          return;
        }

        const issues = [...parsed.issues];
        if (isUnverifiedPatch && !issues.includes("PATCH_UNVERIFIED")) {
          issues.push("PATCH_UNVERIFIED");
        }

        const evalResult = evaluate(
          {
            profile: {
              id: targetProfile.id,
              revision: targetProfile.revision,
              name: targetProfile.name,
              life: targetProfile.life,
              energyShield: targetProfile.energyShield,
              armour: targetProfile.armour,
              res: targetProfile.res,
              usesArmour: targetProfile.usesArmour,
              needsCooldown: targetProfile.needsCooldown,
              usesElementalDamage: targetProfile.usesElementalDamage,
              modelSupported: targetProfile.modelSupported,
              avoid: targetProfile.avoid
            },
            mods: parsed.mods,
            issues,
            ruleVersion: parsePack.ruleVersion,
            lineRefs: parsed.lineRefs,
            totalCandidateLines: parsed.totalCandidateLines,
            recognizedUniqueModCount: parsed.recognizedUniqueModCount,
            recognizedNeutralCount: parsed.recognizedNeutralCount
          },
          parsePack
        );

        clearTimers();
        inFlightRef.current = false;

        setAnalysis({
          status: "done",
          requestId: reqId,
          profileName: targetProfile.name,
          profileRevision: targetProfile.revision,
          analyzedAt: new Date().toISOString(),
          itemName: parsed.itemName,
          tier: parsed.tier,
          isDemo: options.isDemo,
          isUnverifiedPack,
          result: evalResult
        });

        detailTtlRef.current = setTimeout(() => {
          setAnalysis({ status: "ready" });
        }, DETAIL_TTL_MS);

        if (currentSettings.displayMode === "overlay") {
          const summary = mapSummary(evalResult, {
            requestId: reqId,
            profileName: targetProfile.name,
            tier: parsed.tier,
            itemName: parsed.itemName,
            isDemo: options.isDemo,
            isUnverifiedPack,
            durationSec: currentSettings.durationSec
          });
          await showOverlaySummary(summary, currentSettings.corner);
        }
      } finally {
        if (options.externalRequestId) {
          await completeHotkeyRequest(options.externalRequestId);
        }
      }
    },
    [clearTimers]
  );

  useEffect(() => {
    let active = true;
    let unlistenPayload: (() => void) | undefined;
    let unlistenError: (() => void) | undefined;

    void listenHotkeyPayload((evt) => {
      if (!active) {
        return;
      }
      void runAnalysis(evt.text, { isDemo: false, externalRequestId: evt.requestId });
    }).then((fn) => {
      unlistenPayload = fn;
    });

    void listenHotkeyError((evt) => {
      if (!active) {
        return;
      }
      clearTimers();
      inFlightRef.current = false;
      activeRequestIdRef.current = null;
      setAnalysis({
        status: "error",
        requestId: evt.requestId,
        code: evt.code,
        message: evt.message,
        fixHint: "Try pressing the hotkey again manually, or paste the item text directly."
      });
    }).then((fn) => {
      unlistenError = fn;
    });

    return () => {
      active = false;
      unlistenPayload?.();
      unlistenError?.();
    };
  }, [runAnalysis, clearTimers]);

  const handleSelectProfile = async (id: string | null) => {
    clearResult();
    setDemoProfile(null);
    const updated = await setActiveProfile(id);
    setSettings(updated);
  };

  const handleSaveProfile = async (payload: SaveProfilePayload) => {
    const saved = await saveProfile(payload);
    clearResult();
    setDemoProfile(null);
    const updatedProfiles = await listProfiles();
    setProfiles(updatedProfiles);
    const updatedSettings = await setActiveProfile(saved.id);
    setSettings(updatedSettings);
  };

  const handleDeleteProfile = async (id: string) => {
    await deleteProfile(id);
    clearResult();
    await refreshState();
  };

  const handlePatchChange = async (gamePatch: string) => {
    clearResult();
    const updated = await updateSettings({ gamePatch });
    setSettings(updated);
  };

  const handleUpdateSettings = async (patch: Partial<AppSettings>) => {
    const updated = await updateSettings(patch);
    setSettings(updated);
  };

  const handleRunDemoSample = (sample: DemoSample) => {
    const profileToUse = effectiveProfile ?? DUELIST_DEMO_PROFILE;
    if (!effectiveProfile) {
      setDemoProfile(DUELIST_DEMO_PROFILE);
    }
    void runAnalysis(sample.text, { isDemo: true, profileOverride: profileToUse });
  };

  const handlePreviewOverlay = async () => {
    const sample = {
      requestId: `preview-${++requestSeqRef.current}`,
      profileName: (effectiveProfile ?? DUELIST_DEMO_PROFILE).name,
      tier: 15,
      itemName: "Blood Conduit",
      verdict: "HIGH" as const,
      score: 60,
      topReasons: [
        "W2: Monsters deal extra Chaos damage (+30)",
        "W3: Less Life and ES recovery rate (+20)"
      ],
      moreReasonsCount: 1,
      coverageLabel: "2 of 2 modifier lines recognized",
      isDemo: true,
      isUnverifiedPack: activePack === null || activePack.status !== "verified",
      durationSec: settings.durationSec
    };
    await showOverlaySummary(sample, settings.corner);
  };

  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="brand">
          <div className="brand-mark" aria-hidden="true">
            E
          </div>
          <div>
            <h1 className="brand-title">ExiLense</h1>
            <p className="brand-sub">Path of Exile 2 · Waystone Risk & Defence Analyzer</p>
          </div>
        </div>
        <div className="header-badges">
          <span className={activePack?.status === "verified" ? "pill pill-ok" : "pill pill-warn"}>
            {formatPackBadge(activePack)}
          </span>
          {gameDataSummary?.available && gameDataSummary.status?.gameVersion && (
            <span className="pill pill-ok">Data: PoE 2 {gameDataSummary.status.gameVersion}</span>
          )}
          <span className={hotkeyStatus.enabled ? "pill pill-ok" : "pill"}>
            Hotkey: {hotkeyStatus.enabled ? "ON (session)" : "OFF"}
          </span>
          <span className={dbStatus.mode === "persistent" ? "pill pill-ok" : "pill pill-warn"}>
            DB: {dbStatus.mode === "persistent" ? "SQLite" : "Temporary"}
          </span>
        </div>
      </header>

      <nav className="tab-bar" role="tablist" aria-label="Main navigation">
        {(
          [
            ["analyze", "Analyze"],
            ["profiles", "Profiles & Defence"],
            ["gamedata", "Game Data & Patches"],
            ["settings", "Settings"],
            ["about", "About"]
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            className="tab-btn"
            aria-selected={tab === id}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </nav>

      <main className="main-content">
        {!settings.onboardingDismissed && (
          <OnboardingBanner
            onDismiss={() => void handleUpdateSettings({ onboardingDismissed: true })}
          />
        )}

        {dbStatus.mode === "ephemeral" && dbStatus.reason && (
          <div className="banner banner-warn" role="status">
            <span>
              <strong>Temporary mode:</strong> {dbStatus.reason}
            </span>
          </div>
        )}

        {tab === "analyze" && (
          <div className="grid-two">
            <AnalyzerPanel
              pasteText={pasteText}
              onPasteTextChange={setPasteText}
              gamePatch={settings.gamePatch}
              onPatchChange={(patchId) => void handlePatchChange(patchId)}
              activeProfileName={effectiveProfile?.name ?? null}
              isBusy={analysis.status === "processing"}
              onAnalyze={() => void runAnalysis(pasteText, { isDemo: false })}
              onClear={() => {
                setPasteText("");
                clearResult();
              }}
              onRunDemoSample={handleRunDemoSample}
            />
            <ResultDetail state={analysis} />
          </div>
        )}

        {tab === "profiles" && (
          <ProfileManager
            profiles={profiles}
            activeProfile={activeProfile}
            demoProfile={demoProfile}
            onSelectProfile={(id) => void handleSelectProfile(id)}
            onSaveProfile={handleSaveProfile}
            onDeleteProfile={handleDeleteProfile}
            onLoadDemoProfile={() => {
              clearResult();
              setDemoProfile(DUELIST_DEMO_PROFILE);
            }}
          />
        )}

        {tab === "gamedata" && (
          <GameDataPanel
            summary={gameDataSummary}
            onSummaryChange={setGameDataSummary}
          />
        )}

        {tab === "settings" && (
          <SettingsPanel
            settings={settings}
            dbStatus={dbStatus}
            backups={backups}
            hotkeyStatus={hotkeyStatus}
            onUpdateSettings={handleUpdateSettings}
            onEnableHotkey={async (shortcut, consentVersion) => {
              const next = await enableHotkeySession(shortcut, consentVersion);
              setHotkeyStatus(next);
            }}
            onDisableHotkey={async () => {
              const next = await disableHotkeySession();
              setHotkeyStatus(next);
            }}
            onUpdateShortcut={async (shortcut) => {
              const next = await updateHotkeyShortcut(shortcut);
              setHotkeyStatus(next);
              const updatedSettings = await updateSettings({ shortcut });
              setSettings(updatedSettings);
            }}
            onPreviewOverlay={handlePreviewOverlay}
            onHideOverlay={hideOverlay}
            onRestoreBackup={async (filename) => {
              await restoreBackup(filename);
              clearResult();
              await refreshState();
            }}
            onFactoryReset={async () => {
              await factoryReset();
              clearResult();
              setDemoProfile(null);
              await refreshState();
            }}
          />
        )}

        {tab === "about" && <AboutPanel rulePack={activePack} />}
      </main>

      <footer className="app-footer">
        <span>Independent tool. Not affiliated with or endorsed by Grinding Gear Games.</span>
        <span>
          Offline MVP · Rules {activePack ? activePack.ruleVersion : "unverified"} · Windows 11 x64
          target
        </span>
      </footer>
    </div>
  );
}
