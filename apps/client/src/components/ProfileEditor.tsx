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
  options: { kind: CreateKind; label: string; icon: string }[];
}[] = [
  {
    label: "Automation",
    options: [
      { kind: "script", label: "Script", icon: "terminal" },
      { kind: "multi", label: "Multi-action", icon: "zap" },
      { kind: "wait", label: "Wait", icon: "refresh" },
    ],
  },
  {
    label: "Input",
    options: [
      { kind: "hotkey", label: "Hotkey", icon: "keyboard" },
      { kind: "text", label: "Text", icon: "file-text" },
      { kind: "close", label: "Close window", icon: "power" },
    ],
  },
  {
    label: "Web & apps",
    options: [
      { kind: "open_url", label: "Open website", icon: "globe" },
      { kind: "launch", label: "Open application", icon: "monitor" },
    ],
  },
  {
    label: "Media",
    options: [
      { kind: "media_playpause", label: "Play / Pause", icon: "play" },
      { kind: "media_next", label: "Next track", icon: "skip-forward" },
      { kind: "media_prev", label: "Previous track", icon: "skip-back" },
      { kind: "volume_up", label: "Volume up", icon: "volume-up" },
      { kind: "volume_down", label: "Volume down", icon: "volume-down" },
      { kind: "mute", label: "Mute", icon: "volume-mute" },
    ],
  },
  {
    label: "Deck",
    options: [
      { kind: "folder", label: "Folder", icon: "folder" },
      { kind: "switch_profile", label: "Switch profile", icon: "layout-grid" },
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
  focusSlot = null,
  startMode = "chooser",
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
  /** Open the compact single-key editor for this display slot instead of the full profile editor. */
  focusSlot?: number | null;
  /** Focus mode starts on the action chooser ("chooser") or on the key editor ("edit"). */
  startMode?: "chooser" | "edit";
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
  const focusMode = focusSlot !== null;
  const [mode, setMode] = useState<"chooser" | "edit">(
    focusSlot !== null ? startMode : "edit",
  );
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
  const [pendingDelete, setPendingDelete] = useState<{ action: CustomAction; closeAfter: boolean } | null>(null);
  const [pendingDiscard, setPendingDiscard] = useState(false);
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
        // Placeholder/label-only keys are no longer part of the UI; drop them on
        // load so a later save cleans them up.
        const boundKeys = loaded.keys.filter((key) => key.actionId !== null);
        const display: ProfileDto = isFolderPage
          ? {
              ...loaded,
              keys: boundKeys
                .map((key) => ({ ...key, slot: key.slot + reservedSlots }))
                .filter((key) => key.slot < slots),
            }
          : { ...loaded, keys: boundKeys };
        setProfile(display);
        const first = [...display.keys].sort((a, b) => a.slot - b.slot)[0];
        if (focusSlot !== null) {
          const wanted = Math.max(0, Math.min(slots - 1, focusSlot));
          setSelectedSlot(
            isFolderPage && wanted < reservedSlots
              ? reservedSlots < slots
                ? reservedSlots
                : 0
              : wanted,
          );
        } else {
          setSelectedSlot(
            first ? first.slot : isFolderPage ? (reservedSlots < slots ? reservedSlots : 0) : 0,
          );
        }
      })
      .catch((err) => {
        if (!cancelled) setLoadError(errorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, [profileId, isFolderPage, reservedSlots, focusSlot]);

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
    if (isFolderPage && slot < reservedSlots) return;
    if (value === "__empty__") {
      putKey(slot, null);
      return;
    }
    const existing = keyMap.get(slot) ?? emptyKey(slot);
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
      if (focusMode) setMode("edit");
      return;
    }
    putKey(slot, { ...existing, actionId: value });
    if (focusMode) setMode("edit");
  }

  /** Focus mode: create a new action from a chooser tile and open its editor. */
  function chooseCreate(kind: CreateKind) {
    if (!catalog) {
      setError("Connect to a PC to create actions.");
      return;
    }
    const template = createTemplate(kind, profiles);
    if (!template) {
      setError("Create at least one profile before adding a switch-profile action.");
      return;
    }
    setDraftActions((prev) => ({ ...prev, [template.id]: template }));
    setDirtyActionIds((prev) => (prev.includes(template.id) ? prev : [...prev, template.id]));
    const slot = focusSlot ?? selectedSlot;
    putKey(slot, { slot, actionId: template.id, label: null, icon: null, color: null });
    setMode("edit");
    setError(null);
  }

  /** Focus mode: bind an existing action to the key and open its editor. */
  function chooseExisting(actionId: string) {
    const slot = focusSlot ?? selectedSlot;
    putKey(slot, { slot, actionId, label: null, icon: null, color: null });
    setMode("edit");
    setError(null);
  }

  function updateDraftAction(next: CustomAction) {
    setDraftActions((prev) => ({ ...prev, [next.id]: next }));
    setDirtyActionIds((prev) => (prev.includes(next.id) ? prev : [...prev, next.id]));
    setDirty(true);
    setError(null);
  }

  async function performRemoveAction(action: CustomAction): Promise<boolean> {
    if (!profile || busy) return false;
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
      onToast("success", `Deleted “${action.name}”.`);
      return true;
    } catch (err) {
      setError(errorMessage(err));
      return false;
    } finally {
      setBusy(false);
    }
  }

  /** Focus mode: confirm, then delete the action (and its keys) and close. */
  function deleteActionAndClose(action: CustomAction) {
    setPendingDelete({ action, closeAfter: true });
  }

  async function confirmPendingDelete() {
    const pending = pendingDelete;
    if (!pending) return;
    setPendingDelete(null);
    const deleted = await performRemoveAction(pending.action);
    if (deleted && pending.closeAfter) onClose();
  }

  /** Close the full page, asking before discarding unsaved edits. */
  function requestClose() {
    if (busy) return;
    if (dirty) {
      setPendingDiscard(true);
      return;
    }
    onClose();
  }

  const deleteConfirmation = pendingDelete ? (
    <Modal
      title="Delete action"
      onClose={() => setPendingDelete(null)}
      size="sm"
      testId="delete-action-confirm"
    >
      <p className="settings-help">
        Delete custom action “{pendingDelete.action.name}”? Keys bound to it in any profile will be cleared or become
        unavailable.
      </p>
      <div className="dialog-actions right">
        <button type="button" className="ghost-button" onClick={() => setPendingDelete(null)} disabled={busy}>
          Cancel
        </button>
        <button
          type="button"
          className="primary-button"
          onClick={() => void confirmPendingDelete()}
          disabled={busy}
        >
          Delete action
        </button>
      </div>
    </Modal>
  ) : null;

  const discardConfirmation = pendingDiscard ? (
    <Modal
      title="Discard unsaved changes?"
      onClose={() => setPendingDiscard(false)}
      size="sm"
      testId="discard-changes-confirm"
    >
      <p className="settings-help">
        This page has unsaved edits. If you discard them, the page will stay as it was saved on the PC.
      </p>
      <div className="dialog-actions right">
        <button type="button" className="ghost-button" onClick={() => setPendingDiscard(false)}>
          Keep editing
        </button>
        <button
          type="button"
          className="primary-button"
          onClick={() => {
            setPendingDiscard(false);
            onClose();
          }}
        >
          Discard changes
        </button>
      </div>
    </Modal>
  ) : null;

  /** Focus mode: unbind this key only, leaving the action intact. */
  async function removeKeyAndClose(slot: number) {
    if (!profile || busy) return;
    const nextProfile: ProfileDto = {
      ...profile,
      keys: profile.keys.filter((key) => key.slot !== slot),
    };
    setBusy(true);
    setError(null);
    try {
      await saveProfile(toStoredProfile(nextProfile));
      setProfile(nextProfile);
      await onSaved();
      onToast("success", "Key removed.");
      onClose();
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

  if (focusMode) {
    const slot = focusSlot ?? selectedSlot;
    const editingKey = selectedKey;
    const customList = [...customActionById.values()].sort((left, right) =>
      left.name.localeCompare(right.name),
    );
    const effectiveMode: "chooser" | "edit" = mode === "edit" && editingKey ? "edit" : "chooser";
    const applyPickedApplication = (next: CustomAction) => {
      updateDraftAction(next);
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
    };
    return (
      <>
        <Modal
          title={effectiveMode === "chooser" ? "New key" : "Edit key"}
        subtitle={`Slot ${slot + 1}`}
        onClose={onClose}
        size="lg"
        testId="key-editor"
      >
        {error ? <Banner kind="error">{error}</Banner> : null}

        {effectiveMode === "chooser" ? (
          <div className="action-chooser" data-testid="action-chooser">
            {CREATE_GROUPS.map((group) => (
              <section key={group.label} className="action-chooser-section">
                <h3 className="action-chooser-heading">{group.label}</h3>
                <div className="action-chooser-grid">
                  {group.options.map((option) => (
                    <button
                      key={option.kind}
                      type="button"
                      className="action-card"
                      data-testid={`create-action-${option.kind}`}
                      disabled={!catalog || busy}
                      onClick={() => chooseCreate(option.kind)}
                    >
                      <span className="action-card-icon" aria-hidden="true">
                        <Icon name={option.icon} size={20} />
                      </span>
                      <span className="action-card-label">{option.label}</span>
                    </button>
                  ))}
                </div>
              </section>
            ))}
            {customList.length > 0 ? (
              <section className="action-chooser-section">
                <h3 className="action-chooser-heading">Your actions</h3>
                <div className="action-chooser-grid">
                  {customList.map((action) => (
                    <button
                      key={action.id}
                      type="button"
                      className="action-card"
                      data-testid={`use-action-${action.id}`}
                      disabled={busy}
                      onClick={() => chooseExisting(action.id)}
                    >
                      <span
                        className="action-card-icon"
                        style={action.color ? { color: action.color } : undefined}
                        aria-hidden="true"
                      >
                        <Icon name={action.icon} size={20} />
                      </span>
                      <span className="action-card-label">{action.name}</span>
                    </button>
                  ))}
                </div>
              </section>
            ) : null}
            {serverActions.length > 0 ? (
              <section className="action-chooser-section">
                <h3 className="action-chooser-heading">PC actions</h3>
                <div className="action-chooser-grid">
                  {serverActions.map((action) => (
                    <button
                      key={action.id}
                      type="button"
                      className="action-card"
                      data-testid={`use-action-${action.id}`}
                      disabled={busy || !action.enabled}
                      onClick={() => chooseExisting(action.id)}
                    >
                      <span
                        className="action-card-icon"
                        style={action.color ? { color: action.color } : undefined}
                        aria-hidden="true"
                      >
                        <Icon name={action.icon} size={20} />
                      </span>
                      <span className="action-card-label">{action.name}</span>
                    </button>
                  ))}
                </div>
              </section>
            ) : null}
            {!catalog ? (
              <p className="action-chooser-note">Offline — connect to the PC to create actions.</p>
            ) : null}
          </div>
        ) : editingKey ? (
          <div className="key-editor" data-testid="key-editor-edit">
            <div className="key-editor-toolbar">
              <button
                type="button"
                className="ghost-button small"
                data-testid="change-action"
                onClick={() => setMode("chooser")}
              >
                <Pencil size={13} /> Change action
              </button>
            </div>

            {selectedCustomAction ? (
              <ActionBuilder
                action={selectedCustomAction}
                profiles={profiles}
                applications={applications}
                onChange={updateDraftAction}
                onPickApplication={applyPickedApplication}
              />
            ) : selectedAction ? (
              <div className="key-editor-pc-action">
                <span className="app-picker-icon" aria-hidden="true">
                  <Icon name={selectedAction.icon} size={18} />
                </span>
                <span>{selectedAction.name}</span>
              </div>
            ) : null}

            <label className="field">
              <span>Label</span>
              <input
                type="text"
                value={editingKey.label ?? ""}
                maxLength={32}
                placeholder={selectedAction?.name ?? ""}
                data-testid="key-label"
                onChange={(event) => setLabel(slot, event.target.value)}
              />
            </label>

            <label className="field">
              <span>Icon</span>
              <select
                value={editingKey.icon ?? ""}
                data-testid="key-icon"
                onChange={(event) => patchKey(slot, { icon: event.target.value || null })}
              >
                <option value="">
                  Default
                  {selectedAction ? ` (${ICON_LABELS[selectedAction.icon] ?? selectedAction.icon})` : ""}
                </option>
                {ICON_NAMES.map((icon) => (
                  <option key={icon} value={icon}>
                    {ICON_LABELS[icon] ?? icon}
                  </option>
                ))}
              </select>
            </label>

            <div className="field">
              <span>Color</span>
              <div className="swatch-row" role="group" aria-label="Key accent color">
                <button
                  type="button"
                  className={`swatch swatch-default ${editingKey.color === null ? "selected" : ""}`}
                  onClick={() => patchKey(slot, { color: null })}
                  aria-label="Default color"
                  aria-pressed={editingKey.color === null}
                >
                  Aa
                </button>
                {COLOR_SWATCHES.map((color) => (
                  <button
                    key={color}
                    type="button"
                    className={`swatch ${editingKey.color === color ? "selected" : ""}`}
                    style={{ backgroundColor: color }}
                    onClick={() => patchKey(slot, { color })}
                    aria-label={`Color ${color}`}
                    aria-pressed={editingKey.color === color}
                  />
                ))}
              </div>
            </div>

            <div className="key-editor-actions">
              <button
                type="button"
                className="ghost-button danger-text"
                data-testid="remove-key"
                disabled={busy}
                onClick={() => void removeKeyAndClose(slot)}
              >
                <Trash2 size={14} /> Remove key
              </button>
              {selectedCustomAction ? (
                <button
                  type="button"
                  className="ghost-button danger-text"
                  data-testid="delete-action"
                  disabled={busy}
                  onClick={() => void deleteActionAndClose(selectedCustomAction)}
                >
                  <Trash2 size={14} /> Delete action
                </button>
              ) : null}
            </div>
          </div>
        ) : null}

        <div className="dialog-actions editor-footer">
          <button type="button" className="ghost-button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          {effectiveMode === "edit" ? (
            <button
              type="button"
              className="primary-button"
              data-testid="save-key"
              onClick={() => void save()}
              disabled={busy}
            >
              {busy ? <Spinner size={15} /> : <Save size={16} />} Save key
            </button>
          ) : null}
        </div>
        </Modal>
        {deleteConfirmation}
      </>
    );
  }

  return (
    <>
      <Modal
        title={`Edit profile${dirty ? " · unsaved changes" : ""}`}
        onClose={requestClose}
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
          <SectionTitle>Keys</SectionTitle>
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
              value={selectedKey?.actionId ?? "__empty__"}
              data-testid="action-select"
              onChange={(event) => setAction(selectedSlot, event.target.value)}
            >
              <option value="__empty__">Empty slot</option>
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
            <Banner kind="info">Offline — connect to the PC to create actions.</Banner>
          ) : null}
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
              onDelete={() => setPendingDelete({ action: selectedCustomAction, closeAfter: false })}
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
          ) : null}

          {selectedKey ? (
            <>
              <label className="field">
                <span>Label</span>
                <input
                  type="text"
                  value={selectedKey.label ?? ""}
                  maxLength={32}
                  placeholder={selectedAction?.name ?? ""}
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

              <button
                type="button"
                className="ghost-button danger-text"
                onClick={() => putKey(selectedSlot, null)}
              >
                <Trash2 size={15} /> Clear this slot
              </button>
            </>
          ) : null}
        </aside>
      </div>

      <div className="dialog-actions editor-footer">
        <button type="button" className="ghost-button" onClick={requestClose} disabled={busy}>
          Cancel
        </button>
        <button type="button" className="primary-button" onClick={() => void save()} disabled={busy}>
          {busy ? <Spinner size={15} /> : <Save size={16} />} Save profile
        </button>
      </div>
      </Modal>
      {deleteConfirmation}
      {discardConfirmation}
    </>
  );
}
