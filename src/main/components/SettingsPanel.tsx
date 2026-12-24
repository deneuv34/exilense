import { useState } from "react";
import type { DisplayMode, OverlayCorner, OverlayDurationSec } from "../../domain/types";
import {
  CONSENT_VERSION,
  type AppSettings,
  type BackupEntry,
  type DbStatus,
  type HotkeyStatus
} from "../../shared/ipc";

interface SettingsPanelProps {
  settings: AppSettings;
  dbStatus: DbStatus;
  backups: BackupEntry[];
  hotkeyStatus: HotkeyStatus;
  onUpdateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  onEnableHotkey: (shortcut: string, consentVersion: string) => Promise<void>;
  onDisableHotkey: () => Promise<void>;
  onUpdateShortcut: (shortcut: string) => Promise<void>;
  onPreviewOverlay: () => Promise<void>;
  onHideOverlay: () => Promise<void>;
  onRestoreBackup: (filename: string) => Promise<void>;
  onFactoryReset: () => Promise<void>;
}

const SHORTCUT_OPTIONS = ["Alt+D", "Alt+Q", "Ctrl+Shift+E", "Ctrl+Shift+X", "F8"];

export function SettingsPanel({
  settings,
  dbStatus,
  backups,
  hotkeyStatus,
  onUpdateSettings,
  onEnableHotkey,
  onDisableHotkey,
  onUpdateShortcut,
  onPreviewOverlay,
  onHideOverlay,
  onRestoreBackup,
  onFactoryReset
}: SettingsPanelProps) {
  const [consentOpen, setConsentOpen] = useState(false);
  const [resetConfirmOpen, setResetConfirmOpen] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  const handleConsentAccept = async () => {
    setConsentOpen(false);
    setStatusMessage(null);
    await onEnableHotkey(settings.shortcut, CONSENT_VERSION);
  };

  const handleRestore = async (filename: string) => {
    setStatusMessage(null);
    try {
      await onRestoreBackup(filename);
      setStatusMessage(`Restored backup ${filename}. Hotkey remains OFF.`);
    } catch (err) {
      setStatusMessage(err instanceof Error ? err.message : "Failed to restore backup.");
    }
  };

  const handleReset = async () => {
    setResetConfirmOpen(false);
    await onFactoryReset();
    setStatusMessage("Local database and backups deleted. Hotkey is OFF.");
  };

  return (
    <div className="stack" style={{ gap: 16 }}>
      <section className="card stack">
        <h2 className="card-title" style={{ margin: 0 }}>
          Display & Passive Overlay
        </h2>
        <div className="field-grid-3">
          <label className="field-label">
            Display mode
            <select
              aria-label="Display mode"
              value={settings.displayMode}
              onChange={(e) =>
                void onUpdateSettings({ displayMode: e.target.value as DisplayMode })
              }
            >
              <option value="overlay">Passive Overlay</option>
              <option value="window">Standard Window Only</option>
            </select>
          </label>

          <label className="field-label">
            Overlay corner
            <select
              aria-label="Overlay corner"
              value={settings.corner}
              onChange={(e) =>
                void onUpdateSettings({ corner: e.target.value as OverlayCorner })
              }
            >
              <option value="top-right">Top Right</option>
              <option value="top-left">Top Left</option>
              <option value="bottom-right">Bottom Right</option>
              <option value="bottom-left">Bottom Left</option>
            </select>
          </label>

          <label className="field-label">
            Auto-hide duration
            <select
              aria-label="Auto-hide duration"
              value={String(settings.durationSec)}
              onChange={(e) =>
                void onUpdateSettings({
                  durationSec: Number(e.target.value) as OverlayDurationSec
                })
              }
            >
              <option value="4">4 seconds</option>
              <option value="8">8 seconds (default)</option>
              <option value="15">15 seconds</option>
            </select>
          </label>
        </div>

        <p className="muted" style={{ margin: 0 }}>
          The overlay window is passive, non-focusable, click-through, and receives only a
          structured summary (no clipboard, DB, filesystem, or raw item text). Switch to Standard
          Window Only if exclusive fullscreen hides overlays on your PC.
        </p>

        <div className="row">
          <button type="button" className="btn btn-sm" onClick={() => void onPreviewOverlay()}>
            Preview Overlay (DEMO)
          </button>
          <button type="button" className="btn btn-sm" onClick={() => void onHideOverlay()}>
            Hide Overlay
          </button>
        </div>
      </section>

      <section className="card stack">
        <div className="row" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title" style={{ margin: 0 }}>
            Optional Hotkey Mode (G01-G03)
          </h2>
          <span className={hotkeyStatus.enabled ? "pill pill-ok" : "pill"}>
            {hotkeyStatus.enabled ? "Enabled for this session" : "OFF (default)"}
          </span>
        </div>

        <p className="muted" style={{ margin: 0 }}>
          Hotkey mode always starts OFF when ExiLense launches. It never simulates Ctrl+C. Copy the
          item manually in PoE 2 first, then press the hotkey once for a single clipboard read.
        </p>

        <div className="row">
          <label className="field-label" style={{ minWidth: 200 }}>
            Shortcut key
            <select
              aria-label="Shortcut key"
              value={settings.shortcut}
              onChange={(e) => void onUpdateShortcut(e.target.value)}
            >
              {SHORTCUT_OPTIONS.map((opt) => (
                <option key={opt} value={opt}>
                  {opt}
                </option>
              ))}
            </select>
          </label>

          <div className="row" style={{ alignSelf: "flex-end" }}>
            {!hotkeyStatus.enabled ? (
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => setConsentOpen(true)}
              >
                Enable Hotkey (Session Consent)
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-danger"
                onClick={() => void onDisableHotkey()}
              >
                Disable Hotkey Now
              </button>
            )}
          </div>
        </div>

        {hotkeyStatus.lastError && (
          <div className="banner banner-warn">{hotkeyStatus.lastError}</div>
        )}
      </section>

      <section className="card stack">
        <h2 className="card-title" style={{ margin: 0 }}>
          Local Storage & Recovery
        </h2>
        <div className="row">
          <span className={dbStatus.mode === "persistent" ? "pill pill-ok" : "pill pill-warn"}>
            Storage: {dbStatus.mode === "persistent" ? "SQLite persistent" : "Temporary in-memory"}
          </span>
          <span className="pill">Schema v{dbStatus.schemaVersion}</span>
        </div>
        {dbStatus.reason && <p className="muted" style={{ margin: 0 }}>{dbStatus.reason}</p>}

        {backups.length > 0 && (
          <div>
            <h3 style={{ fontSize: 13, margin: "4px 0 6px" }}>Backups</h3>
            <table className="data-table">
              <thead>
                <tr>
                  <th>File</th>
                  <th>Schema</th>
                  <th className="num">Action</th>
                </tr>
              </thead>
              <tbody>
                {backups.map((b) => (
                  <tr key={b.filename}>
                    <td>{b.filename}</td>
                    <td>{b.schemaVersion !== null ? `v${b.schemaVersion}` : "unknown"}</td>
                    <td className="num">
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => void handleRestore(b.filename)}
                      >
                        Restore
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        <div className="row">
          <button
            type="button"
            className="btn btn-danger btn-sm"
            onClick={() => setResetConfirmOpen(true)}
          >
            Factory Reset Local Data
          </button>
        </div>

        {statusMessage && <div className="banner">{statusMessage}</div>}
      </section>

      {consentOpen && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Hotkey consent">
          <div className="modal-card stack">
            <h2 className="card-title" style={{ margin: 0 }}>
              Enable Session Hotkey ({settings.shortcut})?
            </h2>
            <p className="muted" style={{ margin: 0 }}>
              When enabled for this session only, pressing <strong>{settings.shortcut}</strong>{" "}
              reads the clipboard text <strong>once</strong> on key press and discards it after
              parsing. Key repeats and releases are ignored. The shortcut works globally even when
              other apps are focused.
            </p>
            <p className="muted" style={{ margin: 0 }}>
              ExiLense never sends Ctrl+C, never reads game memory or files, and turns hotkey mode
              OFF automatically when closed. Consent version: {CONSENT_VERSION}.
            </p>
            <div className="row">
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleConsentAccept()}
              >
                Agree and Enable
              </button>
              <button type="button" className="btn" onClick={() => setConsentOpen(false)}>
                Cancel
              </button>
            </div>
          </div>
        </div>
      )}

      {resetConfirmOpen && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Factory reset">
          <div className="modal-card stack">
            <h2 className="card-title" style={{ margin: 0 }}>
              Factory Reset Local Data?
            </h2>
            <p className="muted" style={{ margin: 0 }}>
              This deletes all saved profiles, settings, and ExiLense database backups. Hotkey mode
              remains OFF.
            </p>
            <div className="row">
              <button type="button" className="btn btn-danger" onClick={() => void handleReset()}>
                Confirm Reset
              </button>
              <button type="button" className="btn" onClick={() => setResetConfirmOpen(false)}>
                Cancel
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
