import { useState } from "react";
import { Check, FolderOpen, Loader2, SlidersHorizontal } from "lucide-react";
import type { OrgSettings } from "../../lib/api/apiOrg";
import { CustomSelect, type CustomSelectOption } from "../CustomSelect";
import { pickFolderFromSystem } from "../center/helpers";

const CONTEXT_OPTIONS: readonly CustomSelectOption[] = [
  { value: "64000", label: "64k tokens" },
  { value: "128000", label: "128k tokens" },
  { value: "200000", label: "200k tokens" },
  { value: "300000", label: "300k tokens" },
  { value: "450000", label: "450k tokens" },
  { value: "600000", label: "600k tokens" },
  { value: "1000000", label: "1M tokens" },
];

export function OrgSettingsTab({
  settings,
  saving,
  savedAt,
  error,
  onUpdate,
}: {
  readonly settings: OrgSettings;
  readonly saving: boolean;
  readonly savedAt: number | null;
  readonly error: string | null;
  readonly onUpdate: (next: OrgSettings) => void;
}) {
  const [pickerNote, setPickerNote] = useState<string | null>(null);

  function handleBrowseFolder() {
    setPickerNote(null);
    void pickFolderFromSystem(
      (picked) => onUpdate({ ...settings, defaultWorkspacePath: picked }),
      () => setPickerNote("Folder picker unavailable here — enter a folder path manually."),
    );
  }

  const safeSeg = settings.defaultWorkspaceName
    .trim()
    .replace(/[^a-zA-Z0-9_\s.-]+/g, "")
    .replace(/[\s.]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 64);

  const resolvedPreview = settings.defaultWorkspacePath.trim()
    ? safeSeg
      ? `${settings.defaultWorkspacePath.trim().replace(/[\\/]+$/, "")}\\${safeSeg}\\`
      : settings.defaultWorkspacePath.trim()
    : "";

  return (
    <div className="zbOrgTabPane">
      <section className="zbOrgSettingsCard" aria-label="My Org settings">
        <div className="zbOrgConnHead">
          <div>
            <h3 className="zbCardTitle" style={{ margin: 0, display: "flex", alignItems: "center", gap: 7 }}>
              <SlidersHorizontal size={14} style={{ color: "var(--accent)" }} />
              My Org Settings
            </h3>
          </div>
          {saving ? (
            <span className="zbOrgSaveStatus zbOrgSaveStatus--saving">
              <Loader2 size={11} className="zbOrgSpin" />
              Saving…
            </span>
          ) : savedAt ? (
            <span className="zbOrgSaveStatus zbOrgSaveStatus--saved">
              <Check size={11} />
              Saved
            </span>
          ) : null}
        </div>

        {error ? <div className="zbOrgBriefError">{error}</div> : null}

        <div className="zbField">
          <label className="zbLabel" htmlFor="org-workspace-name">
            Workspace name
          </label>
          <input
            id="org-workspace-name"
            className="zbInput"
            maxLength={120}
            value={settings.defaultWorkspaceName}
            onChange={(e) =>
              onUpdate({ ...settings, defaultWorkspaceName: e.target.value })
            }
            placeholder="e.g. Acme Operations"
          />
        </div>

        <div className="zbField">
          <label className="zbLabel" htmlFor="org-default-folder">
            Default folder
          </label>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <input
              id="org-default-folder"
              className="zbInput"
              style={{ flex: 1, fontFamily: "var(--font-mono)", fontSize: 12.5 }}
              value={settings.defaultWorkspacePath}
              onChange={(e) =>
                onUpdate({ ...settings, defaultWorkspacePath: e.target.value })
              }
              placeholder="Select or enter a folder path…"
            />
            <button type="button" className="zbBtn" onClick={handleBrowseFolder}>
              <FolderOpen size={14} />
              <span>Browse</span>
            </button>
          </div>
          {pickerNote ? (
            <div className="zbMuted" style={{ fontSize: 11.5, marginTop: 4 }}>
              {pickerNote}
            </div>
          ) : resolvedPreview ? (
            <div className="zbMuted" style={{ fontSize: 11.5, marginTop: 4, fontFamily: "var(--font-mono)" }}>
              {resolvedPreview}
            </div>
          ) : null}
        </div>

        <div className="zbField" style={{ maxWidth: 320 }}>
          <span className="zbLabel">Default context setup</span>
          <CustomSelect
            block
            ariaLabel="Default context setup"
            value={String(settings.compactSizeTokens)}
            options={CONTEXT_OPTIONS}
            onChange={(v) =>
              onUpdate({ ...settings, compactSizeTokens: Number(v) || 450_000 })
            }
          />
        </div>

        <div className="zbOrgSettingsToggleRow">
          <div style={{ fontSize: 13, fontWeight: 500, color: "var(--ink)" }}>
            Auto-approve: Recruit new employee
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.autoApproveRecruit}
            aria-label="Auto-approve recruiting new employees"
            className={`zbSwitch${settings.autoApproveRecruit ? " zbSwitch--on" : ""}`}
            onClick={() =>
              onUpdate({
                ...settings,
                autoApproveRecruit: !settings.autoApproveRecruit,
              })
            }
          >
            <span className="zbSwitchThumb" />
          </button>
        </div>

        <div className="zbOrgSettingsToggleRow">
          <div style={{ fontSize: 13, fontWeight: 500, color: "var(--ink)" }}>
            Auto-approve: Fire employee
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.autoApproveFire}
            aria-label="Auto-approve firing employees"
            className={`zbSwitch${settings.autoApproveFire ? " zbSwitch--on" : ""}`}
            onClick={() =>
              onUpdate({
                ...settings,
                autoApproveFire: !settings.autoApproveFire,
              })
            }
          >
            <span className="zbSwitchThumb" />
          </button>
        </div>
      </section>
    </div>
  );
}
