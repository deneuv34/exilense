import { DEMO_SAMPLES, type DemoSample } from "../../domain/demoSamples";
import { PATCH_OPTIONS } from "../../domain/rulesLoader";

interface AnalyzerPanelProps {
  pasteText: string;
  onPasteTextChange: (value: string) => void;
  gamePatch: string;
  onPatchChange: (patchId: string) => void;
  activeProfileName: string | null;
  isBusy: boolean;
  onAnalyze: () => void;
  onClear: () => void;
  onRunDemoSample: (sample: DemoSample) => void;
}

export function AnalyzerPanel({
  pasteText,
  onPasteTextChange,
  gamePatch,
  onPatchChange,
  activeProfileName,
  isBusy,
  onAnalyze,
  onClear,
  onRunDemoSample
}: AnalyzerPanelProps) {
  const selectedPatch = PATCH_OPTIONS.find((p) => p.id === gamePatch) ?? PATCH_OPTIONS[0]!;

  return (
    <section className="card stack" aria-label="Waystone Risk Analyzer input">
      <div className="row" style={{ justifyContent: "space-between" }}>
        <h2 className="card-title" style={{ margin: 0 }}>
          Waystone Risk Analyzer
        </h2>
        <span className="pill">{activeProfileName ? activeProfileName : "No profile"}</span>
      </div>

      <label className="field-label">
        Game patch / rule pack (manual selection)
        <select
          aria-label="Game patch"
          value={gamePatch}
          onChange={(e) => onPatchChange(e.target.value)}
        >
          {PATCH_OPTIONS.map((option) => (
            <option key={option.id} value={option.id}>
              {option.label}
            </option>
          ))}
        </select>
      </label>

      <div className="banner banner-warn">
        <span style={{ fontSize: 12.5 }}>
          <strong>{selectedPatch.label}:</strong> {selectedPatch.description}
        </span>
      </div>

      <label className="field-label">
        Paste Waystone text (Ctrl+V only; never auto-analyzes on focus)
        <textarea
          aria-label="Waystone text input"
          className="paste-box"
          placeholder={"Item Class: Waystones\nRarity: Rare\n...\nWaystone Tier: 15\n--------\n..."}
          value={pasteText}
          onChange={(e) => onPasteTextChange(e.target.value)}
        />
      </label>

      <p className="muted" style={{ margin: 0, fontSize: 12 }}>
        Raw pasted text is cleared immediately after parsing or failure. Match item title, tier, and
        modifiers before entering a map.
      </p>

      <div className="row">
        <button
          type="button"
          className="btn btn-primary"
          disabled={isBusy}
          onClick={onAnalyze}
        >
          {isBusy ? "Analyzing..." : "Analyze"}
        </button>
        <button type="button" className="btn" onClick={onClear}>
          Clear
        </button>
      </div>

      <div className="stack" style={{ gap: 6, marginTop: 6 }}>
        <strong style={{ fontSize: 12 }}>Synthetic demo samples (never reads clipboard)</strong>
        <div className="row">
          {DEMO_SAMPLES.map((sample) => (
            <button
              key={sample.id}
              type="button"
              className="btn btn-sm"
              disabled={isBusy}
              onClick={() => onRunDemoSample(sample)}
            >
              DEMO: {sample.label}
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}
