// Pure profile-editor view-model, layout-planning, collapse-state, and draft
// diff helpers shared by the Profile Editor page and its unit tests. Keeps the
// component focused on wiring signals and Angular navigation.

import type {
  ApplicationDto,
  CatalogDto_Serialize as Catalog,
  CustomActionDto_Serialize as CustomAction,
  FeedbackModeDto,
  ProfileDto_Serialize as ProfileDto,
  ProfileKeyDto_Serialize as ProfileKey,
} from '../../core/api/bindings';
import { layoutErrorMessage } from './profile-utils';

export const DELETE_CONFIRM = 'delete-action';

export type CatalogAction = Catalog['actions'][number];

export interface ResolvedAction {
  readonly id: string;
  readonly name: string;
  readonly description: string | null;
  readonly icon: string;
  readonly color: string | null;
  readonly feedback: FeedbackModeDto;
  readonly enabled: boolean;
}

export interface EditorCellView {
  readonly slot: number;
  readonly reserved: boolean;
  readonly isHome: boolean;
  readonly key: ProfileKey | null;
  readonly label: string;
  readonly icon: string;
  readonly color: string | null;
  readonly unavailable: boolean;
  readonly classes: string;
  readonly aria: string;
}

export interface AppChoiceView {
  readonly application: ApplicationDto;
  readonly trackKey: string;
  readonly initials: string;
  readonly hue: number;
  readonly title: string;
  /** Extracted app icon data URL, or null to show the monogram fallback. */
  readonly icon: string | null;
}

export interface DragPreview {
  readonly from: number;
  readonly over: number | null;
}

export function applicationInitials(name: string): string {
  const words = name
    .trim()
    .split(/[\s\-_./|]+/)
    .filter(Boolean);
  if (words.length === 0) return '?';
  if (words.length === 1)
    return Array.from(words[0] ?? '')
      .slice(0, 2)
      .join('')
      .toUpperCase();
  const first = Array.from(words[0] ?? '')[0] ?? '';
  const second = Array.from(words[1] ?? '')[0] ?? '';
  return (first + second).toUpperCase();
}

export function applicationHue(value: string): number {
  let hash = 0;
  for (const char of value) {
    hash = (hash * 31 + (char.codePointAt(0) ?? 0)) >>> 0;
  }
  return hash % 360;
}

/**
 * Case-insensitive, all-tokens search used by the New key chooser.
 *
 * Every whitespace-separated token must appear somewhere in the supplied
 * fields, so “volume up” matches “Volume up” while “volume” keeps both volume
 * keys. An empty/whitespace query matches everything.
 */
export function chooserSearchMatches(
  search: string,
  ...values: readonly (string | null | undefined)[]
): boolean {
  const tokens = search.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (tokens.length === 0) return true;
  const haystack = values
    .filter((value): value is string => typeof value === 'string' && value.length > 0)
    .join(' ')
    .toLowerCase();
  return tokens.every((token) => haystack.includes(token));
}

/** Build the filtered, searchable installed-app chooser entries. */
export function buildVisibleApplications(
  applications: readonly ApplicationDto[],
  search: string,
  iconFor: (application: ApplicationDto) => string | null,
): AppChoiceView[] {
  return applications
    .filter((application) =>
      chooserSearchMatches(search, application.name, application.path, ...application.args),
    )
    .map((application, index) => ({
      application,
      trackKey: `${application.path}|${application.args.join('|')}|${index}`,
      initials: applicationInitials(application.name),
      hue: applicationHue(`${application.name}|${application.path}|${application.args.join(' ')}`),
      title: [application.name, application.path, ...application.args].filter(Boolean).join(' — '),
      icon: iconFor(application),
    }));
}

/** Index store + unsaved draft custom actions, with drafts taking precedence. */
export function buildCustomActionMap(
  storeActions: readonly CustomAction[],
  draftActions: Readonly<Record<string, CustomAction>>,
): Map<string, CustomAction> {
  const map = new Map<string, CustomAction>();
  for (const action of storeActions) {
    map.set(action.id, action);
  }
  for (const action of Object.values(draftActions)) {
    map.set(action.id, action);
  }
  return map;
}

/**
 * Resolve catalog descriptors overlaid with draft/custom actions so the grid
 * and inspector preview unsaved renames/icons immediately.
 */
export function buildResolvedActionMap(
  catalogActions: readonly CatalogAction[],
  customById: ReadonlyMap<string, CustomAction>,
): Map<string, ResolvedAction> {
  const map = new Map<string, ResolvedAction>();
  for (const action of catalogActions) {
    map.set(action.id, {
      id: action.id,
      name: action.name,
      description: action.description ?? null,
      icon: action.icon,
      color: action.color ?? null,
      feedback: action.feedback,
      enabled: action.enabled,
    });
  }
  for (const action of customById.values()) {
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
}

/** Catalog actions that are not shadowed by a custom action id. */
export function serverActionsFor(
  catalogActions: readonly CatalogAction[],
  customById: ReadonlyMap<string, CustomAction>,
): CatalogAction[] {
  return catalogActions.filter((action) => !customById.has(action.id));
}

export function sortedCustomActions(customById: ReadonlyMap<string, CustomAction>): CustomAction[] {
  return [...customById.values()].sort((left, right) => left.name.localeCompare(right.name));
}

export function keyMapFor(keys: readonly ProfileKey[] | undefined): Map<number, ProfileKey> {
  const map = new Map<number, ProfileKey>();
  for (const key of keys ?? []) {
    map.set(key.slot, key);
  }
  return map;
}

/** Clamp a requested slot into the grid, keeping folder navigation slots fixed. */
export function resolveEditorSlot(
  slot: number,
  total: number,
  folderPage: boolean,
  reservedSlots: number,
): number {
  if (total <= 0) return 0;
  const wanted = Math.max(0, Math.min(total - 1, slot));
  if (folderPage && wanted < reservedSlots) {
    return reservedSlots < total ? reservedSlots : 0;
  }
  return wanted;
}

/** Choose the initially selected slot after loading a profile draft. */
export function initialEditorSlot(input: {
  readonly focusSlot: number | null;
  readonly keys: readonly ProfileKey[];
  readonly total: number;
  readonly folderPage: boolean;
  readonly reservedSlots: number;
}): number {
  const { focusSlot, keys, total, folderPage, reservedSlots } = input;
  if (focusSlot !== null) {
    return resolveEditorSlot(focusSlot, total, folderPage, reservedSlots);
  }
  const first = [...keys].sort((a, b) => a.slot - b.slot)[0];
  if (first) return first.slot;
  return folderPage ? (reservedSlots < total ? reservedSlots : 0) : 0;
}

/** Convert a loaded profile into the editor's display draft. */
export function displayProfileForEditor(
  loaded: ProfileDto,
  folderPage: boolean,
  reservedSlots: number,
): ProfileDto {
  const slots = loaded.layout.columns * loaded.layout.rows;
  // Keep layout-manager tiles (controllers/key slots/custom geometry) in the
  // draft so editing one action never drops the rest of a custom layout.
  const bound = loaded.keys.filter(
    (key) => key.actionId !== null || key.role === 'controller' || key.placement != null,
  );
  if (!folderPage) {
    return { ...loaded, keys: bound };
  }
  return {
    ...loaded,
    keys: bound
      .map((key) => ({ ...key, slot: key.slot + reservedSlots }))
      .filter((key) => key.slot < slots),
  };
}

/** Convert a display draft back to the stored slot numbering on save. */
export function storedProfileForSave(
  profile: ProfileDto,
  folderPage: boolean,
  reservedSlots: number,
): ProfileDto {
  if (!folderPage) return profile;
  return {
    ...profile,
    keys: profile.keys
      .filter((key) => key.slot >= reservedSlots)
      .map((key) => ({ ...key, slot: key.slot - reservedSlots })),
  };
}

export function buildEditorCells(input: {
  readonly profile: ProfileDto | null;
  readonly folderPage: boolean;
  readonly folderDepth: number;
  readonly reservedSlots: number;
  readonly selectedSlot: number;
  readonly drag: DragPreview | null;
  readonly keyMap: ReadonlyMap<number, ProfileKey>;
  readonly actionById: ReadonlyMap<string, ResolvedAction>;
  readonly hasCatalog: boolean;
}): readonly EditorCellView[] {
  const {
    profile,
    folderPage,
    folderDepth,
    reservedSlots,
    selectedSlot,
    drag,
    keyMap,
    actionById,
    hasCatalog,
  } = input;
  if (!profile) return [];
  const total = profile.layout.columns * profile.layout.rows;
  return Array.from({ length: total }, (_, slot) => {
    if (folderPage && slot < reservedSlots) {
      const isHome = slot === 1 && folderDepth > 1;
      return {
        slot,
        reserved: true,
        isHome,
        key: null,
        label: isHome ? 'Home' : 'Back',
        icon: isHome ? 'home' : 'arrow-left',
        color: null,
        unavailable: false,
        classes: `editor-cell ${isHome ? 'editor-cell-home' : 'editor-cell-back'}`,
        aria: `Slot ${slot + 1}: ${isHome ? 'Home' : 'Back'} (fixed in folder pages)`,
      };
    }
    const key = keyMap.get(slot) ?? null;
    const action = key?.actionId ? actionById.get(key.actionId) : undefined;
    const label = key?.label ?? action?.name ?? (key?.actionId ? key.actionId : 'Empty');
    const icon = key?.icon ?? action?.icon ?? 'plus';
    const color = key?.color ?? action?.color ?? null;
    const unavailable = Boolean(key?.actionId && hasCatalog && !action);
    const isSelected = selectedSlot === slot;
    const isDragging = drag?.from === slot;
    const isDropTarget = drag !== null && drag.over === slot && drag.from !== slot;
    const classes = [
      'editor-cell',
      key ? 'editor-cell-bound editor-cell-draggable' : 'editor-cell-empty',
      unavailable ? 'editor-cell-unavailable' : '',
      isSelected ? 'selected' : '',
      isDragging ? 'editor-cell-dragging' : '',
      isDropTarget ? 'editor-cell-drop-target' : '',
    ]
      .filter(Boolean)
      .join(' ');
    return {
      slot,
      reserved: false,
      isHome: false,
      key,
      label,
      icon,
      color,
      unavailable,
      classes,
      aria: `Slot ${slot + 1}: ${key ? label : 'empty'}`,
    };
  });
}

export type LayoutPlan =
  | { readonly ok: false; readonly error: string }
  | {
      readonly ok: true;
      readonly columns: number;
      readonly rows: number;
      readonly keys: ProfileKey[];
      readonly removed: number;
      readonly selectedSlot: number;
      readonly note: string | null;
    };

/** Plan a grid resize: validate dimensions, drop out-of-range keys, note removals. */
export function planLayoutChange(input: {
  readonly keys: readonly ProfileKey[];
  readonly nextColumns: number;
  readonly nextRows: number;
  readonly selectedSlot: number;
  readonly folderPage: boolean;
  readonly reservedSlots: number;
}): LayoutPlan {
  const error = layoutErrorMessage(input.nextColumns, input.nextRows);
  if (error !== null) return { ok: false, error };
  const columns = input.nextColumns;
  const rows = input.nextRows;
  const slots = columns * rows;
  const keys = input.keys.filter((key) => key.slot < slots);
  const removed = input.keys.length - keys.length;
  const note =
    removed > 0
      ? `Layout shrunk: ${removed} binding${removed === 1 ? '' : 's'} outside the new grid were removed.`
      : null;
  let selectedSlot = input.selectedSlot;
  if (selectedSlot >= slots || (input.folderPage && selectedSlot < input.reservedSlots)) {
    selectedSlot = input.folderPage ? (input.reservedSlots < slots ? input.reservedSlots : 0) : 0;
  }
  return { ok: true, columns, rows, keys, removed, selectedSlot, note };
}

export function parseCollapsedSections(raw: string | null): ReadonlySet<string> {
  if (!raw) return new Set();
  try {
    const parsed: unknown = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      return new Set(parsed.filter((value): value is string => typeof value === 'string'));
    }
  } catch {
    // Private mode / corrupt storage: start with all categories open.
  }
  return new Set();
}

export function toggleCollapsedSection(
  current: ReadonlySet<string>,
  sectionId: string,
): ReadonlySet<string> {
  const next = new Set(current);
  if (next.has(sectionId)) {
    next.delete(sectionId);
  } else {
    next.add(sectionId);
  }
  return next;
}

export function serializeCollapsedSections(sections: ReadonlySet<string>): string {
  return JSON.stringify([...sections]);
}

/** Action ids referenced by any key in the draft profile. */
export function referencedActionIds(keys: readonly { actionId: string | null }[]): Set<string> {
  return new Set(keys.map((key) => key.actionId).filter((id): id is string => Boolean(id)));
}

/** Dirty draft actions that are still referenced by a key in the profile. */
export function selectDirtyActionsToSave(
  dirtyActionIds: readonly string[],
  draftActions: Readonly<Record<string, CustomAction>>,
  keys: readonly { actionId: string | null }[],
): CustomAction[] {
  const referenced = referencedActionIds(keys);
  return dirtyActionIds
    .map((id) => draftActions[id])
    .filter((action): action is CustomAction => Boolean(action))
    .filter((action) => referenced.has(action.id));
}

/** Folder page that must exist on the server before saving `action`, if any. */
export function folderProfileToCreate(
  action: CustomAction,
  current: ProfileDto,
  existingProfileIds: ReadonlySet<string>,
): ProfileDto | null {
  const folderStep = action.steps.find((step) => step.type === 'folder');
  if (!folderStep || folderStep.type !== 'folder') return null;
  const targetId = folderStep.profileId;
  if (targetId === current.id || existingProfileIds.has(targetId)) return null;
  return {
    id: targetId,
    name: action.name.trim() || 'Folder',
    layout: { columns: current.layout.columns, rows: current.layout.rows },
    keys: [],
    appearance: current.appearance,
  };
}

/** Id of the folder page referenced by an action, if it is a folder action. */
export function folderProfileId(action: CustomAction): string | null {
  const folderStep = action.steps.find((step) => step.type === 'folder');
  return folderStep?.type === 'folder' ? folderStep.profileId : null;
}

/** Whether any of `actions` still points at the given folder page profile. */
export function folderProfileReferenced(
  actions: readonly CustomAction[],
  profileId: string,
): boolean {
  return actions.some((entry) =>
    entry.steps.some((step) => step.type === 'folder' && step.profileId === profileId),
  );
}

/** Clear per-key label overrides for every key bound to `actionId`. */
export function clearLabelsForAction(profile: ProfileDto, actionId: string): ProfileDto {
  return {
    ...profile,
    keys: profile.keys.map((key) => (key.actionId === actionId ? { ...key, label: null } : key)),
  };
}
