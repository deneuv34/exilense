import { useEffect, useState } from "react";
import type { OverlayCorner, OverlaySummary } from "../domain/types";
import { verdictSymbol } from "../shared/format";
import {
  listenOverlayClear,
  listenOverlayCorner,
  listenOverlaySummary
} from "../shared/ipc";

interface InitialOverlayPayload {
  summary: OverlaySummary;
  corner: OverlayCorner;
}

declare global {
  interface Window {
    __EXILENSE_INITIAL_OVERLAY__?: InitialOverlayPayload;
  }
}

export function OverlayApp() {
  const [summary, setSummary] = useState<OverlaySummary | null>(
    () => window.__EXILENSE_INITIAL_OVERLAY__?.summary ?? null
  );
  const [corner, setCorner] = useState<OverlayCorner>(
    () => window.__EXILENSE_INITIAL_OVERLAY__?.corner ?? "top-right"
  );

  useEffect(() => {
    delete window.__EXILENSE_INITIAL_OVERLAY__;

    let active = true;
    let unlistenSummary: (() => void) | undefined;
    let unlistenCorner: (() => void) | undefined;
    let unlistenClear: (() => void) | undefined;

    void listenOverlayCorner((nextCorner) => {
      if (active) {
        setCorner(nextCorner);
      }
    }).then((fn) => {
      if (!active) {
        fn();
      } else {
        unlistenCorner = fn;
      }
    });

    void listenOverlaySummary((next) => {
      if (active) {
        setSummary(next);
      }
    }).then((fn) => {
      if (!active) {
        fn();
      } else {
        unlistenSummary = fn;
      }
    });

    void listenOverlayClear(() => {
      if (active) {
        setSummary(null);
      }
    }).then((fn) => {
      if (!active) {
        fn();
      } else {
        unlistenClear = fn;
      }
    });

    return () => {
      active = false;
      unlistenCorner?.();
      unlistenSummary?.();
      unlistenClear?.();
    };
  }, []);

  if (!summary) {
    return null;
  }

  const isBottomCorner = corner === "bottom-left" || corner === "bottom-right";
  const rootClassName = isBottomCorner
    ? "overlay-root corner-bottom"
    : "overlay-root corner-top";

  return (
    <div className={rootClassName} role="status" aria-live="polite">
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
          <span className="overlay-meta-tier">
            {summary.tier !== null ? `Tier ${summary.tier}` : "Tier unknown"}
          </span>
          {summary.itemName && (
            <>
              <span className="overlay-meta-sep" aria-hidden="true">
                |
              </span>
              <span className="overlay-meta-item" title={summary.itemName}>
                {summary.itemName}
              </span>
            </>
          )}
          <span className="overlay-meta-sep" aria-hidden="true">
            |
          </span>
          <span className="overlay-meta-profile" title={summary.profileName}>
            {summary.profileName}
          </span>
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
          <span className="overlay-footer-coverage">{summary.coverageLabel}</span>
          {summary.moreReasonsCount > 0 && (
            <span className="overlay-footer-more">+{summary.moreReasonsCount} more</span>
          )}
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
