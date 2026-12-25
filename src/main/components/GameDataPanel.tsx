import { useEffect, useMemo, useState } from "react";
import { formatNumber, formatTimestamp } from "../../shared/format";
import {
  getPatchChangelog,
  listGameDataHistory,
  listGameDataSnapshots,
  listGameDataWaystoneMods,
  listPatchChangelogs,
  reloadGameData,
  searchGameDataCatalog,
  type CatalogItemRecord,
  type GameDataSummaryResponse,
  type HistoryEventRecord,
  type PatchChangelogDetail,
  type PatchChangelogItemRecord,
  type PatchChangelogSummary,
  type SnapshotRecord,
  type WaystoneModRecord
} from "../../shared/ipc";

type GameDataSection = "changelogs" | "history" | "waystone-mods" | "catalog";

interface GameDataPanelProps {
  summary: GameDataSummaryResponse | null;
  onSummaryChange: (summary: GameDataSummaryResponse) => void;
}

const ENTITY_TYPE_LABELS: Record<string, string> = {
  unique: "Unique",
  base_item: "Base Item",
  skill_gem: "Skill Gem",
  mod: "Mod",
  buff: "Buff",
  item_class: "Item Class"
};

function formatEntityType(entityType: string): string {
  return ENTITY_TYPE_LABELS[entityType] ?? entityType;
}

function formatVersionSpan(first: string, last: string): string {
  return first === last ? first : `${first}..${last}`;
}

function formatCompactValue(value: unknown): string {
  if (value === null || value === undefined) {
    return "none";
  }
  if (typeof value === "string") {
    return value.length > 72 ? `${value.slice(0, 69)}...` : value;
  }
  if (typeof value === "number" || typeof value === "boolean") {
    return String(value);
  }
  if (Array.isArray(value)) {
    const rendered = value.map((item) => formatCompactValue(item)).join(", ");
    return rendered.length > 96 ? `[${value.length} items]` : `[${rendered}]`;
  }
  if (typeof value === "object") {
    const entries = Object.entries(value as Record<string, unknown>);
    const rendered = entries
      .slice(0, 3)
      .map(([k, v]) => `${k}=${formatCompactValue(v)}`)
      .join(", ");
    return entries.length > 3 ? `${rendered}, ...` : rendered;
  }
  return String(value);
}

function formatHistoryDiff(changeType: string, diff: Record<string, unknown>): string {
  if (changeType === "added") {
    const prefix = diff.reappeared === true ? "Reappeared: " : "Added: ";
    return `${prefix}${formatCompactValue(diff.after)}`;
  }
  if (changeType === "removed") {
    return `Removed: ${formatCompactValue(diff.before)}`;
  }
  const fields = Object.entries(diff);
  if (fields.length === 0) {
    return "Updated";
  }
  return fields
    .slice(0, 4)
    .map(([field, raw]) => {
      if (raw && typeof raw === "object" && "before" in raw && "after" in raw) {
        const pair = raw as { before: unknown; after: unknown };
        return `${field}: ${formatCompactValue(pair.before)} -> ${formatCompactValue(pair.after)}`;
      }
      return `${field}: ${formatCompactValue(raw)}`;
    })
    .join(" | ");
}

function formatSnapshotChanges(summary: Record<string, unknown>): string {
  if (summary.isInitialBaseline === true) {
    return "Initial baseline";
  }
  const changes = summary.changes as
    | { added?: number; modified?: number; removed?: number }
    | undefined;
  if (!changes || typeof changes !== "object") {
    return "-";
  }
  const added = typeof changes.added === "number" ? changes.added : 0;
  const modified = typeof changes.modified === "number" ? changes.modified : 0;
  const removed = typeof changes.removed === "number" ? changes.removed : 0;
  return `+${formatNumber(added)} / ~${formatNumber(modified)} / -${formatNumber(removed)}`;
}

function groupChangelogItems(
  items: PatchChangelogItemRecord[]
): Array<{ section: string; items: PatchChangelogItemRecord[] }> {
  const grouped = new Map<string, PatchChangelogItemRecord[]>();
  for (const item of items) {
    const key = item.section || "General";
    const list = grouped.get(key);
    if (list) {
      list.push(item);
    } else {
      grouped.set(key, [item]);
    }
  }
  return Array.from(grouped.entries()).map(([section, sectionItems]) => ({
    section,
    items: sectionItems
  }));
}

function changePillClass(changeType: string): string {
  if (changeType === "added") {
    return "pill pill-ok";
  }
  if (changeType === "removed") {
    return "pill pill-danger";
  }
  return "pill pill-warn";
}

export function GameDataPanel({ summary, onSummaryChange }: GameDataPanelProps) {
  const [section, setSection] = useState<GameDataSection>("changelogs");
  const [reloading, setReloading] = useState(false);
  const [reloadSeq, setReloadSeq] = useState(0);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [changelogs, setChangelogs] = useState<PatchChangelogSummary[]>([]);
  const [selectedPatch, setSelectedPatch] = useState<string | null>(null);
  const [patchDetail, setPatchDetail] = useState<PatchChangelogDetail | null>(null);

  const [snapshots, setSnapshots] = useState<SnapshotRecord[]>([]);
  const [historyVersion, setHistoryVersion] = useState("");
  const [historyEntityType, setHistoryEntityType] = useState("");
  const [historyChangeType, setHistoryChangeType] = useState("");
  const [historyEvents, setHistoryEvents] = useState<HistoryEventRecord[]>([]);

  const [waystoneSearch, setWaystoneSearch] = useState("");
  const [waystoneMods, setWaystoneMods] = useState<WaystoneModRecord[]>([]);

  const [catalogEntityType, setCatalogEntityType] = useState("");
  const [catalogQuery, setCatalogQuery] = useState("");
  const [catalogItems, setCatalogItems] = useState<CatalogItemRecord[]>([]);

  const available = Boolean(summary?.available && summary.status);
  const status = summary?.status ?? null;

  const handleReload = async () => {
    setReloading(true);
    setLoadError(null);
    try {
      const next = await reloadGameData();
      onSummaryChange(next);
      setPatchDetail(null);
      setReloadSeq((seq) => seq + 1);
    } catch (err) {
      setLoadError(err instanceof Error ? err.message : "Failed to reload local gamedata.db.");
    } finally {
      setReloading(false);
    }
  };

  useEffect(() => {
    if (!available || section !== "changelogs") {
      return;
    }
    let active = true;
    setLoadError(null);
    void listPatchChangelogs()
      .then((list) => {
        if (!active) {
          return;
        }
        setChangelogs(list);
        setSelectedPatch((prev) => {
          if (prev && list.some((p) => p.patchVersion === prev)) {
            return prev;
          }
          return list[0]?.patchVersion ?? null;
        });
      })
      .catch((err) => {
        if (active) {
          setLoadError(err instanceof Error ? err.message : "Failed to load patch changelogs.");
        }
      });
    return () => {
      active = false;
    };
  }, [available, section, reloadSeq]);

  useEffect(() => {
    if (!available || section !== "changelogs" || !selectedPatch) {
      return;
    }
    let active = true;
    setLoadError(null);
    void getPatchChangelog(selectedPatch)
      .then((detail) => {
        if (active) {
          setPatchDetail(detail);
        }
      })
      .catch((err) => {
        if (active) {
          setLoadError(err instanceof Error ? err.message : "Failed to load patch detail.");
        }
      });
    return () => {
      active = false;
    };
  }, [available, section, selectedPatch, reloadSeq]);

  useEffect(() => {
    if (!available || section !== "history") {
      return;
    }
    let active = true;
    setLoadError(null);
    void listGameDataSnapshots()
      .then((list) => {
        if (active) {
          setSnapshots(list);
        }
      })
      .catch((err) => {
        if (active) {
          setLoadError(err instanceof Error ? err.message : "Failed to load snapshots.");
        }
      });
    return () => {
      active = false;
    };
  }, [available, section, reloadSeq]);

  useEffect(() => {
    if (!available || section !== "history") {
      return;
    }
    let active = true;
    setLoadError(null);
    void listGameDataHistory({
      gameVersion: historyVersion || undefined,
      entityType: historyEntityType || undefined,
      changeType: historyChangeType || undefined,
      limit: 100
    })
      .then((events) => {
        if (active) {
          setHistoryEvents(events);
        }
      })
      .catch((err) => {
        if (active) {
          setLoadError(err instanceof Error ? err.message : "Failed to load history events.");
        }
      });
    return () => {
      active = false;
    };
  }, [available, section, historyVersion, historyEntityType, historyChangeType, reloadSeq]);

  useEffect(() => {
    if (!available || section !== "waystone-mods") {
      return;
    }
    let active = true;
    setLoadError(null);
    void listGameDataWaystoneMods({
      search: waystoneSearch || undefined,
      limit: 200
    })
      .then((mods) => {
        if (active) {
          setWaystoneMods(mods);
        }
      })
      .catch((err) => {
        if (active) {
          setLoadError(err instanceof Error ? err.message : "Failed to load waystone mods.");
        }
      });
    return () => {
      active = false;
    };
  }, [available, section, waystoneSearch, reloadSeq]);

  useEffect(() => {
    if (!available || section !== "catalog") {
      return;
    }
    let active = true;
    setLoadError(null);
    void searchGameDataCatalog({
      entityType: catalogEntityType || undefined,
      query: catalogQuery || undefined,
      limit: 100
    })
      .then((items) => {
        if (active) {
          setCatalogItems(items);
        }
      })
      .catch((err) => {
        if (active) {
          setLoadError(err instanceof Error ? err.message : "Failed to search game catalog.");
        }
      });
    return () => {
      active = false;
    };
  }, [available, section, catalogEntityType, catalogQuery, reloadSeq]);

  const groupedPatchItems = useMemo(
    () => (patchDetail ? groupChangelogItems(patchDetail.items) : []),
    [patchDetail]
  );

  const distinctVersions = useMemo(
    () => Array.from(new Set(snapshots.map((s) => s.gameVersion))),
    [snapshots]
  );

  return (
    <div className="stack" style={{ gap: 16 }}>
      <section className="card stack" aria-label="Local game data summary">
        <div className="row" style={{ justifyContent: "space-between" }}>
          <div className="row">
            <h2 className="card-title" style={{ margin: 0 }}>
              Local PoE 2 Game Data & Patches
            </h2>
            {available && status?.gameVersion ? (
              <span className="pill pill-ok">PoE 2 {status.gameVersion}</span>
            ) : (
              <span className="pill pill-warn">DB Unavailable</span>
            )}
            {available && status?.sourceCommit && (
              <span className="pill">Commit {status.sourceCommit.slice(0, 7)}</span>
            )}
          </div>
          <button
            type="button"
            className="btn btn-sm"
            disabled={reloading}
            onClick={() => void handleReload()}
          >
            {reloading ? "Reloading..." : "Reload Local DB"}
          </button>
        </div>

        {available && status ? (
          <>
            <div className="gd-meta-row muted">
              <span>Source: {status.sourceRepo ?? "repoe-fork/poe2"}</span>
              <span>Synced: {formatTimestamp(status.lastSyncedAt ?? undefined)}</span>
              {summary?.dbPath && (
                <span>
                  Path: <code className="inline-code selectable-code">{summary.dbPath}</code>
                </span>
              )}
            </div>

            <div className="gd-stat-grid">
              <div className="gd-stat-box">
                <span className="gd-stat-label">Waystone Mods</span>
                <span className="gd-stat-value">{formatNumber(status.activeWaystoneMods)}</span>
              </div>
              <div className="gd-stat-box">
                <span className="gd-stat-label">Base Items</span>
                <span className="gd-stat-value">{formatNumber(status.activeBaseItems)}</span>
              </div>
              <div className="gd-stat-box">
                <span className="gd-stat-label">Uniques</span>
                <span className="gd-stat-value">{formatNumber(status.activeUniques)}</span>
              </div>
              <div className="gd-stat-box">
                <span className="gd-stat-label">Skill Gems</span>
                <span className="gd-stat-value">{formatNumber(status.activeSkillGems)}</span>
              </div>
              <div className="gd-stat-box">
                <span className="gd-stat-label">Buffs</span>
                <span className="gd-stat-value">{formatNumber(status.activeBuffs)}</span>
              </div>
              <div className="gd-stat-box">
                <span className="gd-stat-label">Snapshots</span>
                <span className="gd-stat-value">{formatNumber(status.snapshotCount)}</span>
              </div>
              <div className="gd-stat-box">
                <span className="gd-stat-label">Changelogs</span>
                <span className="gd-stat-value">{formatNumber(status.changelogCount)}</span>
              </div>
              <div className="gd-stat-box">
                <span className="gd-stat-label">History Events</span>
                <span className="gd-stat-value">{formatNumber(status.historyEventCount)}</span>
              </div>
            </div>
          </>
        ) : (
          <div className="stack">
            <div className="banner banner-warn" role="status">
              <span>
                {summary?.error ??
                  "No local gamedata.db loaded. Sync the offline database first."}
              </span>
            </div>
            <p className="muted" style={{ margin: 0 }}>
              ExiLense stays offline while running (G04). Run{" "}
              <code className="inline-code selectable-code">bun run gamedata:sync</code> in a
              terminal to populate <code className="inline-code">data/gamedata.db</code> from
              RePoE PoE 2 snapshots and GGG/PoE2Wiki patch changelogs, then click{" "}
              <strong>Reload Local DB</strong>.
            </p>
          </div>
        )}

        {loadError && (
          <div className="banner banner-danger" role="alert">
            <span>{loadError}</span>
          </div>
        )}
      </section>

      {available && (
        <>
          <div className="row gd-subnav" role="group" aria-label="Game data views">
            {(
              [
                ["changelogs", "Patch Changelogs"],
                ["history", "Historical Changes"],
                ["waystone-mods", "Waystone Mods"],
                ["catalog", "Items & Catalog"]
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={section === id ? "btn btn-primary btn-sm" : "btn btn-sm"}
                aria-pressed={section === id}
                onClick={() => setSection(id)}
              >
                {label}
              </button>
            ))}
          </div>

          {section === "changelogs" && (
            <div className="gd-split">
              <section className="card stack" aria-label="Synced patch changelogs">
                <div className="row" style={{ justifyContent: "space-between" }}>
                  <h3 className="card-title" style={{ margin: 0 }}>
                    Synced Patches
                  </h3>
                  <span className="pill">{formatNumber(changelogs.length)}</span>
                </div>
                {changelogs.length === 0 ? (
                  <p className="muted" style={{ margin: 0 }}>
                    No patch changelogs stored in this database.
                  </p>
                ) : (
                  <div className="gd-patch-list">
                    {changelogs.map((patch) => (
                      <button
                        key={patch.patchVersion}
                        type="button"
                        className={
                          selectedPatch === patch.patchVersion
                            ? "gd-patch-btn gd-patch-btn-active"
                            : "gd-patch-btn"
                        }
                        aria-pressed={selectedPatch === patch.patchVersion}
                        onClick={() => setSelectedPatch(patch.patchVersion)}
                      >
                        <div className="row" style={{ justifyContent: "space-between" }}>
                          <strong>Patch {patch.patchVersion}</strong>
                          <span className="pill">{patch.source}</span>
                        </div>
                        <span className="muted">
                          {patch.releasedAt ?? "Date unavailable"}
                        </span>
                        <span className="muted gd-patch-counts">
                          {formatNumber(patch.itemCount)} items ·{" "}
                          {formatNumber(patch.revisionCount)} rev
                        </span>
                      </button>
                    ))}
                  </div>
                )}
              </section>

              <section className="card stack" aria-label="Patch changelog detail">
                {patchDetail ? (
                  <>
                    <div className="row" style={{ justifyContent: "space-between" }}>
                      <div>
                        <h3 className="card-title" style={{ margin: 0 }}>
                          {patchDetail.summary.title}
                        </h3>
                        <p className="muted" style={{ margin: "2px 0 0" }}>
                          Version {patchDetail.summary.patchVersion} ·{" "}
                          {patchDetail.summary.releasedAt ?? "Date unavailable"} · Source{" "}
                          {patchDetail.summary.source}
                        </p>
                      </div>
                      <span className="pill">
                        {formatNumber(patchDetail.revisions.length)}{" "}
                        {patchDetail.revisions.length === 1 ? "revision" : "revisions"}
                      </span>
                    </div>

                    <div className="gd-source-line muted">
                      <span>Source URL (plain text):</span>{" "}
                      <code className="inline-code selectable-code">
                        {patchDetail.summary.sourceUrl}
                      </code>
                    </div>

                    {patchDetail.revisions.length > 0 && (
                      <div className="gd-revision-box muted">
                        <strong>Revision history:</strong>{" "}
                        {patchDetail.revisions
                          .map(
                            (rev, idx) =>
                              `#${idx + 1} (${rev.contentHash.slice(0, 8)}, ${formatTimestamp(rev.recordedAt)})`
                          )
                          .join(" · ")}
                      </div>
                    )}

                    {groupedPatchItems.length > 0 ? (
                      <div className="stack" style={{ gap: 12 }}>
                        {groupedPatchItems.map((group) => (
                          <div key={group.section} className="stack" style={{ gap: 6 }}>
                            <h4 className="gd-section-heading">{group.section}</h4>
                            <ul className="gd-item-list">
                              {group.items.map((item) => (
                                <li key={item.id} className="gd-item-row">
                                  <span>{item.entryText}</span>
                                  {item.linkedEntityType && (
                                    <span className="pill gd-entity-pill">
                                      {formatEntityType(item.linkedEntityType)}
                                      {item.linkedEntityId ? `: ${item.linkedEntityId}` : ""}
                                    </span>
                                  )}
                                </li>
                              ))}
                            </ul>
                          </div>
                        ))}
                      </div>
                    ) : (
                      <pre className="gd-markdown-pre">{patchDetail.bodyMarkdown}</pre>
                    )}
                  </>
                ) : (
                  <p className="muted" style={{ margin: 0 }}>
                    Select a synced patch on the left to inspect its structured notes and linked
                    database entities.
                  </p>
                )}
              </section>
            </div>
          )}

          {section === "history" && (
            <div className="stack" style={{ gap: 16 }}>
              <section className="card stack" aria-label="Synced data snapshots">
                <div className="row" style={{ justifyContent: "space-between" }}>
                  <h3 className="card-title" style={{ margin: 0 }}>
                    Synced Snapshots Timeline
                  </h3>
                  <span className="pill">{formatNumber(snapshots.length)} snapshots</span>
                </div>
                {snapshots.length === 0 ? (
                  <p className="muted" style={{ margin: 0 }}>
                    No snapshots recorded yet.
                  </p>
                ) : (
                  <table className="data-table">
                    <thead>
                      <tr>
                        <th>ID</th>
                        <th>Game Version</th>
                        <th>Commit</th>
                        <th>Synced</th>
                        <th>Changes</th>
                      </tr>
                    </thead>
                    <tbody>
                      {snapshots.map((snap) => (
                        <tr key={snap.id}>
                          <td>#{snap.id}</td>
                          <td>{snap.gameVersion}</td>
                          <td>
                            <code className="inline-code">{snap.sourceCommit.slice(0, 7)}</code>
                          </td>
                          <td>{formatTimestamp(snap.syncedAt)}</td>
                          <td>{formatSnapshotChanges(snap.summary)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </section>

              <section className="card stack" aria-label="Historical entity changes">
                <div className="row" style={{ justifyContent: "space-between" }}>
                  <h3 className="card-title" style={{ margin: 0 }}>
                    Entity History Diffs
                  </h3>
                  <span className="pill">{formatNumber(historyEvents.length)} shown</span>
                </div>

                <div className="field-grid-3">
                  <label className="field-label">
                    Game version
                    <select
                      aria-label="History game version"
                      value={historyVersion}
                      onChange={(e) => setHistoryVersion(e.target.value)}
                    >
                      <option value="">All versions</option>
                      {distinctVersions.map((ver) => (
                        <option key={ver} value={ver}>
                          {ver}
                        </option>
                      ))}
                    </select>
                  </label>

                  <label className="field-label">
                    Entity type
                    <select
                      aria-label="History entity type"
                      value={historyEntityType}
                      onChange={(e) => setHistoryEntityType(e.target.value)}
                    >
                      <option value="">All entity types</option>
                      <option value="unique">Uniques</option>
                      <option value="base_item">Base Items</option>
                      <option value="skill_gem">Skill Gems</option>
                      <option value="mod">Mods</option>
                      <option value="buff">Buffs</option>
                      <option value="item_class">Item Classes</option>
                    </select>
                  </label>

                  <label className="field-label">
                    Change type
                    <select
                      aria-label="History change type"
                      value={historyChangeType}
                      onChange={(e) => setHistoryChangeType(e.target.value)}
                    >
                      <option value="">All changes</option>
                      <option value="added">Added</option>
                      <option value="modified">Modified</option>
                      <option value="removed">Removed</option>
                    </select>
                  </label>
                </div>

                {historyEvents.length === 0 ? (
                  <p className="muted" style={{ margin: 0 }}>
                    No historical entity changes match the selected filters.
                  </p>
                ) : (
                  <table className="data-table">
                    <thead>
                      <tr>
                        <th>Version</th>
                        <th>Entity</th>
                        <th>Type</th>
                        <th>Change</th>
                        <th>Diff Summary</th>
                      </tr>
                    </thead>
                    <tbody>
                      {historyEvents.map((evt) => (
                        <tr key={evt.id}>
                          <td>{evt.gameVersion}</td>
                          <td>
                            <div>{evt.entityName}</div>
                            <code className="inline-code gd-subid">{evt.entityId}</code>
                          </td>
                          <td>{formatEntityType(evt.entityType)}</td>
                          <td>
                            <span className={changePillClass(evt.changeType)}>
                              {evt.changeType}
                            </span>
                          </td>
                          <td className="gd-diff-cell">
                            {formatHistoryDiff(evt.changeType, evt.diff)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </section>
            </div>
          )}

          {section === "waystone-mods" && (
            <section className="card stack" aria-label="Waystone modifiers database">
              <div className="row" style={{ justifyContent: "space-between" }}>
                <h3 className="card-title" style={{ margin: 0 }}>
                  Waystone Modifiers
                </h3>
                <span className="pill">{formatNumber(waystoneMods.length)} shown</span>
              </div>

              <label className="field-label">
                Filter waystone modifiers
                <input
                  type="text"
                  aria-label="Search waystone mods"
                  placeholder="Search by mod name, ID, prefix/suffix, or stat text..."
                  value={waystoneSearch}
                  onChange={(e) => setWaystoneSearch(e.target.value)}
                />
              </label>

              {waystoneMods.length === 0 ? (
                <p className="muted" style={{ margin: 0 }}>
                  No waystone modifiers match this search.
                </p>
              ) : (
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>Mod</th>
                      <th>Type</th>
                      <th className="num">Req Lvl</th>
                      <th>Stat Ranges</th>
                      <th>Versions</th>
                    </tr>
                  </thead>
                  <tbody>
                    {waystoneMods.map((mod) => (
                      <tr key={mod.id}>
                        <td>
                          <div>{mod.name || mod.id}</div>
                          {mod.name && mod.name !== mod.id && (
                            <code className="inline-code gd-subid">{mod.id}</code>
                          )}
                        </td>
                        <td>
                          <span className="pill">{mod.generationType}</span>
                        </td>
                        <td className="num">{mod.requiredLevel}</td>
                        <td>
                          <div className="stack" style={{ gap: 4 }}>
                            {mod.stats.map((stat, idx) => (
                              <div key={`${mod.id}-${stat.statId}-${idx}`} className="gd-stat-line">
                                <span className="gd-range-tag">
                                  {stat.min === stat.max ? `${stat.min}` : `${stat.min}..${stat.max}`}
                                </span>{" "}
                                <span>{stat.templatePlain ?? stat.statId}</span>
                              </div>
                            ))}
                          </div>
                        </td>
                        <td>{formatVersionSpan(mod.firstSeenVersion, mod.lastSeenVersion)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </section>
          )}

          {section === "catalog" && (
            <section className="card stack" aria-label="Game items and catalog">
              <div className="row" style={{ justifyContent: "space-between" }}>
                <h3 className="card-title" style={{ margin: 0 }}>
                  Items & Catalog Search
                </h3>
                <span className="pill">{formatNumber(catalogItems.length)} shown</span>
              </div>

              <div className="field-grid-2">
                <label className="field-label">
                  Entity type
                  <select
                    aria-label="Catalog entity type"
                    value={catalogEntityType}
                    onChange={(e) => setCatalogEntityType(e.target.value)}
                  >
                    <option value="">All</option>
                    <option value="unique">Uniques</option>
                    <option value="base_item">Base Items</option>
                    <option value="skill_gem">Skill Gems</option>
                    <option value="mod">Mods</option>
                    <option value="buff">Buffs</option>
                    <option value="item_class">Item Classes</option>
                  </select>
                </label>

                <label className="field-label">
                  Search name, ID, or category
                  <input
                    type="text"
                    aria-label="Search game catalog"
                    placeholder="e.g. Astramentis, Waystone, Spark..."
                    value={catalogQuery}
                    onChange={(e) => setCatalogQuery(e.target.value)}
                  />
                </label>
              </div>

              {catalogItems.length === 0 ? (
                <p className="muted" style={{ margin: 0 }}>
                  No catalog entries match this search.
                </p>
              ) : (
                <table className="data-table">
                  <thead>
                    <tr>
                      <th>Name</th>
                      <th>Type</th>
                      <th>Category</th>
                      <th>Summary</th>
                      <th>Versions</th>
                    </tr>
                  </thead>
                  <tbody>
                    {catalogItems.map((item) => (
                      <tr key={`${item.entityType}:${item.id}`}>
                        <td>
                          <div>{item.name}</div>
                          {item.name !== item.id && (
                            <code className="inline-code gd-subid">{item.id}</code>
                          )}
                        </td>
                        <td>
                          <span className="pill">{formatEntityType(item.entityType)}</span>
                        </td>
                        <td>{item.category}</td>
                        <td>{item.summary}</td>
                        <td>{formatVersionSpan(item.firstSeenVersion, item.lastSeenVersion)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </section>
          )}
        </>
      )}
    </div>
  );
}
