import { useState } from "react";
import { computeDefenceGaps, validateProfileInput } from "../../domain/profile";
import {
  MOD_IDS,
  MOD_LABELS,
  RESISTANCE_KEYS,
  type ModId,
  type Profile,
  type ProfileInput,
  type ResistanceKey
} from "../../domain/types";
import { formatNumber, formatTimestamp } from "../../shared/format";
import type { SaveProfilePayload } from "../../shared/ipc";

interface ProfileManagerProps {
  profiles: Profile[];
  activeProfile: Profile | null;
  demoProfile: Profile | null;
  onSelectProfile: (id: string | null) => void;
  onSaveProfile: (payload: SaveProfilePayload) => Promise<void>;
  onDeleteProfile: (id: string) => Promise<void>;
  onLoadDemoProfile: () => void;
}

function emptyDraft(): ProfileInput {
  return {
    name: "",
    life: "",
    energyShield: "",
    armour: "",
    res: {
      fire: { total: "", cap: "" },
      cold: { total: "", cap: "" },
      lightning: { total: "", cap: "" },
      chaos: { total: "", cap: "" }
    },
    usesArmour: false,
    needsCooldown: false,
    usesElementalDamage: false,
    modelSupported: true,
    avoid: []
  };
}

function profileToDraft(profile: Profile): ProfileInput {
  return {
    name: profile.name,
    life: String(profile.life),
    energyShield: profile.energyShield === null ? "" : String(profile.energyShield),
    armour: profile.armour === null ? "" : String(profile.armour),
    res: {
      fire: { total: String(profile.res.fire.total), cap: String(profile.res.fire.cap) },
      cold: { total: String(profile.res.cold.total), cap: String(profile.res.cold.cap) },
      lightning: {
        total: String(profile.res.lightning.total),
        cap: String(profile.res.lightning.cap)
      },
      chaos: { total: String(profile.res.chaos.total), cap: String(profile.res.chaos.cap) }
    },
    usesArmour: profile.usesArmour,
    needsCooldown: profile.needsCooldown,
    usesElementalDamage: profile.usesElementalDamage,
    modelSupported: profile.modelSupported,
    avoid: [...profile.avoid]
  };
}

const RES_LABELS: Record<ResistanceKey, string> = {
  fire: "Fire",
  cold: "Cold",
  lightning: "Lightning",
  chaos: "Chaos"
};

export function ProfileManager({
  profiles,
  activeProfile,
  demoProfile,
  onSelectProfile,
  onSaveProfile,
  onDeleteProfile,
  onLoadDemoProfile
}: ProfileManagerProps) {
  const [formOpen, setFormOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | undefined>(undefined);
  const [draft, setDraft] = useState<ProfileInput>(emptyDraft());
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmDeleteTarget, setConfirmDeleteTarget] = useState<Profile | null>(null);

  const displayedProfile = demoProfile ?? activeProfile;
  const gaps = displayedProfile ? computeDefenceGaps(displayedProfile.res) : [];

  const openCreate = () => {
    setEditingId(undefined);
    setDraft(emptyDraft());
    setErrors({});
    setSaveError(null);
    setFormOpen(true);
  };

  const openEdit = (profile: Profile) => {
    setEditingId(profile.id);
    setDraft(profileToDraft(profile));
    setErrors({});
    setSaveError(null);
    setFormOpen(true);
  };

  const updateResField = (key: ResistanceKey, field: "total" | "cap", value: string) => {
    setDraft((prev) => ({
      ...prev,
      res: {
        ...prev.res,
        [key]: {
          ...prev.res[key],
          [field]: value
        }
      }
    }));
  };

  const toggleAvoid = (modId: ModId) => {
    setDraft((prev) => {
      const exists = prev.avoid.includes(modId);
      return {
        ...prev,
        avoid: exists ? prev.avoid.filter((id) => id !== modId) : [...prev.avoid, modId]
      };
    });
  };

  const handleSubmit = async (evt: React.FormEvent) => {
    evt.preventDefault();
    setSaveError(null);
    const validation = validateProfileInput(
      draft,
      profiles.map((p) => ({ id: p.id, name: p.name })),
      editingId
    );
    if (!validation.valid || !validation.value) {
      setErrors(validation.errors);
      return;
    }
    setErrors({});
    setSaving(true);
    try {
      await onSaveProfile({
        id: editingId,
        ...validation.value
      });
      setFormOpen(false);
    } catch (err) {
      setSaveError(err instanceof Error ? err.message : "Failed to save profile.");
    } finally {
      setSaving(false);
    }
  };

  const handleConfirmDelete = async () => {
    if (!confirmDeleteTarget) {
      return;
    }
    await onDeleteProfile(confirmDeleteTarget.id);
    setConfirmDeleteTarget(null);
  };

  return (
    <div className="stack" style={{ gap: 16 }}>
      <section className="card">
        <div className="row" style={{ justifyContent: "space-between", marginBottom: 12 }}>
          <div>
            <h2 className="card-title" style={{ marginBottom: 2 }}>
              Character Profiles
            </h2>
            <span className="muted">
              Manual hideout stats without temporary buffs. Editing a profile clears active results.
            </span>
          </div>
          <div className="row">
            <button type="button" className="btn btn-sm" onClick={onLoadDemoProfile}>
              Try Demo Profile
            </button>
            <button type="button" className="btn btn-primary btn-sm" onClick={openCreate}>
              New Profile
            </button>
          </div>
        </div>

        <div className="row" style={{ marginBottom: 12 }}>
          <label className="field-label" style={{ minWidth: 260, flex: 1 }}>
            Active profile
            <select
              aria-label="Active profile"
              value={activeProfile?.id ?? ""}
              onChange={(e) => onSelectProfile(e.target.value || null)}
            >
              <option value="">Select a profile...</option>
              {profiles.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name} (rev {profile.revision})
                </option>
              ))}
            </select>
          </label>
          {activeProfile && !demoProfile && (
            <div className="row" style={{ alignSelf: "flex-end" }}>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => openEdit(activeProfile)}
              >
                Edit
              </button>
              <button
                type="button"
                className="btn btn-danger btn-sm"
                onClick={() => setConfirmDeleteTarget(activeProfile)}
              >
                Delete
              </button>
            </div>
          )}
        </div>

        {demoProfile && (
          <div className="banner banner-warn" style={{ marginBottom: 12 }}>
            <span>
              <strong>DEMO profile active:</strong> {demoProfile.name}. Demo profiles are synthetic
              and are never saved to disk or set as your active profile.
            </span>
            <button
              type="button"
              className="btn btn-sm"
              onClick={() => onSelectProfile(activeProfile?.id ?? null)}
            >
              Exit Demo Profile
            </button>
          </div>
        )}

        {displayedProfile ? (
          <div>
            <div className="row" style={{ justifyContent: "space-between", marginBottom: 8 }}>
              <div>
                <strong>{displayedProfile.name}</strong>{" "}
                <span className="muted">
                  Revision {displayedProfile.revision} | Updated{" "}
                  {formatTimestamp(displayedProfile.updatedAt)}
                </span>
              </div>
              <div className="row">
                <span className="pill">Life {formatNumber(displayedProfile.life)}</span>
                <span className="pill">
                  ES{" "}
                  {displayedProfile.energyShield === null
                    ? "Not set"
                    : formatNumber(displayedProfile.energyShield)}
                </span>
                <span className="pill">
                  Armour{" "}
                  {displayedProfile.armour === null
                    ? "Not set"
                    : formatNumber(displayedProfile.armour)}
                </span>
              </div>
            </div>

            <h3 style={{ fontSize: 13, margin: "12px 0 6px" }}>
              Defence Analyzer (sorted by largest deficit)
            </h3>
            <table className="data-table">
              <thead>
                <tr>
                  <th>Resistance</th>
                  <th className="num">Total</th>
                  <th className="num">Cap</th>
                  <th className="num">Effective</th>
                  <th className="num">Deficit</th>
                  <th className="num">Overcap</th>
                </tr>
              </thead>
              <tbody>
                {gaps.map((row) => (
                  <tr key={row.key}>
                    <td>{row.label}</td>
                    <td className="num">{row.total}%</td>
                    <td className="num">{row.cap}%</td>
                    <td className="num">{row.effective}%</td>
                    <td className="num">
                      {row.deficit > 0 ? `-${row.deficit} pts` : "0 pts"}
                    </td>
                    <td className="num">
                      {row.overcap > 0 ? `+${row.overcap} pts` : "0 pts"}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>

            <div className="row" style={{ marginTop: 10 }}>
              <span className="pill">
                Armour reliant: {displayedProfile.usesArmour ? "Yes" : "No"}
              </span>
              <span className="pill">
                Cooldown dependent: {displayedProfile.needsCooldown ? "Yes" : "No"}
              </span>
              <span className="pill">
                Elemental damage build: {displayedProfile.usesElementalDamage ? "Yes" : "No"}
              </span>
              <span className={displayedProfile.modelSupported ? "pill pill-ok" : "pill pill-warn"}>
                {displayedProfile.modelSupported
                  ? "Standard resistance model"
                  : "Outside model (REVIEW)"}
              </span>
            </div>
          </div>
        ) : (
          <p className="muted" style={{ margin: 0 }}>
            No profile selected. Create a profile or click Try Demo Profile to preview Waystone
            analysis.
          </p>
        )}
      </section>

      {formOpen && (
        <section className="card" aria-label={editingId ? "Edit profile form" : "New profile form"}>
          <h2 className="card-title">{editingId ? "Edit Profile" : "Create Profile"}</h2>
          <form className="stack" onSubmit={handleSubmit} noValidate>
            <label className="field-label">
              Profile name (1-48 characters, unique)
              <input
                type="text"
                value={draft.name}
                onChange={(e) => setDraft((prev) => ({ ...prev, name: e.target.value }))}
              />
              {errors.name && <span className="field-error">{errors.name}</span>}
            </label>

            <div className="field-grid-3">
              <label className="field-label">
                Life (required, 1-10,000,000)
                <input
                  type="text"
                  inputMode="numeric"
                  value={draft.life ?? ""}
                  onChange={(e) => setDraft((prev) => ({ ...prev, life: e.target.value }))}
                />
                {errors.life && <span className="field-error">{errors.life}</span>}
              </label>

              <label className="field-label">
                Energy Shield (optional, blank ≠ 0)
                <input
                  type="text"
                  inputMode="numeric"
                  placeholder="Blank = not set"
                  value={draft.energyShield ?? ""}
                  onChange={(e) => setDraft((prev) => ({ ...prev, energyShield: e.target.value }))}
                />
                {errors.energyShield && <span className="field-error">{errors.energyShield}</span>}
              </label>

              <label className="field-label">
                Armour (optional, blank ≠ 0)
                <input
                  type="text"
                  inputMode="numeric"
                  placeholder="Blank = not set"
                  value={draft.armour ?? ""}
                  onChange={(e) => setDraft((prev) => ({ ...prev, armour: e.target.value }))}
                />
                {errors.armour && <span className="field-error">{errors.armour}</span>}
              </label>
            </div>

            <div>
              <span className="muted" style={{ display: "block", marginBottom: 6 }}>
                Resistances (whole percentage points; total -200..500, cap 1..90; never auto-filled)
              </span>
              <div className="field-grid-4">
                {RESISTANCE_KEYS.map((key) => (
                  <div key={key} className="stack" style={{ gap: 6 }}>
                    <strong style={{ fontSize: 12 }}>{RES_LABELS[key]}</strong>
                    <label className="field-label">
                      Total %
                      <input
                        type="text"
                        inputMode="text"
                        value={draft.res[key].total ?? ""}
                        onChange={(e) => updateResField(key, "total", e.target.value)}
                      />
                      {errors[`res.${key}.total`] && (
                        <span className="field-error">{errors[`res.${key}.total`]}</span>
                      )}
                    </label>
                    <label className="field-label">
                      Cap %
                      <input
                        type="text"
                        inputMode="numeric"
                        value={draft.res[key].cap ?? ""}
                        onChange={(e) => updateResField(key, "cap", e.target.value)}
                      />
                      {errors[`res.${key}.cap`] && (
                        <span className="field-error">{errors[`res.${key}.cap`]}</span>
                      )}
                    </label>
                  </div>
                ))}
              </div>
            </div>

            <div className="stack" style={{ gap: 6 }}>
              <strong style={{ fontSize: 12 }}>Build dependencies</strong>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={Boolean(draft.usesArmour)}
                  onChange={(e) => setDraft((prev) => ({ ...prev, usesArmour: e.target.checked }))}
                />
                Build relies on Armour mitigation (W6)
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={Boolean(draft.needsCooldown)}
                  onChange={(e) =>
                    setDraft((prev) => ({ ...prev, needsCooldown: e.target.checked }))
                  }
                />
                Build depends on Cooldown Recovery Rate (W7)
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={Boolean(draft.usesElementalDamage)}
                  onChange={(e) =>
                    setDraft((prev) => ({ ...prev, usesElementalDamage: e.target.checked }))
                  }
                />
                Build relies on Elemental Damage (W8 clear-speed penalty)
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={Boolean(draft.modelSupported)}
                  onChange={(e) =>
                    setDraft((prev) => ({ ...prev, modelSupported: e.target.checked }))
                  }
                />
                Standard resistance model (uncheck if build uses immunity/conversion outside model)
              </label>
            </div>

            <div className="stack" style={{ gap: 6 }}>
              <strong style={{ fontSize: 12 }}>Avoid list (marks complete runs as AVOID)</strong>
              <div className="avoid-grid">
                {MOD_IDS.map((modId) => (
                  <label key={modId} className="checkbox-row">
                    <input
                      type="checkbox"
                      checked={draft.avoid.includes(modId)}
                      onChange={() => toggleAvoid(modId)}
                    />
                    <span>
                      <strong>{modId}</strong>: {MOD_LABELS[modId]}
                    </span>
                  </label>
                ))}
              </div>
              {errors.avoid && <span className="field-error">{errors.avoid}</span>}
            </div>

            {saveError && <div className="banner banner-danger">{saveError}</div>}

            <div className="row">
              <button type="submit" className="btn btn-primary" disabled={saving}>
                {saving ? "Saving..." : editingId ? "Save Changes" : "Create Profile"}
              </button>
              <button type="button" className="btn" onClick={() => setFormOpen(false)}>
                Cancel
              </button>
            </div>
          </form>
        </section>
      )}

      {confirmDeleteTarget && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label="Delete profile">
          <div className="modal-card stack">
            <h2 className="card-title" style={{ margin: 0 }}>
              Delete Profile?
            </h2>
            <p className="muted" style={{ margin: 0 }}>
              Remove <strong>{confirmDeleteTarget.name}</strong> from local storage? This action
              cannot be undone. If active, ExiLense returns to profile selection.
            </p>
            <div className="row">
              <button type="button" className="btn btn-danger" onClick={handleConfirmDelete}>
                Confirm Delete
              </button>
              <button type="button" className="btn" onClick={() => setConfirmDeleteTarget(null)}>
                Cancel
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
