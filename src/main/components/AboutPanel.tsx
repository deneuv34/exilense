import pkg from "../../../package.json";
import { DEMO_RULE_PACK } from "../../domain/rulesLoader";

export function AboutPanel() {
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
          <span className="pill">Rule pack: {DEMO_RULE_PACK.ruleVersion}</span>
          <span className="pill pill-warn">Status: {DEMO_RULE_PACK.status}</span>
          <span className="pill">Locale: EN</span>
          <span className="pill">Target: Windows 11 x64</span>
        </div>
        <p className="muted" style={{ margin: 0 }}>
          {DEMO_RULE_PACK.sourceNote}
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
