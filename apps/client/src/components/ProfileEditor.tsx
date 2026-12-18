// Profile editor: grid presets, Stream Deck-style per-key actions (inline
// scripts, hotkeys, websites, apps, multimedia, waits, profile switches,
// multi-actions) and label/icon/color overrides. Custom actions are saved to
// the connected server and exported inside the same single profile JSON file.

import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { ArrowLeft, CircleAlert, Home, Pencil, Plus, Save, Trash2 } from "lucide-react";
import type {
  ApplicationDto,
  CatalogDto_Serialize as Catalog,
  CustomActionDto_Serialize as CustomAction,
  CustomActionStepDto_Serialize as CustomActionStep,
  ProfileDto_Serialize as ProfileDto,
  ProfileKeyDto_Serialize as ProfileKey,
  ProfileSummaryDto,
} from "../bindings";
import {
  deleteCustomAction,
  deleteProfile,
  errorMessage,
  getProfile,
  saveCustomAction,
  saveProfile,
} from "../api";
import { ICON_LABELS, ICON_NAMES, Icon } from "../icons";
import { ActionBuilder, defaultStep } from "./ActionBuilder";
import { Banner, Modal, SectionTitle, Spinner } from "./ui";
import { folderProfileIds } from "../folders";

const PRESETS = [
  { label: "15 · 3×5", columns: 3, rows: 5 },
  { label: "32 · 4×8", columns: 4, rows: 8 },
  { label: "40 · 5×8", columns: 5, rows: 8 },
] as const;

const COLOR_SWATCHES = [
  "#38bdf8",
  "#22c55e",
  "#f97316",
  "#ef4444",
  "#a855f7",
  "#facc15",
  "#ec4899",
  "#64748b",
];

function emptyKey(slot: number): ProfileKey {
  return { slot, actionId: null, label: null, icon: null, color: null };
}

type CreateKind =
  | "script"
  | "multi"
  | "hotkey"
  | "text"
  | "open_url"
  | "launch"
  | "wait"
  | "close"
  | "switch_profile"
  | "media_playpause"
  | "media_next"
  | "media_prev"
  | "volume_up"
  | "volume_down"
  | "mute"
  | "folder";

const CREATE_GROUPS: {
  label: string;
  options: { kind: CreateKind; label: string }[];
}[] = [
  {
    label: "Create — Script & multi-action",
    options: [
      { kind: "script", label: "Script (inline Python/PowerShell/Shell)…" },
      { kind: "multi", label: "Multi-action (sequence of steps)…" },
    ],
  },
  {
    label: "Create — System",
    options: [
      { kind: "hotkey", label: "Hotkey…" },
      { kind: "text", label: "Text…" },
      { kind: "open_url", label: "Open website…" },
      { kind: "launch", label: "Open application / file…" },
      { kind: "wait", label: "Wait / delay…" },
      { kind: "close", label: "Close window (Alt+F4)…" },
    ],
  },
  {
    label: "Create — Multimedia",
    options: [
      { kind: "media_playpause", label: "Play / pause…" },
      { kind: "media_next", label: "Next track…" },
      { kind: "media_prev", label: "Previous track…" },
      { kind: "volume_up", label: "Volume up…" },
      { kind: "volume_down", label: "Volume down…" },
      { kind: "mute", label: "Mute…" },
    ],
  },
  {
    label: "Create — Navigation",
    options: [
      { kind: "folder", label: "Folder (empty page with Back button)…" },
      { kind: "switch_profile", label: "Switch profile…" },
    ],
  },
];

function newCustomActionId(): string {
  const random =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID().replace(/-/g, "")
      : Math.random().toString(16).slice(2) + Date.now().toString(16);
  return `custom.${random.slice(0, 16)}`;
}

function newProfileId(): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
    return crypto.randomUUID();
  }
  const hex = () => Math.floor(Math.random() * 0x10000).toString(16).padStart(4, "0");
  return `${hex()}${hex()}-${hex()}-4${hex().slice(1)}-a${hex().slice(1)}-${hex()}${hex()}${hex()}`;
}

function createTemplate(
  kind: CreateKind,
  profiles: ProfileSummaryDto[],
): CustomAction | null {
  const base = {
    id: newCustomActionId(),
    description: null,
    color: null,
    feedback: "momentary" as const,
    initialActive: false,
    concurrency: "drop" as const,
  };
  const hotkey = (key: string): CustomActionStep => ({ type: "hotkey", key, delayMs: 0 });
  switch (kind) {
    case "script":
      return {
        ...base,
        name: "My Script",
        icon: "terminal",
        steps: [defaultStep("script", profiles)],
      };
    case "multi":
      return {
        ...base,
        name: "Multi-action",
        icon: "zap",
        steps: [hotkey("ctrl+shift+s"), { type: "wait", ms: 200 }],
      };
    case "hotkey":
      return { ...base, name: "Hotkey", icon: "keyboard", steps: [hotkey("ctrl+shift+s")] };
    case "text":
      return {
        ...base,
        name: "Text",
        icon: "file-text",
        steps: [defaultStep("text", profiles)],
      };
    case "open_url":
      return {
        ...base,
        name: "Open website",
        icon: "globe",
        steps: [defaultStep("open_url", profiles)],
      };
    case "launch":
      return {
        ...base,
        name: "Open application",
        icon: "monitor",
        steps: [defaultStep("launch", profiles)],
      };
    case "wait":
      return { ...base, name: "Wait", icon: "refresh", steps: [defaultStep("wait", profiles)] };
    case "close":
      return { ...base, name: "Close window", icon: "power", steps: [hotkey("alt+f4")] };
    case "folder":
      return {
        ...base,
        name: "Folder",
        icon: "folder",
        steps: [{ type: "folder", profileId: newProfileId() }],
      };
    case "switch_profile": {
      if (profiles.length === 0) return null;
      return {
        ...base,
        name: "Switch profile",
        icon: "layout-grid",
        steps: [defaultStep("switch_profile", profiles)],
      };
    }
    case "media_playpause":
      return { ...base, name: "Play / Pause", icon: "play", steps: [hotkey("mediaplaypause")] };
    case "media_next":
      return { ...base, name: "Next track", icon: "skip-forward", steps: [hotkey("medianext")] };
    case "media_prev":
      return { ...base, name: "Previous track", icon: "skip-back", steps: [hotkey("mediaprev")] };
    case "volume_up":
      return { ...base, name: "Volume up", icon: "volume-up", steps: [hotkey("volumeup")] };
    case "volume_down":
      return { ...base, name: "Volume down", icon: "volume-down", steps: [hotkey("volumedown")] };
    case "mute":
      return { ...base, name: "Mute", icon: "volume-mute", steps: [hotkey("mute")] };
  }
}

export function ProfileEditor({
  profileId,
  folderDepth = 0,
  catalog,
  customActions,
  profiles,
  applications,
  onClose,
  onSaved,
  onToast,
}: {
  profileId: string;
  folderDepth?: number;
  catalog: Catalog | null;
  customActions: CustomAction[];
  profiles: ProfileSummaryDto[];
  applications: ApplicationDto[];
  onClose: () => void;
  onSaved: () => Promise<void>;
  onToast: (kind: "success" | "error" | "info", text: string) => void;
}) {
  const [profile, setProfile] = useState<ProfileDto | null>(null);
  const [selectedSlot, setSelectedSlot] = useState<number>(0);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [draftActions, setDraftActions] = useState<Record<string, CustomAction>>({});
  const [dirtyActionIds, setDirtyActionIds] = useState<string[]>([]);
  const gridRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{
    from: number;
    pointerId: number;
    startX: number;
    startY: number;
    active: boolean;
  } | null>(null);
  const suppressClickRef = useRef(false);
  const [drag, setDrag] = useState<{ from: number; over: number | null } | null>(null);
  // Folder pages reserve display slot 1 for the fixed Back key. Stored folder
  // keys are shifted one cell for display; this keeps legacy folder pages
  // (including a key in the first cell) working without a data migration.
  const isFolderPage = useMemo(
    () => folderProfileIds(customActions).has(profileId),
    [customActions, profileId],
  );
  // Leading cells reserved for client-rendered navigation keys: Back always;
  // Home only when this folder page is deeper than one level.
  const reservedSlots = isFolderPage ? 1 + (folderDepth > 1 ? 1 : 0) : 0;

  useEffect(() => {
    let cancelled = false;
    void getProfile(profileId)
      .then((loaded) => {
        if (cancelled) return;
        const slots = loaded.layout.columns * loaded.layout.rows;
        const display: ProfileDto = isFolderPage
          ? {
              ...loaded,
              keys: loaded.keys
                .map((key) => ({ ...key, slot: key.slot + reservedSlots }))
                .filter((key) => key.slot < slots),
            }
          : loaded;
        setProfile(display);
        const first = [...display.keys].sort((a, b) => a.slot - b.slot)[0];
        setSelectedSlot(
          first ? first.slot : isFolderPage ? (reservedSlots < slots ? reservedSlots : 0) : 0,
        );
      })
      .catch((err) => {
        if (!cancelled) setLoadError(errorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, [profileId, isFolderPage, reservedSlots]);

  function toStoredProfile(next: ProfileDto): ProfileDto {
    if (!isFolderPage) return next;
    return {
      ...next,
      keys: next.keys
        .filter((key) => key.slot >= reservedSlots)
        .map((key) => ({ ...key, slot: key.slot - reservedSlots })),
    };
  }

  const keyMap = useMemo(() => {
    const map = new Map<number, ProfileKey>();
    for (const key of profile?.keys ?? []) {
      map.set(key.slot, key);
    }
    return map;
  }, [profile]);

  const customActionById = useMemo(() => {
    const map = new Map<string, CustomAction>();
    for (const action of customActions) {
      map.set(action.id, action);
    }
    for (const [id, action] of Object.entries(draftActions)) {
      map.set(id, action);
    }
    return map;
  }, [customActions, draftActions]);

  const actionById = useMemo(() => {
    const map = new Map<string, Catalog["actions"][number]>();
    for (const action of catalog?.actions ?? []) {
      map.set(action.id, action);
    }
    // Draft/custom action definitions override catalog descriptors so the grid
    // and inspector preview unsaved renames/icons immediately.
    for (const action of customActionById.values()) {
      map.set(action.id, {
        id: action.id,
        name: action.name,
        description: action.description,
        icon: action.icon,
        color: action.color,
        feedback: action.feedback,
        enabled: true,
      });
    }
    return map;
  }, [catalog, customActionById]);

  const serverActions = useMemo(
    () => (catalog?.actions ?? []).filter((action) => !customActionById.has(action.id)),
    [catalog, customActionById],
  );

  if (loadError) {
    return (
      <Modal title="Edit profile" onClose={onClose} size="lg">
        <Banner kind="error">{loadError}</Banner>
        <div className="dialog-actions right">
          <button type="button" className="ghost-button" onClick={onClose}>
            Close
          </button>
        </div>
      </Modal>
    );
  }

  if (!profile) {
    return (
      <Modal title="Edit profile" onClose={onClose} size="lg">
        <div className="loading-row">
          <Spinner size={18} /> Loading profile…
        </div>
      </Modal>
    );
  }

  const { columns, rows } = profile.layout;
  const total = columns * rows;
  const selectedKey = keyMap.get(selectedSlot) ?? null;
  const selectedAction = selectedKey?.actionId
    ? actionById.get(selectedKey.actionId) ?? null
    : null;
  const selectedCustomAction =
    selectedKey?.actionId ? customActionById.get(selectedKey.actionId) ?? null : null;

  function updateProfile(patch: Partial<ProfileDto>) {
    setProfile((prev) => (prev ? { ...prev, ...patch } : prev));
    setDirty(true);
    setError(null);
  }

  function putKey(slot: number, key: ProfileKey | null) {
    if (isFolderPage && slot < reservedSlots) {
      return;
    }
    setProfile((prev) => {
      if (!prev) return prev;
      const keys = prev.keys.filter((item) => item.slot !== slot);
      if (key) {
        keys.push({ ...key, slot });
      }
      keys.sort((a, b) => a.slot - b.slot);
      return { ...prev, keys };
    });
    setDirty(true);
    setError(null);
  }

  function patchKey(slot: number, patch: Partial<ProfileKey>) {
    const existing = keyMap.get(slot) ?? emptyKey(slot);
    const next: ProfileKey = { ...existing, ...patch, slot };
    if (next.actionId === null && next.label === null) {
      putKey(slot, null);
    } else {
      putKey(slot, next);
    }
  }

  function setAction(slot: number, value: string) {
    if (isFolderPage && slot < reservedSlots) {
      return;
    }
    if (value === "__empty__") {
      putKey(slot, null);
      return;
    }
    const existing = keyMap.get(slot) ?? emptyKey(slot);
    if (value === "__placeholder__") {
      putKey(slot, {
        ...existing,
        actionId: null,
        label: existing.label ?? "Placeholder",
        icon: existing.icon ?? "star",
      });
      return;
    }
    if (value.startsWith("__new_") && value.endsWith("__")) {
      if (!catalog) {
        setError("Connect to a PC to create custom actions.");
        return;
      }
      const kind = value.slice("__new_".length, -"__".length) as CreateKind;
      const template = createTemplate(kind, profiles);
      if (!template) {
        setError("Create at least one profile before adding a switch-profile action.");
        return;
      }
      setDraftActions((prev) => ({ ...prev, [template.id]: template }));
      setDirtyActionIds((prev) => (prev.includes(template.id) ? prev : [...prev, template.id]));
      putKey(slot, { ...existing, actionId: template.id });
      setNote(
        `Custom action “${template.name}” added. Configure it on the right, then Save profile to store it on the PC and sync it to every client.`,
      );
      return;
    }
    putKey(slot, { ...existing, actionId: value });
  }

  function updateDraftAction(next: CustomAction) {
    setDraftActions((prev) => ({ ...prev, [next.id]: next }));
    setDirtyActionIds((prev) => (prev.includes(next.id) ? prev : [...prev, next.id]));
    setDirty(true);
    setError(null);
  }

  async function removeAction(action: CustomAction) {
    if (
      !window.confirm(
        `Delete custom action “${action.name}”? Keys bound to it in any profile will be cleared or become unavailable.`,
      )
    ) {
      return;
    }
    if (!profile || busy) return;
    const folderStep = action.steps.find((step) => step.type === "folder");
    const folderTarget = folderStep?.type === "folder" ? folderStep.profileId : null;
    setBusy(true);
    setError(null);
    try {
      await deleteCustomAction(action.id);
      const nextProfile: ProfileDto = {
        ...profile,
        keys: profile.keys.filter((key) => key.actionId !== action.id),
      };
      setProfile(nextProfile);
      setDraftActions((prev) => {
        const next = { ...prev };
        delete next[action.id];
        return next;
      });
      setDirtyActionIds((prev) => prev.filter((id) => id !== action.id));
      await saveProfile(toStoredProfile(nextProfile));
      // Removing a folder action also removes its folder page, unless another
      // folder action still points at the same page.
      if (folderTarget && folderTarget !== profile.id) {
        const stillReferenced = [...customActions, ...Object.values(draftActions)]
          .filter((entry) => entry.id !== action.id)
          .some((entry) =>
            entry.steps.some(
              (step) => step.type === "folder" && step.profileId === folderTarget,
            ),
          );
        if (!stillReferenced) {
          try {
            await deleteProfile(folderTarget);
          } catch {
            // Page may already be gone or be the last profile; the action is
            // still deleted and the page is unreferenced/hidden.
          }
        }
      }
      await onSaved();
      setDirty(false);
      setNote(`Deleted “${action.name}” and cleared its keys.`);
      onToast("success", `Deleted “${action.name}”.`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  function applyLayout(nextColumns: number, nextRows: number) {
    const safeColumns = Math.min(8, Math.max(1, nextColumns));
    const safeRows = Math.min(8, Math.max(1, nextRows));
    if (safeColumns * safeRows > 64) {
      setError("A profile can hold at most 64 keys.");
      return;
    }
    const slots = safeColumns * safeRows;
    const before = profile?.keys.length ?? 0;
    setProfile((prev) => {
      if (!prev) return prev;
      const keys = prev.keys.filter((key) => key.slot < slots);
      return { ...prev, layout: { columns: safeColumns, rows: safeRows }, keys };
    });
    setDirty(true);
    setError(null);
    const removed = before - (profile?.keys.filter((key) => key.slot < slots).length ?? 0);
    if (removed > 0) {
      setNote(`Layout shrunk: ${removed} binding${removed === 1 ? "" : "s"} outside the new grid were removed.`);
    } else {
      setNote(null);
    }
    if (selectedSlot >= slots || (isFolderPage && selectedSlot < reservedSlots)) {
      setSelectedSlot(isFolderPage ? (reservedSlots < slots ? reservedSlots : 0) : 0);
    }
  }

  // --- Drag and drop keys inside the editor grid ---------------------------
  // Pointer events cover mouse and touch (hold a key, drag, release on a slot).
  // Dropping on an empty slot moves the key; dropping on another key swaps them.
  function slotAtPoint(x: number, y: number): number | null {
    const grid = gridRef.current;
    if (!grid) return null;
    const cells = grid.querySelectorAll<HTMLElement>("button.editor-cell[data-slot]");
    for (const cell of cells) {
      if (cell.dataset.reserved === "true") continue;
      const rect = cell.getBoundingClientRect();
      if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) {
        return Number(cell.dataset.slot);
      }
    }
    return null;
  }

  function moveKey(from: number, to: number) {
    if (from === to) return;
    if (isFolderPage && (from < reservedSlots || to < reservedSlots)) return;
    setProfile((prev) => {
      if (!prev) return prev;
      const map = new Map(prev.keys.map((key) => [key.slot, key]));
      const source = map.get(from);
      if (!source) return prev;
      const target = map.get(to);
      map.delete(from);
      map.delete(to);
      map.set(to, { ...source, slot: to });
      if (target) {
        map.set(from, { ...target, slot: from });
      }
      return {
        ...prev,
        keys: [...map.values()].sort((left, right) => left.slot - right.slot),
      };
    });
    setSelectedSlot(to);
    setDirty(true);
    setError(null);
  }

  function onCellPointerDown(event: ReactPointerEvent<HTMLButtonElement>, slot: number) {
    if (isFolderPage && slot < reservedSlots) return;
    if (!keyMap.has(slot)) return;
    if (event.pointerType === "mouse" && event.button !== 0) return;
    dragRef.current = {
      from: slot,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      active: false,
    };
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic/unsupported pointer capture: pointer events still arrive on
      // the source button, so dragging still works.
    }
  }

  function onCellPointerMove(event: ReactPointerEvent<HTMLButtonElement>) {
    const state = dragRef.current;
    if (!state || state.pointerId !== event.pointerId) return;
    const distance = Math.hypot(event.clientX - state.startX, event.clientY - state.startY);
    if (!state.active && distance > 6) {
      state.active = true;
      setDrag({ from: state.from, over: state.from });
    }
    if (!state.active) return;
    event.preventDefault();
    const over = slotAtPoint(event.clientX, event.clientY);
    setDrag((prev) =>
      prev && prev.over === over ? prev : { from: state.from, over },
    );
  }

  function onCellPointerUp(event: ReactPointerEvent<HTMLButtonElement>) {
    const state = dragRef.current;
    if (!state || state.pointerId !== event.pointerId) return;
    dragRef.current = null;
    try {
      event.currentTarget.releasePointerCapture(event.pointerId);
    } catch {
      // Ignore pointer capture release failures.
    }
    if (state.active) {
      suppressClickRef.current = true;
      window.setTimeout(() => {
        suppressClickRef.current = false;
      }, 250);
      const to = slotAtPoint(event.clientX, event.clientY);
      setDrag(null);
      if (to !== null && to !== state.from) {
        moveKey(state.from, to);
      }
    } else {
      setDrag(null);
    }
  }

  function onCellPointerCancel(event: ReactPointerEvent<HTMLButtonElement>) {
    const state = dragRef.current;
    if (state && state.pointerId === event.pointerId) {
      dragRef.current = null;
      setDrag(null);
    }
  }

  function selectCell(slot: number) {
    if (suppressClickRef.current) {
      suppressClickRef.current = false;
      return;
    }
    if (isFolderPage && slot < reservedSlots) return;
    setSelectedSlot(slot);
  }

  function setLabel(slot: number, value: string) {
    const trimmed = value.trim();
    const existing = keyMap.get(slot) ?? emptyKey(slot);
    const next: ProfileKey = { ...existing, label: trimmed ? trimmed : null };
    if (next.actionId === null && next.label === null) {
      putKey(slot, null);
    } else {
      putKey(slot, next);
    }
  }

  async function save() {
    if (!profile || busy) return;
    setError(null);
    if (!profile.name.trim()) {
      setError("Give the profile a name.");
      return;
    }
    const invalid = profile.keys.find((key) => key.actionId === null && !key.label);
    if (invalid) {
      setError(`Slot ${invalid.slot + 1} is a placeholder without a label. Add a label or remove the key.`);
      setSelectedSlot(invalid.slot);
      return;
    }
    for (const key of profile.keys) {
      if (key.slot >= total) {
        setError(`Slot ${key.slot + 1} is outside the ${columns}×${rows} grid.`);
        return;
      }
    }
    if (isFolderPage && profile.keys.some((key) => key.slot < reservedSlots)) {
      setError(
        folderDepth > 1
          ? "Slots 1 and 2 are reserved for the fixed Back and Home keys in nested folders. Use slot 3 or later."
          : "Slot 1 is reserved for the fixed Back key in folder pages. Use slot 2 or later.",
      );
      return;
    }
    // Save authored actions first (the server compiles them and broadcasts the
    // new catalog), then persist the profile that binds them.
    const referencedActionIds = new Set(
      profile.keys
        .map((key) => key.actionId)
        .filter((id): id is string => Boolean(id)),
    );
    const actionsToSave = dirtyActionIds
      .map((id) => draftActions[id])
      .filter((action): action is CustomAction => Boolean(action))
      .filter((action) => referencedActionIds.has(action.id));
    setBusy(true);
    try {
      // Folder actions reference a folder page profile. Create that page first
      // (empty; the Back button is rendered by clients, never stored), so the
      // server can validate the folder target when compiling the action.
      for (const action of actionsToSave) {
        const folderStep = action.steps.find((step) => step.type === "folder");
        if (!folderStep || folderStep.type !== "folder") continue;
        const targetId = folderStep.profileId;
        if (targetId === profile.id || profiles.some((entry) => entry.id === targetId)) {
          continue;
        }
        const folderProfile: ProfileDto = {
          id: targetId,
          name: action.name.trim() || "Folder",
          layout: { columns: profile.layout.columns, rows: profile.layout.rows },
          keys: [],
          appearance: profile.appearance,
        };
        await saveProfile(folderProfile);
      }
      const storedProfile = toStoredProfile(profile);
      for (const action of actionsToSave) {
        try {
          await saveCustomAction(action);
        } catch (err) {
          throw new Error(`Action “${action.name}”: ${errorMessage(err)}`);
        }
      }
      await saveProfile(storedProfile);
      await onSaved();
      onToast("success", `Saved “${profile.name}”.`);
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      title={`Edit profile${dirty ? " · unsaved changes" : ""}`}
      subtitle="Saving updates every client connected to this PC in real time. Custom actions and inline scripts are stored on the PC and included in exported profile JSON; missing actions are never silently rebound."
      onClose={onClose}
      size="xl"
      testId="profile-editor"
    >
      {error ? <Banner kind="error">{error}</Banner> : null}
      {note ? <Banner kind="info">{note}</Banner> : null}

      <div className="editor-top">
        <label className="field grow">
          <span>Profile name</span>
          <input
            type="text"
            value={profile.name}
            maxLength={48}
            onChange={(event) => updateProfile({ name: event.target.value })}
          />
        </label>
        <div className="editor-layout">
          <span className="field-label">Grid</span>
          <div className="preset-row">
            {PRESETS.map((preset) => {
              const active = columns === preset.columns && rows === preset.rows;
              return (
                <button
                  key={preset.label}
                  type="button"
                  className={`preset-button ${active ? "selected" : ""}`}
                  aria-pressed={active}
                  onClick={() => applyLayout(preset.columns, preset.rows)}
                >
                  {preset.label}
                </button>
              );
            })}
          </div>
          <div className="custom-grid-row">
            <label className="field narrow">
              <span>Cols</span>
              <input
                type="number"
                min={1}
                max={8}
                value={columns}
                onChange={(event) => applyLayout(Number(event.target.value) || 1, rows)}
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
                onChange={(event) => applyLayout(columns, Number(event.target.value) || 1)}
              />
            </label>
            <span className="muted slot-count">{total} slots</span>
          </div>
        </div>
      </div>

      <div className="editor-layout-grid">
        <div className="editor-grid-pane">
          <SectionTitle>
            <Pencil size={15} /> Tap a slot to edit it
          </SectionTitle>
          {isFolderPage ? (
            <p className="hint" data-testid="folder-editor-hint">
              {folderDepth > 1 ? (
                <>
                  Nested folder: slots 1 and 2 are the fixed <strong>Back</strong> and{" "}
                  <strong>Home</strong> keys shown inside this folder. Put your keys in slot 3
                  onward; they appear after Back and Home in the folder grid.
                </>
              ) : (
                <>
                  Folder page: slot 1 is the fixed <strong>Back</strong> key shown inside the
                  folder. Put your keys in slot 2 onward; they appear after Back in the folder
                  grid. A Home key is added automatically if you open a folder inside this folder.
                </>
              )}
            </p>
          ) : null}
          <p className="hint editor-drag-hint">
            <strong>Hold and drag</strong> a key onto another cell to move it (or swap two keys).
            Tap a key to edit it.
          </p>
          <div
            ref={gridRef}
            className="editor-grid"
            style={{ "--cols": columns, "--rows": rows } as CSSProperties}
            role="group"
            aria-label="Profile slots"
          >
            {Array.from({ length: total }, (_, slot) => {
              if (isFolderPage && slot < reservedSlots) {
                const isHome = slot === 1 && folderDepth > 1;
                return (
                  <button
                    key={slot}
                    type="button"
                    className={`editor-cell ${isHome ? "editor-cell-home" : "editor-cell-back"}`}
                    data-reserved="true"
                    aria-label={`Slot ${slot + 1}: ${isHome ? "Home" : "Back"} (fixed in folder pages)`}
                    disabled
                  >
                    <span className="editor-cell-index">{slot + 1}</span>
                    <span className="editor-cell-icon">
                      {isHome ? <Home size={18} /> : <ArrowLeft size={18} />}
                    </span>
                    <span className="editor-cell-label">{isHome ? "Home" : "Back"}</span>
                    <span className="editor-cell-warn">Always</span>
                  </button>
                );
              }
              const key = keyMap.get(slot);
              const action = key?.actionId ? actionById.get(key.actionId) : undefined;
              const label =
                key?.label ?? action?.name ?? (key?.actionId ? key.actionId : "Empty");
              const icon = key?.icon ?? action?.icon ?? "plus";
              const color = key?.color ?? action?.color ?? undefined;
              const unavailable = Boolean(key?.actionId && catalog && !action);
              const placeholder = Boolean(key && key.actionId === null);
              const isSelected = selectedSlot === slot;
              const isDragging = drag?.from === slot;
              const isDropTarget = drag !== null && drag.over === slot && drag.from !== slot;
              return (
                <button
                  key={slot}
                  type="button"
                  data-slot={slot}
                  data-reserved="false"
                  className={[
                    "editor-cell",
                    key ? "editor-cell-bound editor-cell-draggable" : "editor-cell-empty",
                    placeholder ? "editor-cell-placeholder" : "",
                    unavailable ? "editor-cell-unavailable" : "",
                    isSelected ? "selected" : "",
                    isDragging ? "editor-cell-dragging" : "",
                    isDropTarget ? "editor-cell-drop-target" : "",
                  ].join(" ")}
                  style={color ? ({ "--key-accent": color } as CSSProperties) : undefined}
                  onClick={() => selectCell(slot)}
                  onPointerDown={(event) => onCellPointerDown(event, slot)}
                  onPointerMove={onCellPointerMove}
                  onPointerUp={onCellPointerUp}
                  onPointerCancel={onCellPointerCancel}
                  onLostPointerCapture={onCellPointerCancel}
                  aria-pressed={isSelected}
                  aria-label={`Slot ${slot + 1}: ${key ? label : "empty"}`}
                >
                  <span className="editor-cell-index">{slot + 1}</span>
                  {key ? (
                    <>
                      <span className="editor-cell-icon">
                        <Icon name={icon} size={18} />
                      </span>
                      <span className="editor-cell-label">{label}</span>
                      {unavailable ? <span className="editor-cell-warn">Not on PC</span> : null}
                      {placeholder ? <span className="editor-cell-warn">Placeholder</span> : null}
                    </>
                  ) : (
                    <Plus size={15} className="editor-cell-plus" aria-hidden="true" />
                  )}
                </button>
              );
            })}
          </div>
        </div>

        <aside className="editor-inspector" aria-label={`Slot ${selectedSlot + 1} settings`}>
          <SectionTitle>
            Slot {selectedSlot + 1} · row {Math.floor(selectedSlot / columns) + 1}, col{" "}
            {(selectedSlot % columns) + 1}
          </SectionTitle>

          <label className="field">
            <span>Action</span>
            <select
              value={selectedKey ? (selectedKey.actionId ?? "__placeholder__") : "__empty__"}
              data-testid="action-select"
              onChange={(event) => setAction(selectedSlot, event.target.value)}
            >
              <option value="__empty__">Empty slot</option>
              <option value="__placeholder__">Placeholder (label only)</option>
              {customActionById.size > 0 ? (
                <optgroup label="Custom actions (saved with the deck)">
                  {[...customActionById.values()].map((action) => (
                    <option key={action.id} value={action.id}>
                      {action.name} — {action.id}
                    </option>
                  ))}
                </optgroup>
              ) : null}
              {serverActions.length > 0 ? (
                <optgroup label="Server actions (configured on the PC)">
                  {serverActions.map((action) => (
                    <option key={action.id} value={action.id}>
                      {action.name}
                      {action.enabled ? "" : " (disabled)"} — {action.id}
                    </option>
                  ))}
                </optgroup>
              ) : null}
              {CREATE_GROUPS.map((group) => (
                <optgroup key={group.label} label={group.label}>
                  {group.options.map((option) => (
                    <option key={option.kind} value={`__new_${option.kind}__`} disabled={!catalog}>
                      {option.label}
                    </option>
                  ))}
                </optgroup>
              ))}
              {selectedKey?.actionId && !actionById.has(selectedKey.actionId) ? (
                <option value={selectedKey.actionId}>
                  {selectedKey.actionId} — {catalog ? "not on this PC" : "unavailable while offline"}
                </option>
              ) : null}
            </select>
          </label>
          {!catalog ? (
            <p className="hint">
              Offline: the PC’s action catalog is unavailable. You can still edit labels, icons, colors, placeholders,
              and existing bindings; connect to a PC to create or pick new actions.
            </p>
          ) : (
            <p className="hint">
              Choose an action, or create a Stream Deck-style action from the list: inline script,
              multi-action, hotkey, text, website, application, multimedia, wait, or switch profile.
            </p>
          )}
          {selectedAction && !selectedAction.enabled ? (
            <Banner kind="warning">
              <CircleAlert size={14} /> This action is disabled on the PC. The key will render as unavailable.
            </Banner>
          ) : null}

          {selectedCustomAction ? (
            <ActionBuilder
              action={selectedCustomAction}
              profiles={profiles}
              applications={applications}
              onChange={updateDraftAction}
              onDelete={() => void removeAction(selectedCustomAction)}
              onPickApplication={(next) => {
                updateDraftAction(next);
                // The chosen app name is the key name: drop any per-key label
                // override on this profile so the key follows the action name.
                setProfile((prev) =>
                  prev
                    ? {
                        ...prev,
                        keys: prev.keys.map((key) =>
                          key.actionId === next.id ? { ...key, label: null } : key,
                        ),
                      }
                    : prev,
                );
                setDirty(true);
              }}
            />
          ) : selectedAction && selectedKey?.actionId ? (
            <p className="hint">
              Server action from the PC config: bind it here, or create a custom action from the
              Action list to edit scripts and steps directly.
            </p>
          ) : null}

          {selectedKey ? (
            <>
              <label className="field">
                <span>
                  Label{" "}
                  {selectedKey.actionId === null ? (
                    <em className="required-note">required for placeholders</em>
                  ) : (
                    <em className="optional-note">optional override</em>
                  )}
                </span>
                <input
                  type="text"
                  value={selectedKey.label ?? ""}
                  maxLength={32}
                  placeholder={selectedAction?.name ?? (selectedKey.actionId ? selectedKey.actionId : "Placeholder")}
                  onChange={(event) => setLabel(selectedSlot, event.target.value)}
                />
              </label>

              <label className="field">
                <span>Icon</span>
                <select
                  value={selectedKey.icon ?? ""}
                  onChange={(event) => patchKey(selectedSlot, { icon: event.target.value || null })}
                >
                  <option value="">
                    Default{selectedAction ? ` (${ICON_LABELS[selectedAction.icon] ?? selectedAction.icon})` : ""}
                  </option>
                  {ICON_NAMES.map((icon) => (
                    <option key={icon} value={icon}>
                      {ICON_LABELS[icon] ?? icon} — {icon}
                    </option>
                  ))}
                </select>
              </label>

              <div className="field">
                <span>Color</span>
                <div className="swatch-row" role="group" aria-label="Key accent color">
                  <button
                    type="button"
                    className={`swatch swatch-default ${selectedKey.color === null ? "selected" : ""}`}
                    onClick={() => patchKey(selectedSlot, { color: null })}
                    title="Default color"
                    aria-label="Default color"
                    aria-pressed={selectedKey.color === null}
                  >
                    Aa
                  </button>
                  {COLOR_SWATCHES.map((color) => (
                    <button
                      key={color}
                      type="button"
                      className={`swatch ${selectedKey.color === color ? "selected" : ""}`}
                      style={{ backgroundColor: color }}
                      onClick={() => patchKey(selectedSlot, { color })}
                      aria-label={`Color ${color}`}
                      aria-pressed={selectedKey.color === color}
                    />
                  ))}
                  <label className="swatch swatch-custom" title="Custom color">
                    <input
                      type="color"
                      value={selectedKey.color ?? selectedAction?.color ?? "#38bdf8"}
                      onChange={(event) => patchKey(selectedSlot, { color: event.target.value })}
                      aria-label="Custom color"
                    />
                  </label>
                </div>
              </div>

              {selectedKey.actionId ? (
                <p className="hint">
                  Action ID: <code>{selectedKey.actionId}</code>
                  {selectedAction ? "" : " — not present in the current catalog."}
                </p>
              ) : null}

              <button
                type="button"
                className="ghost-button danger-text"
                onClick={() => putKey(selectedSlot, null)}
              >
                <Trash2 size={15} /> Clear this slot
              </button>
            </>
          ) : (
            <div className="inspector-empty">
              <p>This slot is empty.</p>
              <button
                type="button"
                className="ghost-button"
                onClick={() => setAction(selectedSlot, "__placeholder__")}
              >
                <Plus size={15} /> Add a placeholder tile
              </button>
              <p className="hint">
                Or choose an action from the list above — including Create options for inline scripts,
                multi-actions, hotkeys, websites, applications, multimedia, waits, and profile switches.
              </p>
            </div>
          )}
        </aside>
      </div>

      <div className="dialog-actions editor-footer">
        <button type="button" className="ghost-button" onClick={onClose} disabled={busy}>
          Cancel
        </button>
        <button type="button" className="primary-button" onClick={() => void save()} disabled={busy}>
          {busy ? <Spinner size={15} /> : <Save size={16} />} Save profile
        </button>
      </div>
    </Modal>
  );
}
