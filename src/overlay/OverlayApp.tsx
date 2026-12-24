import { useEffect, useState } from "react";
import type { OverlaySummary } from "../domain/types";
import { verdictSymbol } from "../shared/format";
import { listenOverlayClear, listenOverlaySummary } from "../shared/ipc";

export function OverlayApp() {
  const [summary, setSummary] = useState<OverlaySummary | null>(null);

  useEffect(() => {
    let active = true;
    let unlistenSummary: (() => void) | undefined;
    let unlistenClear: (() => void) | undefined;

    void listenOverlaySummary((next) => {
      if (active) {
        setSummary(next);
      }
    }).then((fn) => {
      unlistenSummary = fn;
    });

    void listenOverlayClear(() => {
      if (active) {
        setSummary(null);
      }
    }).then((fn) => {
      unlistenClear = fn;
    });

    return () => {
      active = false;
      unlistenSummary?.();
      unlistenClear?.();
    };
  }, []);

  if (!summary) {
    return null;
  }

  return (
    <div className="overlay-root" role="status" aria-live="polite">
      <div className={`overlay-card verdict-${summary.verdict}`}>
        <div className="overlay-top">
          <div className="overlay-verdict">
            {verdictSymbol(summary.verdict)} {summary.verdict}
          </div>
          <div className="overlay-score">
            {summary.score !== null ? `${summary.score} / 100` : "NO SCORE"}
          </div>
        </div>

        <div className="overlay-meta">
          <span>{summary.tier !== null ? `Tier ${summary.tier}` : "Tier unknown"}</span>
          <span>|</span>
          <span>{summary.profileName}</span>
          {summary.isDemo && <span className="overlay-pill">DEMO</span>}
          {summary.isUnverifiedPack && <span className="overlay-pill">UNVERIFIED</span>}
        </div>

        {summary.topReasons.length > 0 && (
          <ul className="overlay-reasons">
            {summary.topReasons.map((reason, idx) => (
              <li key={idx}>{reason}</li>
            ))}
          </ul>
        )}

        <div className="overlay-footer">
          <span>{summary.coverageLabel}</span>
          {summary.moreReasonsCount > 0 && <span>+{summary.moreReasonsCount} more</span>}
        </div>

        <div className="overlay-timer" aria-hidden="true">
          <div
            key={summary.requestId}
            className="overlay-timer-bar"
            style={{ animationDuration: `${summary.durationSec}s` }}
          />
        </div>
      </div>
    </div>
  );
}
