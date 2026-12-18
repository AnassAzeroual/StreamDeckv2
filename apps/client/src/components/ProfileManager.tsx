// Profile manager modal: switch, create, delete, import, export.

import { useEffect, useState } from "react";
import {
  Check,
  Download,
  Pencil,
  Plus,
  Trash2,
  Upload,
} from "lucide-react";
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  ImportModeDto,
  ImportReportDto,
} from "../bindings";
import {
  createProfile,
  deleteProfile,
  errorMessage,
  exportProfiles,
  importProfiles,
  pickAndExport,
  pickAndImport,
} from "../api";
import { Banner, Modal, SectionTitle, Spinner, type ToastMessage } from "./ui";
import { folderProfileIds } from "../folders";

const PRESETS = [
  { label: "15 keys · 3×5", columns: 3, rows: 5 },
  { label: "32 keys · 4×8", columns: 4, rows: 8 },
  { label: "40 keys · 5×8", columns: 5, rows: 8 },
] as const;

interface ProfileManagerProps {
  snapshot: AppSnapshot;
  onClose: () => void;
  onEdit: (profileId: string) => void;
  onActivate: (profileId: string) => void;
  onRefresh: () => Promise<void>;
  onToast: (kind: ToastMessage["kind"], text: string) => void;
}

export function ProfileManager({
  snapshot,
  onClose,
  onEdit,
  onActivate,
  onRefresh,
  onToast,
}: ProfileManagerProps) {
  const [name, setName] = useState("");
  const [columns, setColumns] = useState(3);
  const [rows, setRows] = useState(5);
  const [creating, setCreating] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<"import" | "export" | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  // Folder pages are edited from inside the folder; keep the root profile list
  // to top-level decks only.
  const folderIds = folderProfileIds(snapshot.customActions);
  const rootProfiles = snapshot.profiles.filter((profile) => !folderIds.has(profile.id));

  const custom = !PRESETS.some((preset) => preset.columns === columns && preset.rows === rows);
  const totalSlots = columns * rows;
  const layoutValid = columns >= 1 && columns <= 8 && rows >= 1 && rows <= 8 && totalSlots <= 64;

  async function create() {
    if (creating) return;
    setError(null);
    if (!name.trim()) {
      setError("Give the profile a name.");
      return;
    }
    if (!layoutValid) {
      setError("Choose a grid between 1×1 and 8×8 with at most 64 keys.");
      return;
    }
    setCreating(true);
    try {
      const created = await createProfile(name.trim(), columns, rows);
      setName("");
      await onRefresh();
      onToast("success", `Created “${created.name}”.`);
      onEdit(created.id);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setCreating(false);
    }
  }

  async function remove(profileId: string, profileName: string) {
    setBusyId(profileId);
    setError(null);
    try {
      await deleteProfile(profileId);
      setConfirmDelete(null);
      await onRefresh();
      onToast("info", `Deleted “${profileName}”.`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <>
      <Modal
        title="Profiles"
        subtitle="Synced live to every client connected to this PC. Exports include profiles, custom actions, and inline script source; tokens and PC settings are never included."
        onClose={onClose}
        size="lg"
        testId="profile-manager"
      >
        <div className="manager-toolbar">
          <button type="button" className="ghost-button" onClick={() => setDialog("import")}>
            <Upload size={16} /> Import…
          </button>
          <button type="button" className="ghost-button" onClick={() => setDialog("export")}>
            <Download size={16} /> Export…
          </button>
        </div>

        {error ? <Banner kind="error">{error}</Banner> : null}

        <ul className="profile-list" aria-label="Local profiles">
          {rootProfiles.map((profile) => {
            const isActive = profile.active;
            return (
              <li key={profile.id} className={`profile-row ${isActive ? "profile-active" : ""}`}>
                <div className="profile-info">
                  <div className="profile-name-row">
                    <span className="profile-name">{profile.name}</span>
                    {isActive ? (
                      <span className="chip chip-active">
                        <Check size={12} /> Active
                      </span>
                    ) : null}
                  </div>
                  <div className="profile-meta">
                    {profile.layout.columns}×{profile.layout.rows} · {profile.keyCount} bound{" "}
                    {profile.keyCount === 1 ? "key" : "keys"}
                  </div>
                </div>
                <div className="profile-actions">
                  {!isActive ? (
                    <button
                      type="button"
                      className="ghost-button small"
                      onClick={() => onActivate(profile.id)}
                    >
                      Use
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className="ghost-button small"
                    onClick={() => onEdit(profile.id)}
                    aria-label={`Edit ${profile.name}`}
                  >
                    <Pencil size={14} /> Edit
                  </button>
                  {confirmDelete === profile.id ? (
                    <>
                      <button
                        type="button"
                        className="danger-button small"
                        onClick={() => void remove(profile.id, profile.name)}
                        disabled={busyId === profile.id}
                      >
                        {busyId === profile.id ? <Spinner size={13} /> : <Trash2 size={13} />} Delete
                      </button>
                      <button
                        type="button"
                        className="ghost-button small"
                        onClick={() => setConfirmDelete(null)}
                      >
                        Cancel
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="ghost-button small danger-text"
                      onClick={() => setConfirmDelete(profile.id)}
                      disabled={rootProfiles.length <= 1}
                      title={
                        rootProfiles.length <= 1
                          ? "Keep at least one profile"
                          : `Delete ${profile.name}`
                      }
                      aria-label={`Delete ${profile.name}`}
                    >
                      <Trash2 size={14} />
                    </button>
                  )}
                </div>
              </li>
            );
          })}
        </ul>

        <SectionTitle>
          <Plus size={16} /> New profile
        </SectionTitle>
        <div className="create-profile">
          <label className="field">
            <span>Name</span>
            <input
              type="text"
              value={name}
              maxLength={48}
              placeholder="e.g. Editing 32"
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void create();
              }}
            />
          </label>
          <div className="preset-row" role="group" aria-label="Grid preset">
            {PRESETS.map((preset) => {
              const selected = columns === preset.columns && rows === preset.rows;
              return (
                <button
                  key={preset.label}
                  type="button"
                  className={`preset-button ${selected ? "selected" : ""}`}
                  aria-pressed={selected}
                  onClick={() => {
                    setColumns(preset.columns);
                    setRows(preset.rows);
                  }}
                >
                  {preset.label}
                </button>
              );
            })}
          </div>
          <div className="custom-grid-row">
            <label className="field narrow">
              <span>Columns</span>
              <input
                type="number"
                min={1}
                max={8}
                value={columns}
                onChange={(event) => setColumns(Number(event.target.value) || 1)}
              />
            </label>
            <span className="times">×</span>
            <label className="field narrow">
              <span>Rows</span>
              <input
                type="number"
                min={1}
                max={8}
                value={rows}
                onChange={(event) => setRows(Number(event.target.value) || 1)}
              />
            </label>
            <span className="muted slot-count">
              {totalSlots} slots {custom ? "· custom" : ""}
            </span>
          </div>
          <button
            type="button"
            className="primary-button"
            onClick={() => void create()}
            disabled={creating || !name.trim() || !layoutValid}
          >
            {creating ? <Spinner size={15} /> : <Plus size={16} />} Create and edit
          </button>
        </div>
      </Modal>

      {dialog === "import" ? (
        <ImportDialog
          onClose={() => setDialog(null)}
          onRefresh={onRefresh}
          onToast={onToast}
        />
      ) : null}
      {dialog === "export" ? (
        <ExportDialog onClose={() => setDialog(null)} onToast={onToast} />
      ) : null}
    </>
  );
}

function ImportDialog({
  onClose,
  onRefresh,
  onToast,
}: {
  onClose: () => void;
  onRefresh: () => Promise<void>;
  onToast: (kind: ToastMessage["kind"], text: string) => void;
}) {
  const [mode, setMode] = useState<ImportModeDto>("merge");
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  function finish(report: ImportReportDto) {
    void onRefresh().then(() => {
      onToast(
        "success",
        `Imported: ${report.added} added, ${report.replaced} replaced, ${report.total} total.`,
      );
      onClose();
    });
  }

  async function importFile() {
    if (busy) return;
    setError(null);
    setBusy(true);
    try {
      const report = await pickAndImport(mode);
      if (!report) {
        setBusy(false);
        return;
      }
      finish(report);
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  async function importText() {
    if (busy) return;
    setError(null);
    if (!text.trim()) {
      setError("Paste a StreamDeck profile bundle first.");
      return;
    }
    setBusy(true);
    try {
      const report = await importProfiles(text.trim(), mode);
      finish(report);
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <Modal
      title="Import profiles"
      subtitle="All-or-nothing import of profiles and custom actions. Bundles can contain executable scripts, so only import files you trust."
      onClose={onClose}
      size="lg"
      testId="import-dialog"
    >
      <fieldset className="mode-group">
        <legend>Import mode</legend>
        <label className={`mode-option ${mode === "merge" ? "selected" : ""}`}>
          <input
            type="radio"
            name="import-mode"
            checked={mode === "merge"}
            onChange={() => setMode("merge")}
          />
          <span>
            <strong>Merge</strong> — upsert matching profiles and custom actions, add new ones, keep the rest.
          </span>
        </label>
        <label className={`mode-option ${mode === "replace" ? "selected" : ""}`}>
          <input
            type="radio"
            name="import-mode"
            checked={mode === "replace"}
            onChange={() => setMode("replace")}
          />
          <span>
            <strong>Replace</strong> — swap the entire shared profile set and custom actions for the imported set.
          </span>
        </label>
      </fieldset>

      {error ? <Banner kind="error">{error}</Banner> : null}

      <div className="dialog-actions">
        <button type="button" className="primary-button" onClick={() => void importFile()} disabled={busy}>
          {busy ? <Spinner size={15} /> : <Upload size={16} />} Choose JSON file…
        </button>
        <span className="muted">or paste a bundle below</span>
      </div>
      <label className="field">
        <span>Profile bundle JSON</span>
        <textarea
          className="json-textarea"
          value={text}
          onChange={(event) => setText(event.target.value)}
          placeholder='{ "format": "streamdeck.profiles", "schema_version": 1, "profiles": [ ... ] }'
          spellCheck={false}
          rows={8}
        />
      </label>
      <div className="dialog-actions right">
        <button type="button" className="ghost-button" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="primary-button" onClick={() => void importText()} disabled={busy || !text.trim()}>
          {busy ? <Spinner size={15} /> : <Upload size={16} />} Import pasted JSON
        </button>
      </div>
      <p className="hint">
        On Android, file pickers return content URIs; the app tries the file-system plugin first, then a direct path, and
        finally this paste box. Imported custom actions and inline scripts are installed on the connected PC and run
        when their key is pressed (nothing runs automatically on import). Bundles carry no tokens or server settings —
        only import bundles you trust.
      </p>
    </Modal>
  );
}

function ExportDialog({
  onClose,
  onToast,
}: {
  onClose: () => void;
  onToast: (kind: ToastMessage["kind"], text: string) => void;
}) {
  const [json, setJson] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let cancelled = false;
    void exportProfiles()
      .then((value) => {
        if (!cancelled) setJson(value);
      })
      .catch((err) => {
        if (!cancelled) setError(errorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  async function saveFile() {
    if (!json || busy) return;
    setBusy(true);
    setError(null);
    try {
      const outcome = await pickAndExport(json);
      if (outcome === "saved") {
        onToast("success", "Profile bundle saved.");
        onClose();
      } else if (outcome === "failed") {
        setError("Automatic save failed. Copy the JSON below and save it manually.");
      }
    } finally {
      setBusy(false);
    }
  }

  async function copy() {
    if (!json) return;
    try {
      await navigator.clipboard.writeText(json);
      setCopied(true);
      onToast("info", "Copied bundle JSON to the clipboard.");
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setError("Clipboard is unavailable. Select the text above and copy it manually.");
    }
  }

  return (
    <Modal
      title="Export profiles"
      subtitle="All profiles plus custom actions and inline script source in one portable ProfileBundle. Importing it restores runnable actions. Tokens, fingerprints, and preferences are never included."
      onClose={onClose}
      size="lg"
      testId="export-dialog"
    >
      {error ? <Banner kind="error">{error}</Banner> : null}
      {json === null && !error ? (
        <div className="loading-row">
          <Spinner size={18} /> Building export…
        </div>
      ) : null}
      {json !== null ? (
        <>
          <div className="dialog-actions">
            <button type="button" className="primary-button" onClick={() => void saveFile()} disabled={busy}>
              {busy ? <Spinner size={15} /> : <Download size={16} />} Save to file…
            </button>
            <button type="button" className="ghost-button" onClick={() => void copy()}>
              {copied ? <Check size={16} /> : null} Copy JSON
            </button>
          </div>
          <label className="field">
            <span>Bundle JSON (also works as a manual fallback)</span>
            <textarea
              className="json-textarea"
              value={json}
              readOnly
              rows={10}
              spellCheck={false}
              onFocus={(event) => event.currentTarget.select()}
            />
          </label>
          <p className="hint">
            On Android, choose a destination in the system file picker. If the save fails, select the JSON above and
            paste it into any file or note.
          </p>
        </>
      ) : null}
      <div className="dialog-actions right">
        <button type="button" className="ghost-button" onClick={onClose}>
          Close
        </button>
      </div>
    </Modal>
  );
}
