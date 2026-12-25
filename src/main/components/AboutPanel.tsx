import pkg from "../../../package.json";
import type { RulePack } from "../../domain/types";

interface AboutPanelProps {
  rulePack: RulePack | null;
}

export function AboutPanel({ rulePack }: AboutPanelProps) {
  const ruleVersion = rulePack ? rulePack.ruleVersion : "unverified";
  const status = rulePack ? rulePack.status : "unverified";
  const locale = rulePack ? rulePack.locale.toUpperCase() : "EN";
  const sourceNote = rulePack
    ? rulePack.sourceNote
    : "No verified rule pack is loaded for the selected patch. Waystone analysis is routed to REVIEW without a score (F13).";

  return (
    <div className="stack" style={{ gap: 16 }}>
      <section className="card stack">
        <h2 className="card-title" style={{ margin: 0 }}>
          About ExiLense v{pkg.version}
        </h2>
        <p style={{ margin: 0 }}>
          ExiLense is an independent project not affiliated with or endorsed by Grinding Gear Games.
          All risk weights, thresholds, and simulation results are ExiLense heuristics intended to
          assist manual decision making.
        </p>
        <div className="row">
          <span className="pill">Rule pack: {ruleVersion}</span>
          <span className={status === "verified" ? "pill pill-ok" : "pill pill-warn"}>
            Status: {status}
          </span>
          <span className="pill">Locale: {locale}</span>
          <span className="pill">Target: Windows 11 x64</span>
        </div>
        <p className="muted" style={{ margin: 0 }}>
          {sourceNote}
        </p>
      </section>

      <section className="card stack">
        <h2 className="card-title" style={{ margin: 0 }}>
          GGG Compliance Boundaries (G01-G05)
        </h2>
        <table className="data-table">
          <thead>
            <tr>
              <th>ID</th>
              <th>Control</th>
              <th>Enforced Behavior</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>G01</td>
              <td>Consent</td>
              <td>Hotkey starts OFF every launch and requires per-session consent.</td>
            </tr>
            <tr>
              <td>G02</td>
              <td>One action</td>
              <td>At most one clipboard read per physical key press. No polling or retries.</td>
            </tr>
            <tr>
              <td>G03</td>
              <td>No game control</td>
              <td>No Ctrl+C simulation, key/click injection, memory reading, or game file access.</td>
            </tr>
            <tr>
              <td>G04</td>
              <td>Data isolation</td>
              <td>Offline MVP with CSP connect-src none. No telemetry or remote webviews.</td>
            </tr>
            <tr>
              <td>G05</td>
              <td>Identity & review</td>
              <td>Independence notice shown here and in README. Re-review GGG rules before release.</td>
            </tr>
          </tbody>
        </table>
      </section>
    </div>
  );
}
