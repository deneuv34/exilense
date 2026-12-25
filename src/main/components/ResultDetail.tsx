import { CONTRIBUTION_LABELS, type AnalysisResult, type ContributionId } from "../../domain/types";
import {
  formatDecimal,
  formatNumber,
  formatSignedPercent,
  formatTimestamp,
  verdictSymbol
} from "../../shared/format";

export type AnalysisState =
  | { status: "ready" }
  | { status: "processing"; requestId: string; startedAt: number }
  | {
      status: "done";
      requestId: string;
      profileName: string;
      profileRevision: number;
      analyzedAt: string;
      itemName: string | null;
      tier: number | null;
      isDemo: boolean;
      isUnverifiedPack: boolean;
      result: AnalysisResult;
    }
  | {
      status: "error";
      requestId: string;
      code: string;
      message: string;
      fixHint: string;
    };

interface ResultDetailProps {
  state: AnalysisState;
}

export function ResultDetail({ state }: ResultDetailProps) {
  if (state.status === "ready") {
    return (
      <section className="card stack" aria-label="Analysis result">
        <h2 className="card-title" style={{ margin: 0 }}>
          Analysis Result
        </h2>
        <p className="muted" style={{ margin: 0 }}>
          Select or load a profile, paste an English Waystone tooltip (Ctrl+C or Ctrl+Alt+C), and
          click Analyze. You can also run a synthetic DEMO sample without touching your clipboard.
        </p>
      </section>
    );
  }

  if (state.status === "processing") {
    return (
      <section className="card stack" role="status" aria-live="polite" aria-label="Analysis result">
        <h2 className="card-title" style={{ margin: 0 }}>
          Processing...
        </h2>
        <p className="muted" style={{ margin: 0 }}>
          Evaluating Waystone modifiers locally (request {state.requestId}). Previous results have
          been cleared.
        </p>
      </section>
    );
  }

  if (state.status === "error") {
    return (
      <section className="card stack" role="alert" aria-label="Analysis result">
        <div className="verdict-box verdict-ERROR">
          <div className="verdict-header">
            <span className="verdict-label">{verdictSymbol("ERROR")} ERROR</span>
            <span className="verdict-score">NO SCORE</span>
          </div>
          <div style={{ marginTop: 6, fontSize: 13 }}>{state.code}</div>
        </div>
        <p style={{ margin: 0 }}>{state.message}</p>
        <p className="muted" style={{ margin: 0 }}>
          How to fix: {state.fixHint}
        </p>
      </section>
    );
  }

  const { result } = state;
  const contributionRows = (Object.entries(result.contributions) as Array<[ContributionId, number]>).sort(
    ([aId, aPts], [bId, bPts]) => (bPts !== aPts ? bPts - aPts : aId.localeCompare(bId))
  );

  return (
    <section className="card stack" aria-live="polite" aria-label="Analysis result">
      <div className={`verdict-box verdict-${result.verdict}`}>
        <div className="verdict-header">
          <span className="verdict-label">
            {verdictSymbol(result.verdict)} {result.verdict}
          </span>
          <span className="verdict-score">
            {result.score !== null ? `${result.score} / 100` : "NO SCORE"}
          </span>
        </div>
        <div className="row" style={{ marginTop: 6 }}>
          <span>{state.tier !== null ? `Waystone Tier ${state.tier}` : "Tier unknown"}</span>
          {state.itemName && <span>| {state.itemName}</span>}
          <span>| {state.profileName}</span>
          {state.isDemo && <span className="pill pill-warn">DEMO</span>}
          {state.isUnverifiedPack && <span className="pill pill-warn">UNVERIFIED</span>}
        </div>
      </div>

      <div className="row" style={{ justifyContent: "space-between" }}>
        <strong>{result.coverage.label}</strong>
        {result.rawScore !== null && result.rawScore > 100 && (
          <span className="muted">Raw total {result.rawScore}, clamped to 100</span>
        )}
      </div>

      <div>
        <h3 style={{ fontSize: 13, margin: "0 0 6px" }}>Ordered reasons</h3>
        <ol className="reason-list">
          {result.reasons.map((reason, idx) => (
            <li key={`${reason.code}-${idx}`}>{reason.text}</li>
          ))}
        </ol>
      </div>

      {contributionRows.length > 0 && (
        <div>
          <h3 style={{ fontSize: 13, margin: "0 0 6px" }}>Contribution breakdown</h3>
          <table className="data-table">
            <thead>
              <tr>
                <th>ID</th>
                <th>Rule</th>
                <th className="num">Points</th>
              </tr>
            </thead>
            <tbody>
              {contributionRows.map(([id, pts]) => (
                <tr key={id}>
                  <td>
                    <strong>{id}</strong>
                  </td>
                  <td>{CONTRIBUTION_LABELS[id]}</td>
                  <td className="num">+{pts}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {result.w1Simulation && (
        <div>
          <h3 style={{ fontSize: 13, margin: "0 0 6px" }}>
            W1 elemental hit simulation (1,000 base hit, -{result.w1Simulation.penaltyMagnitude}%
            max res)
          </h3>
          <table className="data-table">
            <thead>
              <tr>
                <th>Element</th>
                <th className="num">Total / Cap</th>
                <th className="num">New Eff.</th>
                <th className="num">Before → After</th>
                <th className="num">Delta</th>
              </tr>
            </thead>
            <tbody>
              {(["fire", "cold", "lightning"] as const).map((el) => {
                const sim = result.w1Simulation![el];
                return (
                  <tr key={el}>
                    <td>{sim.label}</td>
                    <td className="num">
                      {sim.total} / {sim.cap}
                    </td>
                    <td className="num">{sim.r1}</td>
                    <td className="num">
                      {formatNumber(Math.round(sim.before * 10) / 10)} →{" "}
                      {formatNumber(Math.round(sim.after * 10) / 10)}
                    </td>
                    <td className="num">{formatSignedPercent(sim.deltaPct)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          <p className="muted" style={{ margin: "6px 0 0", fontSize: 12 }}>
            Max relative increase: {formatDecimal(result.w1Simulation.maxDeltaPct)}% (
            {result.w1Simulation.worstElement}). This isolates resistance only and excludes
            penetration, conversion, block, debuffs, and Chaos hits.
          </p>
        </div>
      )}

      <div>
        <h3 style={{ fontSize: 13, margin: "0 0 6px" }}>Current baseline defence gaps</h3>
        <table className="data-table">
          <thead>
            <tr>
              <th>Resistance</th>
              <th className="num">Effective / Cap</th>
              <th className="num">Deficit</th>
              <th className="num">Overcap</th>
            </tr>
          </thead>
          <tbody>
            {result.defenceGaps.map((row) => (
              <tr key={row.key}>
                <td>{row.label}</td>
                <td className="num">
                  {row.effective}% / {row.cap}%
                </td>
                <td className="num">{row.deficit > 0 ? `-${row.deficit} pts` : "0 pts"}</td>
                <td className="num">{row.overcap > 0 ? `+${row.overcap} pts` : "0 pts"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <p className="muted" style={{ margin: 0, fontSize: 12 }}>
        Rule version {result.ruleVersion} | Profile rev {state.profileRevision} | Analyzed{" "}
        {formatTimestamp(state.analyzedAt)}. Scores are heuristic ExiLense risk weights, not death
        probabilities. Results clear automatically after 15 minutes or on profile/patch edits.
      </p>
    </section>
  );
}
